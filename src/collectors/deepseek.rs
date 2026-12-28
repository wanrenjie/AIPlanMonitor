use serde_json::{json, Value};

use crate::collectors::jsonl::text;
use crate::db::secret;
use crate::http::request_json;
use crate::model::SyncOutcome;
use crate::timeutil::now_hk;

pub fn sync_deepseek() -> SyncOutcome {
    let key = secret("deepseek");
    if key.is_empty() {
        return SyncOutcome {
            events: Vec::new(),
            message: "未设置 DeepSeek API Key。网页或订阅用量可在「记一笔」登记".into(),
            snapshot: None,
        };
    }
    let headers = [("Authorization", format!("Bearer {key}"))];
    match request_json("GET", "https://api.deepseek.com/user/balance", &headers, None) {
        Ok(payload) => {
            let balances = payload
                .get("balance_infos")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut parts = Vec::new();
            for item in &balances {
                let currency = text(item.get("currency")).unwrap_or_else(|| "CNY".into());
                let total = text(item.get("total_balance")).unwrap_or_else(|| "0".into());
                let symbol = if currency == "USD" { "$" } else { "¥" };
                parts.push(format!("{symbol}{total}"));
            }
            let available = payload.get("is_available").and_then(Value::as_bool).unwrap_or(false);
            let balance_text = if parts.is_empty() {
                "未返回余额".into()
            } else {
                parts.join("，")
            };
            SyncOutcome {
                events: Vec::new(),
                message: format!(
                    "DeepSeek 余额 {balance_text}{}",
                    if available { "" } else { "，当前余额不足" }
                ),
                snapshot: Some(json!({
                    "is_available": available,
                    "balances": balances,
                    "synced_at": now_hk().to_rfc3339(),
                })),
            }
        }
        Err(error) => SyncOutcome {
            events: Vec::new(),
            message: format!("DeepSeek 同步失败：{error}"),
            snapshot: None,
        },
    }
}
