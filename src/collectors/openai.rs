use chrono::{TimeZone, Utc};
use serde_json::Value;

use crate::collectors::jsonl::{as_i64, text};
use crate::db::secret;
use crate::http::request_json;
use crate::model::{SyncOutcome, UsageEvent};
use crate::timeutil::{day_hk, hk, now_hk};

pub fn sync_openai() -> SyncOutcome {
    let key = secret("openai_admin");
    if key.is_empty() {
        return SyncOutcome {
            events: Vec::new(),
            message: "未设置 OpenAI Admin Key".into(),
            snapshot: None,
        };
    }
    let end = now_hk();
    let start = end - chrono::Duration::days(30);
    let base = format!(
        "https://api.openai.com/v1/organization/usage/completions?start_time={}&end_time={}&bucket_width=1d&group_by=model&limit=31",
        start.timestamp(),
        end.timestamp()
    );
    let headers = [("Authorization", format!("Bearer {key}"))];
    let mut events = Vec::new();
    let mut page: Option<String> = None;
    loop {
        let url = match &page {
            Some(token) => format!("{base}&page={}", urlencoding::encode(token)),
            None => base.clone(),
        };
        let payload = match request_json("GET", &url, &headers, None) {
            Ok(value) => value,
            Err(error) => {
                return SyncOutcome {
                    events: Vec::new(),
                    message: format!("OpenAI 同步失败：{error}"),
                    snapshot: None,
                }
            }
        };
        for bucket in payload.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
            let Some(start_time) = bucket.get("start_time").and_then(Value::as_i64) else {
                continue;
            };
            let occurred = Utc
                .timestamp_opt(start_time, 0)
                .single()
                .map(|value| value.with_timezone(&hk()))
                .unwrap_or_else(now_hk);
            let day = day_hk(occurred);
            for row in bucket.get("results").and_then(Value::as_array).cloned().unwrap_or_default() {
                let model = text(row.get("model")).unwrap_or_else(|| "unknown".into());
                events.push(UsageEvent {
                    external_id: format!("openai:{day}:{model}"),
                    source: "openai-api".into(),
                    plan_id: "openai-api".into(),
                    occurred_at: occurred.to_rfc3339(),
                    day: day.clone(),
                    model,
                    input_tokens: as_i64(row.get("input_tokens")),
                    output_tokens: as_i64(row.get("output_tokens")),
                    cache_read_tokens: as_i64(row.get("input_cached_tokens")),
                    cache_write_tokens: 0,
                    reasoning_tokens: 0,
                    requests: as_i64(row.get("num_model_requests")),
                    cost_usd: None,
                    note: String::new(),
                });
            }
        }
        page = text(payload.get("next_page"));
        if page.is_none() {
            break;
        }
    }
    SyncOutcome {
        message: format!("OpenAI API 已同步 {} 条按日模型记录", events.len()),
        events,
        snapshot: None,
    }
}
