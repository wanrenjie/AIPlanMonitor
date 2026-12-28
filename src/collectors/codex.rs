use std::path::{Path, PathBuf};

use serde_json::Value;
use walkdir::WalkDir;

use crate::collectors::jsonl::{as_i64, read_jsonl, text};
use crate::model::{plan_for_model, SyncOutcome, UsageEvent};
use crate::paths::codex_home;
use crate::timeutil::{day_hk, parse_time};

fn usage_from(payload: &Value) -> Option<&Value> {
    for key in ["last_token_usage", "usage", "token_usage"] {
        if let Some(usage) = payload.get(key) {
            if usage.is_object()
                && (usage.get("input_tokens").is_some()
                    || usage.get("output_tokens").is_some()
                    || usage.get("total_tokens").is_some())
            {
                return Some(usage);
            }
        }
    }
    payload.get("info").and_then(usage_from)
}

fn model_from(record: &Value, fallback: &str) -> String {
    let candidates = [
        record.get("model"),
        record.get("model_id"),
        record.pointer("/payload/model"),
        record.pointer("/payload/model_id"),
        record.pointer("/payload/info/model"),
    ];
    for candidate in candidates {
        if let Some(model) = text(candidate) {
            return model;
        }
    }
    fallback.to_string()
}

#[cfg(test)]
pub fn parse_codex_file(path: &Path) -> Vec<UsageEvent> {
    parse_file(path, &mut crate::quota::CodexLimits::default())
}

fn parse_file(path: &Path, limits: &mut crate::quota::CodexLimits) -> Vec<UsageEvent> {
    let mut session_id = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("session")
        .to_string();
    let mut model = "unknown".to_string();
    let mut events = Vec::new();
    let mut seen_usage_records = false;
    let mut last_cumulative: Option<i64> = None;
    let mut index = 0;

    for record in read_jsonl(path) {
        limits.observe(&record);
        let kind = record.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = record.get("payload").unwrap_or(&Value::Null);
        if kind == "session_meta" {
            if let Some(id) = text(payload.get("id")).or_else(|| text(payload.get("session_id"))) {
                session_id = id;
            }
            model = model_from(&record, &model);
            if let Some(found) = text(payload.pointer("/base_instructions/provenance/model")) {
                model = found;
            }
        } else if kind == "turn_context" {
            model = model_from(&record, &model);
        }

        let payload_type = payload.get("type").and_then(Value::as_str).unwrap_or("");
        let mut usage = None;
        let mut response_id = None;
        if kind == "token_usage_record" || payload_type == "token_usage_record" {
            seen_usage_records = true;
            usage = usage_from(payload).or_else(|| usage_from(&record));
            response_id = text(payload.get("response_id"))
                .or_else(|| text(record.get("response_id")))
                .or_else(|| text(payload.get("id")));
        } else if !seen_usage_records && (payload_type == "token_count" || kind == "token_count") {
            usage = usage_from(payload).or_else(|| usage_from(&record));
            let cumulative = payload
                .pointer("/info/total_token_usage/total_tokens")
                .or_else(|| payload.pointer("/total_token_usage/total_tokens"))
                .map(|value| as_i64(Some(value)));
            if cumulative.is_some() && cumulative == last_cumulative {
                continue;
            }
            if cumulative.is_some() {
                last_cumulative = cumulative;
            }
        }

        let Some(usage) = usage else { continue };
        let stamp = text(record.get("timestamp")).or_else(|| text(payload.get("timestamp")));
        let Some(occurred) = stamp.as_deref().and_then(parse_time) else {
            continue;
        };
        model = model_from(&record, &model);
        let input_tokens = as_i64(usage.get("input_tokens"));
        let cached = as_i64(
            usage
                .get("cached_input_tokens")
                .or_else(|| usage.get("cache_read_tokens")),
        );
        let output_tokens = as_i64(usage.get("output_tokens"));
        let reasoning = as_i64(
            usage
                .get("reasoning_output_tokens")
                .or_else(|| usage.get("reasoning_tokens")),
        );
        if input_tokens == 0 && output_tokens == 0 && as_i64(usage.get("total_tokens")) == 0 {
            continue;
        }
        index += 1;
        let marker = response_id.unwrap_or_else(|| index.to_string());
        let stored_input = if cached > 0 && cached <= input_tokens {
            input_tokens - cached
        } else {
            input_tokens
        };
        events.push(UsageEvent {
            external_id: format!("codex:{session_id}:{marker}:{}", occurred.to_rfc3339()),
            source: "codex-local".into(),
            plan_id: plan_for_model(&model, "chatgpt"),
            occurred_at: occurred.to_rfc3339(),
            day: day_hk(occurred),
            model: model.clone(),
            input_tokens: stored_input,
            output_tokens,
            cache_read_tokens: cached,
            cache_write_tokens: as_i64(usage.get("cache_write_tokens")),
            reasoning_tokens: reasoning,
            requests: 1,
            cost_usd: None,
            note: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string(),
        });
    }
    events
}

fn collect_files(root: &Path, pattern_zst: bool) -> Vec<PathBuf> {
    if !root.exists() {
        return Vec::new();
    }
    WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .map(|entry| entry.into_path())
        .filter(|path| {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if pattern_zst {
                name.starts_with("rollout-") && name.ends_with(".jsonl.zst")
            } else {
                name.starts_with("rollout-") && name.ends_with(".jsonl")
            }
        })
        .collect()
}

pub fn scan_codex() -> SyncOutcome {
    let root = codex_home();
    if !root.exists() {
        return SyncOutcome {
            events: Vec::new(),
            message: format!("未找到 Codex 目录：{}", root.display()),
            snapshot: None,
        };
    }
    let mut files = Vec::new();
    let mut compressed = 0usize;
    for folder in [root.join("sessions"), root.join("archived_sessions")] {
        files.extend(collect_files(&folder, false));
        compressed += collect_files(&folder, true).len();
    }
    let mut events = Vec::new();
    let mut limits = crate::quota::CodexLimits::default();
    for path in &files {
        events.extend(parse_file(path, &mut limits));
    }
    let mut message = format!("读取 {} 个 Codex 会话，得到 {} 条用量", files.len(), events.len());
    if compressed > 0 {
        message.push_str(&format!("；另有 {compressed} 个压缩会话未读取"));
    }
    SyncOutcome {
        events,
        message,
        snapshot: limits.snapshot(),
    }
}
