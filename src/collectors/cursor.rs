use serde_json::{json, Value};

use crate::collectors::jsonl::{as_f64, as_i64, text};
use crate::db::read_cursor_token;
use crate::http::request_json;
use crate::model::{SyncOutcome, UsageEvent};
use crate::paths::cursor_state_db;
use crate::timeutil::{day_hk, now_hk, parse_time};

fn cursor_post(token: &str, method: &str) -> Result<Value, String> {
    request_json(
        "POST",
        &format!("https://api2.cursor.sh/aiserver.v1.DashboardService/{method}"),
        &[
            ("Authorization", format!("Bearer {token}")),
            ("Content-Type", "application/json".into()),
            ("Connect-Protocol-Version", "1".into()),
        ],
        Some(json!({})),
    )
    .map_err(|error| error.to_string())
}

pub fn sync_cursor() -> SyncOutcome {
    let mut outcome = cursor_usage();
    if outcome.message.ends_with("HTTP 401") {
        outcome.message = "未连接 Cursor 明细，需在 Cursor 客户端重新登录。X Super 周额度独立同步。".into();
    }
    outcome
}

fn cursor_usage() -> SyncOutcome {
    let db_file = cursor_state_db();
    let Some(token) = read_cursor_token(&db_file) else {
        return SyncOutcome {
            events: Vec::new(),
            message: format!(
                "未读到本机 Cursor 登录。请先在这台电脑打开并登录 Cursor。路径：{}",
                db_file.display()
            ),
            snapshot: None,
        };
    };

    let plan = match cursor_post(&token, "GetPlanInfo") {
        Ok(value) => value,
        Err(error) => {
            return SyncOutcome {
                events: Vec::new(),
                message: format!("Cursor 用量接口失败：{error}"),
                snapshot: None,
            }
        }
    };
    let usage = match cursor_post(&token, "GetCurrentPeriodUsage") {
        Ok(value) => value,
        Err(error) => {
            return SyncOutcome {
                events: Vec::new(),
                message: format!("Cursor 用量接口失败：{error}"),
                snapshot: None,
            }
        }
    };
    let plan_info = plan.get("planInfo").cloned().unwrap_or(plan);
    let plan_usage = usage.get("planUsage").cloned().unwrap_or(json!({}));
    let snapshot = json!({
        "detected": true,
        "synced_at": now_hk().to_rfc3339(),
        "plan_name": plan_info.get("planName").or_else(|| plan_info.get("plan_name")),
        "billing_cycle_start": usage.get("billingCycleStart"),
        "billing_cycle_end": usage.get("billingCycleEnd"),
        "total_percent_used": plan_usage.get("totalPercentUsed"),
        "auto_percent_used": plan_usage.get("autoPercentUsed"),
        "api_percent_used": plan_usage.get("apiPercentUsed"),
        "total_spend_usd": as_f64(plan_usage.get("totalSpend")).map(|cents| cents / 100.0),
        "included_spend_usd": as_f64(plan_usage.get("includedSpend")).map(|cents| cents / 100.0),
    });

    let aggregated = match cursor_post(&token, "GetAggregatedUsageEvents") {
        Ok(value) => value,
        Err(error) => {
            return SyncOutcome {
                events: Vec::new(),
                message: format!("Cursor 明细接口失败：{error}"),
                snapshot: Some(snapshot),
            }
        }
    };

    let rows = aggregated
        .get("aggregations")
        .or_else(|| aggregated.get("usageEvents"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let occurred = text(usage.get("billingCycleStart"))
        .as_deref()
        .and_then(parse_time)
        .unwrap_or_else(now_hk);
    let cycle = text(usage.get("billingCycleStart")).unwrap_or_else(|| day_hk(occurred));
    let mut events = Vec::new();
    for row in rows {
        let model = text(row.get("modelIntent"))
            .or_else(|| text(row.get("model")))
            .unwrap_or_else(|| "unknown".into());
        events.push(UsageEvent {
            external_id: format!("cursor:{cycle}:{model}"),
            source: "cursor-dashboard".into(),
            plan_id: "x-super".into(),
            occurred_at: occurred.to_rfc3339(),
            day: day_hk(occurred),
            model,
            input_tokens: as_i64(row.get("inputTokens")),
            output_tokens: as_i64(row.get("outputTokens")),
            cache_read_tokens: as_i64(row.get("cacheReadTokens")),
            cache_write_tokens: as_i64(row.get("cacheWriteTokens")),
            reasoning_tokens: 0,
            requests: as_i64(row.get("numRequests").or_else(|| row.get("requestCount"))),
            cost_usd: as_f64(row.get("totalCents")).map(|cents| cents / 100.0),
            note: "当前计费周期累计".into(),
        });
    }
    SyncOutcome {
        message: format!("已同步 Cursor 当前周期，{} 个模型", events.len()),
        events,
        snapshot: Some(snapshot),
    }
}
