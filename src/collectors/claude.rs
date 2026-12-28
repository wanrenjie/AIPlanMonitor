use std::collections::HashMap;
use std::path::Path;

use walkdir::WalkDir;

use crate::collectors::jsonl::{as_i64, read_jsonl, text};
use crate::model::{plan_for_model, SyncOutcome, UsageEvent};
use crate::paths::claude_home;
use crate::timeutil::{day_hk, parse_time};

pub fn parse_claude_file(path: &Path) -> Vec<UsageEvent> {
    let mut best: HashMap<String, UsageEvent> = HashMap::new();
    for record in read_jsonl(path) {
        let Some(message) = record.get("message") else { continue };
        let Some(usage) = message.get("usage") else { continue };
        let Some(message_id) = text(message.get("id")) else { continue };
        if !usage.is_object() {
            continue;
        }
        let output_tokens = as_i64(usage.get("output_tokens"));
        if let Some(previous) = best.get(&message_id) {
            if previous.output_tokens >= output_tokens {
                continue;
            }
        }
        let Some(occurred) = text(record.get("timestamp")).as_deref().and_then(parse_time) else {
            continue;
        };
        let model = text(message.get("model"))
            .or_else(|| text(record.get("model")))
            .unwrap_or_else(|| "unknown".into());
        best.insert(
            message_id.clone(),
            UsageEvent {
                external_id: format!("claude:{message_id}"),
                source: "claude-local".into(),
                plan_id: plan_for_model(&model, "claude-code"),
                occurred_at: occurred.to_rfc3339(),
                day: day_hk(occurred),
                model,
                input_tokens: as_i64(usage.get("input_tokens")),
                output_tokens,
                cache_read_tokens: as_i64(usage.get("cache_read_input_tokens")),
                cache_write_tokens: as_i64(usage.get("cache_creation_input_tokens")),
                reasoning_tokens: 0,
                requests: 1,
                cost_usd: None,
                note: path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_string(),
            },
        );
    }
    best.into_values().collect()
}

pub fn scan_claude() -> SyncOutcome {
    let root = claude_home().join("projects");
    if !root.exists() {
        return SyncOutcome {
            events: Vec::new(),
            message: format!("未找到 Claude Code 目录：{}", root.display()),
            snapshot: None,
        };
    }
    let files: Vec<_> = WalkDir::new(&root)
        .into_iter()
        .filter_map(Result::ok)
        .map(|entry| entry.into_path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("jsonl"))
        .collect();
    let mut merged: HashMap<String, UsageEvent> = HashMap::new();
    for path in &files {
        for event in parse_claude_file(path) {
            merged.insert(event.external_id.clone(), event);
        }
    }
    let events: Vec<_> = merged.into_values().collect();
    SyncOutcome {
        message: format!(
            "读取 {} 个 Claude Code 会话文件，得到 {} 条用量",
            files.len(),
            events.len()
        ),
        events,
        snapshot: None,
    }
}
