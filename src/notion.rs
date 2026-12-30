//! Optional usage logging to the user's own Notion workspace.
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::{save_secrets, secret};
use crate::paths::data_dir;
use crate::queries;
use crate::timeutil::now_hk;

const TOKEN_KEY: &str = "notion";
const NOTION_VERSION: &str = "2022-06-28";
const API: &str = "https://api.notion.com/v1";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub destination: String,
}

impl Config {
    pub fn load() -> Self {
        load_at(&config_path())
    }

    pub fn save(&self) -> std::io::Result<()> {
        save_at(&config_path(), self)
    }
}

fn config_path() -> PathBuf {
    data_dir().join("notion.json")
}

fn load_at(path: &Path) -> Config {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_at(path: &Path, config: &Config) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(config)?;
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).or_else(|error| {
        let _ = fs::remove_file(&temp);
        Err(error)
    })
}

pub fn status() -> Value {
    let config = Config::load();
    json!({
        "enabled": config.enabled,
        "destination": config.destination,
        "has_token": !secret(TOKEN_KEY).is_empty(),
    })
}

pub fn save_settings(enabled: bool, token: &str, destination: &str) -> Result<(), String> {
    let destination = destination.trim().to_string();
    if !destination.is_empty() && normalize_id(&destination).is_none() {
        return Err("请填写有效的 Notion 页面或数据库 ID".into());
    }
    if enabled && normalize_id(&destination).is_none() {
        return Err("启用 Notion 记录前请填写目标 ID".into());
    }
    if enabled && token.trim().is_empty() && secret(TOKEN_KEY).is_empty() {
        return Err("请粘贴 Notion Integration Token".into());
    }
    Config {
        enabled,
        destination,
    }
    .save()
    .map_err(|_| "无法保存 Notion 设置".to_string())?;
    let token = token.trim();
    if !token.is_empty() {
        save_secrets(&std::collections::HashMap::from([(
            TOKEN_KEY.into(),
            Some(token.to_string()),
        )]))
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn configured(config: &Config, token: &str) -> bool {
    config.enabled && !token.trim().is_empty() && normalize_id(&config.destination).is_some()
}

pub fn log_after_sync() -> Option<String> {
    let config = Config::load();
    let token = secret(TOKEN_KEY);
    if !configured(&config, &token) {
        return None;
    }
    Some(match write_usage(&LiveClient { token }, &config) {
        Ok(()) => "已写入 Notion 用量记录".into(),
        Err(error) => format!("Notion 记录失败：{error}"),
    })
}

fn write_usage(client: &impl NotionClient, config: &Config) -> Result<(), String> {
    let summary = queries::summary(0).map_err(|error| error.to_string())?;
    let record = UsageRecord::from_summary(&summary, platform_name(), &now_hk().to_rfc3339());
    write_record(client, &config.destination, &record)
}

pub fn platform_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        std::env::consts::OS
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageRecord {
    pub platform: String,
    pub time: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub total_tokens: i64,
    pub requests: i64,
    pub sources: Vec<String>,
    pub models: Vec<String>,
    pub quotas: Vec<String>,
}

impl UsageRecord {
    pub fn from_summary(summary: &Value, platform: &str, time: &str) -> Self {
        let sum = |key: &str| {
            summary["by_day"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| row[key].as_i64().unwrap_or(0))
                .sum::<i64>()
        };
        let sources = summary["by_source"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                let source = row["source"].as_str().filter(|s| !s.is_empty())?;
                Some(format!(
                    "{source}: {} tokens, {} requests",
                    row["total_tokens"].as_i64().unwrap_or(0),
                    row["requests"].as_i64().unwrap_or(0)
                ))
            })
            .collect();
        let models = summary["by_model"]
            .as_array()
            .into_iter()
            .flatten()
            .take(30)
            .filter_map(|row| {
                let model = row["model"].as_str().unwrap_or("").trim();
                let name = if model.is_empty() {
                    "未标注模型"
                } else {
                    model
                };
                Some(format!(
                    "{name}: {} tokens",
                    row["total_tokens"].as_i64().unwrap_or(0)
                ))
            })
            .collect();
        Self {
            platform: platform.to_string(),
            time: time.to_string(),
            input_tokens: sum("input_tokens"),
            output_tokens: sum("output_tokens"),
            total_tokens: sum("total_tokens"),
            requests: sum("requests"),
            sources,
            models,
            quotas: quota_lines(&summary["snapshots"]),
        }
    }

    fn title(&self) -> String {
        format!("AI Plan Monitor · {} · {}", self.platform, self.time)
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!("Platform: {}", self.platform),
            format!("Time: {}", self.time),
            format!(
                "Tokens: {} (input {}, output {})",
                self.total_tokens, self.input_tokens, self.output_tokens
            ),
            format!("Requests: {}", self.requests),
        ];
        if !self.sources.is_empty() {
            lines.push("Sources:".into());
            lines.extend(self.sources.iter().map(|line| format!("- {line}")));
        }
        if !self.models.is_empty() {
            lines.push("Models:".into());
            lines.extend(self.models.iter().map(|line| format!("- {line}")));
        }
        if !self.quotas.is_empty() {
            lines.push("Quotas:".into());
            lines.extend(self.quotas.iter().map(|line| format!("- {line}")));
        }
        lines
    }
}

