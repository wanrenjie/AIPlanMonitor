use serde_json::Value;

use crate::collectors::jsonl::{as_i64, text};
use crate::db::secret;
use crate::http::request_json;
use crate::model::{SyncOutcome, UsageEvent};
use crate::timeutil::{day_hk, now_hk, parse_time};

fn cache_write(row: &Value) -> i64 {
    if row.get("cache_creation_input_tokens").is_some() {
        return as_i64(row.get("cache_creation_input_tokens"));
    }
    if let Some(created) = row.get("cache_creation") {
        return as_i64(created.get("ephemeral_5m_input_tokens"))
            + as_i64(created.get("ephemeral_1h_input_tokens"));
    }
    0
}

pub fn sync_anthropic() -> SyncOutcome {
    let key = secret("anthropic_admin");
    if key.is_empty() {
        return SyncOutcome {
            events: Vec::new(),
            message: "未设置 Claude Admin Key".into(),
            snapshot: None,
        };
    }
    let end = now_hk();
    let start = end - chrono::Duration::days(30);
    let base = format!(
        "https://api.anthropic.com/v1/organizations/usage_report/messages?starting_at={}&ending_at={}&bucket_width=1d&group_by[]=model&limit=31",
        urlencoding::encode(&start.to_rfc3339()),
        urlencoding::encode(&end.to_rfc3339())
    );
    let headers = [
        ("x-api-key", key),
        ("anthropic-version", "2023-06-01".into()),
    ];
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
                    message: format!("Claude API 同步失败：{error}"),
                    snapshot: None,
                }
            }
        };
        for bucket in payload.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
            let stamp = text(bucket.get("starting_at")).or_else(|| text(bucket.get("start_time")));
            let Some(occurred) = stamp.as_deref().and_then(parse_time) else {
                continue;
            };
            let day = day_hk(occurred);
            let results = bucket
                .get("results")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_else(|| vec![bucket.clone()]);
            for row in results {
                let model = text(row.get("model")).unwrap_or_else(|| "unknown".into());
                events.push(UsageEvent {
                    external_id: format!("anthropic:{day}:{model}"),
                    source: "anthropic-api".into(),
                    plan_id: "claude-api".into(),
                    occurred_at: occurred.to_rfc3339(),
                    day: day.clone(),
                    model,
                    input_tokens: as_i64(
                        row.get("uncached_input_tokens")
                            .or_else(|| row.get("input_tokens")),
                    ),
                    output_tokens: as_i64(row.get("output_tokens")),
                    cache_read_tokens: as_i64(row.get("cache_read_input_tokens")),
                    cache_write_tokens: cache_write(&row),
                    reasoning_tokens: 0,
                    requests: as_i64(row.get("num_requests").or_else(|| row.get("requests"))),
                    cost_usd: None,
                    note: String::new(),
                });
            }
        }
        let has_more = payload.get("has_more").and_then(Value::as_bool).unwrap_or(false);
        page = text(payload.get("next_page"));
        if !has_more || page.is_none() {
            break;
        }
    }
    SyncOutcome {
        message: format!("Claude API 已同步 {} 条按日模型记录", events.len()),
        events,
        snapshot: None,
    }
}
