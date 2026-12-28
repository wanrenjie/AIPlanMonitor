use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct UsageEvent {
    pub external_id: String,
    pub source: String,
    pub plan_id: String,
    pub occurred_at: String,
    pub day: String,
    pub model: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub requests: i64,
    pub cost_usd: Option<f64>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncResult {
    pub source: String,
    pub status: String,
    pub message: String,
    pub inserted: i64,
}

pub struct SyncOutcome {
    pub events: Vec<UsageEvent>,
    pub message: String,
    pub snapshot: Option<serde_json::Value>,
}

pub fn plan_for_model(model: &str, fallback: &str) -> String {
    if model.to_ascii_lowercase().contains("deepseek") {
        "deepseek".into()
    } else {
        fallback.into()
    }
}