fn quota_lines(snapshots: &Value) -> Vec<String> {
    let Some(map) = snapshots.as_object() else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for (key, snap) in map {
        if key.starts_with("quota:") {
            if let (Some(unit), Some(amount)) = (snap["unit"].as_str(), snap["amount"].as_f64()) {
                lines.push(format!("{key}: {amount} {unit}"));
            }
            continue;
        }
        if let Some(windows) = snap["windows"].as_array() {
            for window in windows {
                let label = window["label"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| window["minutes"].as_i64().map(|m| format!("{m} min")))
                    .unwrap_or_else(|| "window".into());
                if let Some(remaining) = window["remaining"].as_f64() {
                    lines.push(format!("{key} {label}: {remaining:.2}% remaining"));
                }
            }
        }
        if let Some(remaining) = snap["remaining"].as_f64() {
            lines.push(format!("{key}: {remaining} remaining"));
        }
        if let Some(used) = snap["total_percent_used"].as_f64() {
            lines.push(format!("{key}: {used:.2}% used"));
        }
        if let Some(balances) = snap["balances"].as_array() {
            for balance in balances {
                let currency = balance["currency"].as_str().unwrap_or("");
                let total = balance["total_balance"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| balance["total_balance"].as_f64().map(|n| n.to_string()))
                    .unwrap_or_default();
                if !total.is_empty() {
                    lines.push(format!("{key}: {currency} {total}").trim().to_string());
                }
            }
        }
    }
    lines
}

