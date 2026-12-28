use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

// Session files can be several GB. Drop each parsed record before reading the next one.
pub fn read_jsonl(path: &Path) -> impl Iterator<Item = Value> {
    File::open(path)
        .ok()
        .into_iter()
        .flat_map(|file| BufReader::with_capacity(128 * 1024, file).lines().map_while(Result::ok))
        .filter_map(|line| {
            let text = line.trim().trim_start_matches('\u{feff}');
            serde_json::from_str::<Value>(text).ok().filter(Value::is_object)
        })
}

pub fn as_i64(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number.as_i64().or_else(|| number.as_f64().map(|n| n as i64)).unwrap_or(0),
        Some(Value::String(text)) => text.parse::<f64>().ok().map(|n| n as i64).unwrap_or(0),
        _ => 0,
    }
}

pub fn as_f64(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) if !text.trim().is_empty() => text.parse().ok(),
        _ => None,
    }
}

pub fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(|item| item.as_str()).map(|item| item.trim().to_string()).filter(|item| !item.is_empty())
}
