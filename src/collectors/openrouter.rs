use serde_json::{json, Value};

use crate::collectors::jsonl::{as_f64, as_i64, text};
use crate::db::secret;
use crate::http::request_json;
use crate::model::{SyncOutcome, UsageEvent};
use crate::timeutil::now_hk;

pub fn sync_openrouter() -> SyncOutcome {
    let key = secret("openrouter");
    if key.is_empty() {
        return SyncOutcome {
            events: Vec::new(),
            message: "未设置 OpenRouter Management Key".into(),
            snapshot: None,
        };
    }
    let headers = [("Authorization", format!("Bearer {key}"))];
    let credits = match request_json("GET", "https://openrouter.ai/api/v1/credits", &headers, None) {
        Ok(value) => value,
        Err(error) => {
            return SyncOutcome {
                events: Vec::new(),
                message: format!("OpenRouter 同步失败：{error}"),
                snapshot: None,
            }
        }
    };
    let activity = match request_json("GET", "https://openrouter.ai/api/v1/activity", &headers, None) {
        Ok(value) => value,
        Err(error) => {
            return SyncOutcome {
                events: Vec::new(),
                message: format!("OpenRouter 同步失败：{error}"),
                snapshot: None,
            }
        }
    };

    let data = credits.get("data").cloned().unwrap_or(credits);
    let total = as_f64(data.get("total_credits"));
    let used = as_f64(data.get("total_usage"));
    let remaining = match (total, used) {
        (Some(total), Some(used)) => Some(total - used),
        _ => None,
    };
    let snapshot = json!({
        "total_credits": total,
        "total_usage": used,
        "remaining": remaining,
        "synced_at": now_hk().to_rfc3339(),
    });

    let mut events = Vec::new();
    for row in activity.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
        let day = text(row.get("date")).unwrap_or_default();
        let model = text(row.get("model")).unwrap_or_else(|| "unknown".into());
        let endpoint = text(row.get("endpoint_id")).unwrap_or_default();
        let prompt = as_i64(row.get("prompt_tokens"));
        let cached = as_i64(row.get("cached_tokens"));
        events.push(UsageEvent {
            external_id: format!("openrouter:{day}:{model}:{endpoint}"),
            source: "openrouter".into(),
            plan_id: "openrouter".into(),
            occurred_at: if day.is_empty() {
                now_hk().to_rfc3339()
            } else {
                format!("{day}T12:00:00+08:00")
            },
            day: if day.is_empty() {
                now_hk().date_naive().to_string()
            } else {
                day
            },
            model,
            input_tokens: if cached <= prompt { prompt - cached } else { prompt },
            output_tokens: as_i64(row.get("completion_tokens")),
            cache_read_tokens: cached,
            cache_write_tokens: 0,
            reasoning_tokens: as_i64(row.get("reasoning_tokens")),
            requests: as_i64(row.get("requests")),
            cost_usd: as_f64(row.get("usage")),
            note: text(row.get("provider_name")).unwrap_or_default(),
        });
    }
    let remain_text = remaining
        .map(|value| format!("，余额 ${value:.2}"))
        .unwrap_or_default();
    SyncOutcome {
        message: format!("OpenRouter 已同步 {} 条近 30 天记录{remain_text}", events.len()),
        events,
        snapshot: Some(snapshot),
    }
}