pub fn normalize_id(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let without_query = text.split(['?', '#']).next().unwrap_or(text);
    let segment = without_query.rsplit('/').next().unwrap_or(without_query);
    let hex: String = segment
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if hex.len() < 32 {
        return None;
    }
    let hex = &hex[hex.len() - 32..];
    Some(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

trait NotionClient {
    fn retrieve_database(&self, id: &str) -> Result<Value, ApiError>;
    fn retrieve_page(&self, id: &str) -> Result<Value, ApiError>;
    fn create_page(&self, body: Value) -> Result<Value, ApiError>;
}

#[derive(Debug)]
enum ApiError {
    NotFound,
    Message(String),
}

impl ApiError {
    fn into_message(self) -> String {
        match self {
            Self::NotFound => "找不到目标页面或数据库".into(),
            Self::Message(message) => message,
        }
    }
}

struct LiveClient {
    token: String,
}

impl LiveClient {
    fn request(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, ApiError> {
        let url = format!("{API}{path}");
        let mut request = match method {
            "POST" => ureq::post(&url),
            _ => ureq::get(&url),
        };
        request = request
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Notion-Version", NOTION_VERSION)
            .timeout(std::time::Duration::from_secs(25));
        let response = if let Some(payload) = body {
            request.send_json(payload)
        } else {
            request.call()
        };
        match response {
            Ok(resp) => resp
                .into_json::<Value>()
                .map_err(|error| ApiError::Message(format!("响应无法解析：{error}"))),
            Err(ureq::Error::Status(404, _)) => Err(ApiError::NotFound),
            Err(ureq::Error::Status(code, resp)) => {
                let detail = resp
                    .into_json::<Value>()
                    .ok()
                    .and_then(|value| value["message"].as_str().map(str::to_string))
                    .unwrap_or_else(|| format!("HTTP {code}"));
                Err(ApiError::Message(detail))
            }
            Err(error) => Err(ApiError::Message(format!("网络错误：{error}"))),
        }
    }
}

impl NotionClient for LiveClient {
    fn retrieve_database(&self, id: &str) -> Result<Value, ApiError> {
        self.request("GET", &format!("/databases/{id}"), None)
    }

    fn retrieve_page(&self, id: &str) -> Result<Value, ApiError> {
        self.request("GET", &format!("/pages/{id}"), None)
    }

    fn create_page(&self, body: Value) -> Result<Value, ApiError> {
        self.request("POST", "/pages", Some(body))
    }
}

fn write_record(
    client: &impl NotionClient,
    destination: &str,
    record: &UsageRecord,
) -> Result<(), String> {
    let id = normalize_id(destination).ok_or_else(|| "目标 ID 无效".to_string())?;
    let children = record
        .lines()
        .into_iter()
        .map(|line| {
            json!({
                "object": "block",
                "type": "paragraph",
                "paragraph": {
                    "rich_text": [{ "type": "text", "text": { "content": line } }]
                }
            })
        })
        .collect::<Vec<_>>();
    let title = record.title();
    let body = match client.retrieve_database(&id) {
        Ok(database) => json!({
            "parent": { "database_id": id },
            "properties": {
                title_property(&database): {
                    "title": [{ "type": "text", "text": { "content": title } }]
                }
            },
            "children": children,
        }),
        Err(ApiError::NotFound) => {
            client.retrieve_page(&id).map_err(ApiError::into_message)?;
            json!({
                "parent": { "page_id": id },
                "properties": {
                    "title": {
                        "title": [{ "type": "text", "text": { "content": title } }]
                    }
                },
                "children": children,
            })
        }
        Err(error) => return Err(error.into_message()),
    };
    client
        .create_page(body)
        .map(|_| ())
        .map_err(ApiError::into_message)
}

fn title_property(database: &Value) -> String {
    database["properties"]
        .as_object()
        .and_then(|props| {
            props.iter().find_map(|(name, spec)| {
                (spec["type"].as_str() == Some("title")).then(|| name.clone())
            })
        })
        .unwrap_or_else(|| "Name".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        database: Option<Value>,
        page: Option<Value>,
        created: RefCell<Vec<Value>>,
    }

    impl NotionClient for Fake {
        fn retrieve_database(&self, _id: &str) -> Result<Value, ApiError> {
            self.database.clone().ok_or(ApiError::NotFound)
        }
        fn retrieve_page(&self, _id: &str) -> Result<Value, ApiError> {
            self.page.clone().ok_or(ApiError::NotFound)
        }
        fn create_page(&self, body: Value) -> Result<Value, ApiError> {
            self.created.borrow_mut().push(body);
            Ok(json!({ "id": "created" }))
        }
    }

    fn sample_summary() -> Value {
        json!({
            "by_day": [{ "input_tokens": 10, "output_tokens": 4, "total_tokens": 14, "requests": 2 }],
            "by_source": [{ "source": "codex-local", "total_tokens": 14, "requests": 2 }],
            "by_model": [{ "model": "gpt-5.4", "total_tokens": 14 }],
            "snapshots": {
                "codex": { "windows": [{ "minutes": 300, "remaining": 42.5 }] },
                "openrouter": { "remaining": 12.3 },
                "deepseek": { "balances": [{ "currency": "CNY", "total_balance": "8.50" }] },
                "cursor": { "total_percent_used": 18.0 },
                "quota:manual": { "unit": "tokens", "amount": 1000.0 }
            }
        })
    }

    #[test]
    fn destination_ids_accept_urls_and_plain_uuids() {
        let dashed = "12345678-1234-1234-1234-1234567890ab";
        assert_eq!(normalize_id(dashed).as_deref(), Some(dashed));
        assert_eq!(
            normalize_id("https://www.notion.so/workspace/Usage-123456781234123412341234567890ab")
                .as_deref(),
            Some(dashed)
        );
        assert_eq!(
            normalize_id("https://www.notion.so/123456781234123412341234567890ab?v=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
                .as_deref(),
            Some(dashed)
        );
        assert_eq!(normalize_id("not-an-id"), None);
        assert_eq!(normalize_id(""), None);
    }

    #[test]
    fn logging_stays_off_until_fully_configured() {
        let dest = "123456781234123412341234567890ab";
        assert!(!configured(&Config::default(), "secret_test"));
        assert!(!configured(
            &Config {
                enabled: true,
                destination: dest.into()
            },
            ""
        ));
        assert!(!configured(
            &Config {
                enabled: true,
                destination: String::new()
            },
            "secret_test"
        ));
        assert!(configured(
            &Config {
                enabled: true,
                destination: dest.into()
            },
            "secret_test"
        ));
    }

    #[test]
    fn usage_record_includes_platform_tokens_sources_and_quotas() {
        let record =
            UsageRecord::from_summary(&sample_summary(), "macos", "2026-12-30T23:00:00+08:00");
        assert_eq!(record.platform, "macos");
        assert_eq!(record.total_tokens, 14);
        assert_eq!(record.requests, 2);
        assert!(record
            .sources
            .iter()
            .any(|line| line.contains("codex-local")));
        assert!(record.models.iter().any(|line| line.contains("gpt-5.4")));
        assert!(record
            .quotas
            .iter()
            .any(|line| line.contains("42.50% remaining")));
        assert!(record.quotas.iter().any(|line| line.contains("CNY 8.50")));
        assert!(record
            .quotas
            .iter()
            .any(|line| line.contains("18.00% used")));
        let text = record.lines().join("\n");
        assert!(text.contains("Platform: macos"));
        assert!(text.contains("Time: 2026-12-30T23:00:00+08:00"));
        assert!(text.contains("Tokens: 14"));
    }

    #[test]
    fn writes_a_database_row_or_child_page() {
        let record =
            UsageRecord::from_summary(&sample_summary(), "windows", "2026-12-30T23:00:00+08:00");
        let database = Fake {
            database: Some(json!({
                "properties": { "Title": { "type": "title" }, "Notes": { "type": "rich_text" } }
            })),
            page: None,
            created: RefCell::new(Vec::new()),
        };
        write_record(&database, "123456781234123412341234567890ab", &record).unwrap();
        let created = database.created.borrow();
        assert_eq!(
            created[0]["parent"]["database_id"],
            "12345678-1234-1234-1234-1234567890ab"
        );
        assert!(
            created[0]["properties"]["Title"]["title"][0]["text"]["content"]
                .as_str()
                .unwrap()
                .contains("windows")
        );
        drop(created);

        let page = Fake {
            database: None,
            page: Some(json!({ "object": "page" })),
            created: RefCell::new(Vec::new()),
        };
        write_record(&page, "123456781234123412341234567890ab", &record).unwrap();
        assert_eq!(
            page.created.borrow()[0]["parent"]["page_id"],
            "12345678-1234-1234-1234-1234567890ab"
        );
    }

    #[test]
    fn config_roundtrip_keeps_destination() {
        let dir = std::env::temp_dir().join(format!("aipm-notion-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notion.json");
        let config = Config {
            enabled: true,
            destination: "123456781234123412341234567890ab".into(),
        };
        save_at(&path, &config).unwrap();
        assert_eq!(load_at(&path), config);
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn saved_token_is_sealed_and_disabled_logging_stays_off() {
        let dir = std::env::temp_dir().join(format!("aipm-notion-secret-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let previous = std::env::var("AIPM_DATA_DIR").ok();
        std::env::set_var("AIPM_DATA_DIR", &dir);
        let token = "dummy-notion-token-for-local-test";
        let destination = "123456781234123412341234567890ab";
        save_settings(false, token, destination).unwrap();
        let stored = fs::read_to_string(dir.join("secrets.json")).unwrap();
        assert!(!stored.contains(token));
        assert_eq!(secret(TOKEN_KEY), token);
        assert!(!configured(&Config::load(), &secret(TOKEN_KEY)));
        assert!(save_settings(true, "", "").is_err());
        save_settings(true, "", destination).unwrap();
        assert!(configured(&Config::load(), &secret(TOKEN_KEY)));
        match previous {
            Some(value) => std::env::set_var("AIPM_DATA_DIR", value),
            None => std::env::remove_var("AIPM_DATA_DIR"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
