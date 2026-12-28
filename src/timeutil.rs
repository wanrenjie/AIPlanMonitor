use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};

pub fn hk() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).expect("UTC+8")
}

pub fn now_hk() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&hk())
}

pub fn parse_time(value: &str) -> Option<DateTime<FixedOffset>> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let normalized = if let Some(stripped) = text.strip_suffix('Z') {
        format!("{stripped}+00:00")
    } else {
        text.to_string()
    };
    if let Ok(parsed) = DateTime::parse_from_rfc3339(&normalized) {
        return Some(parsed.with_timezone(&hk()));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S") {
        return hk().from_local_datetime(&naive).single();
    }
    None
}

pub fn day_hk(value: DateTime<FixedOffset>) -> String {
    value.with_timezone(&hk()).date_naive().to_string()
}

pub fn since_day(days: i64) -> String {
    let days = days.max(1);
    (now_hk().date_naive() - chrono::Duration::days(days - 1)).to_string()
}
