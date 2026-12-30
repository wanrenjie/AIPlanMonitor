use std::collections::HashMap;
use std::fs;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::paths::{db_path, secrets_path};

pub(crate) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS plans (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  vendor TEXT NOT NULL,
  kind TEXT NOT NULL,
  quota_note TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS usage_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  external_id TEXT NOT NULL UNIQUE,
  source TEXT NOT NULL,
  plan_id TEXT NOT NULL,
  occurred_at TEXT NOT NULL,
  day TEXT NOT NULL,
  model TEXT NOT NULL DEFAULT '',
  input_tokens INTEGER NOT NULL DEFAULT 0,
  output_tokens INTEGER NOT NULL DEFAULT 0,
  cache_read_tokens INTEGER NOT NULL DEFAULT 0,
  cache_write_tokens INTEGER NOT NULL DEFAULT 0,
  reasoning_tokens INTEGER NOT NULL DEFAULT 0,
  requests INTEGER NOT NULL DEFAULT 0,
  cost_usd REAL,
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS sync_runs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  started_at TEXT NOT NULL,
  finished_at TEXT,
  source TEXT NOT NULL,
  status TEXT NOT NULL,
  message TEXT NOT NULL DEFAULT '',
  inserted INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS snapshots (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_usage_day ON usage_events(day);
CREATE INDEX IF NOT EXISTS idx_usage_plan ON usage_events(plan_id);
"#;

const DEFAULT_PLANS: &[(&str, &str, &str, &str, &str)] = &[
    ("x-super", "X Super（Grok + Cursor）", "xAI", "subscription", "周额度由 Grok 与 Cursor 共用，具体 token 上限官方未公布"),
    ("chatgpt", "ChatGPT / Codex", "OpenAI", "subscription", "ChatGPT 与 Codex 共用套餐额度，以本地 Codex 记录和手工登记为准"),
    ("openai-api", "OpenAI API", "OpenAI", "api", "按组织 Admin API 同步"),
    ("claude-code", "Claude / Claude Code", "Anthropic", "subscription", "Claude Code 本地记录；网页版可手工登记"),
    ("claude-api", "Claude API", "Anthropic", "api", "按组织 Admin API 同步"),
    ("openrouter", "OpenRouter", "OpenRouter", "api", "Management Key 可同步余额和近 30 天用量"),
    ("deepseek", "DeepSeek", "DeepSeek", "subscription", "API Key 可同步余额。网页、App 或订阅用量没有公开接口，可手工登记；本地 Codex / Claude Code 记录里的 DeepSeek 模型会归到这里"),
    ("gemini", "Gemini · Antigravity", "Google", "subscription", "Antigravity 中的 Gemini 模型额度"),
    ("glm", "GLM Coding Plan", "智谱", "subscription", "包月额度，可手工登记剩余比例或 token"),
    ("other-local", "其他本地模型", "本机", "local", "按客户端记录的模型名称展示"),
    ("manual", "其他 / 手工登记", "其他", "manual", "没有接口的套餐记在这里"),
];

pub fn connect() -> rusqlite::Result<Connection> {
    let conn = Connection::open(db_path())?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(conn)
}

pub fn init_db() -> rusqlite::Result<()> {
    let conn = connect()?;
    conn.execute_batch(SCHEMA)?;
    for plan in DEFAULT_PLANS {
        conn.execute(
            "INSERT OR IGNORE INTO plans (id, name, vendor, kind, quota_note) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![plan.0, plan.1, plan.2, plan.3, plan.4],
        )?;
    }
    Ok(())
}

pub fn load_secrets() -> HashMap<String, String> {
    let path = secrets_path();
    let Ok(text) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, String>>(&text).unwrap_or_default()
}

pub fn save_secrets(updates: &HashMap<String, Option<String>>) -> std::io::Result<()> {
    save_secrets_at(&secrets_path(), updates)
}

fn save_secrets_at(
    path: &std::path::Path,
    updates: &HashMap<String, Option<String>>,
) -> std::io::Result<()> {
    let previous: HashMap<String, String> = match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
        Err(e) => return Err(e),
    };
    let mut current = previous.clone();
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    let result = (|| {
        for (key, value) in updates {
            let Some(text) = value else { continue };
            if text.trim().is_empty() {
                current.remove(key);
            } else {
                current.insert(key.clone(), crate::vault::seal(text.trim())?);
            }
        }
        let bytes = serde_json::to_vec_pretty(&current)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        let write = std::io::Write::write_all(&mut file, &bytes).and_then(|_| file.sync_all());
        drop(file);
        let commit = write.and_then(|_| fs::rename(&temp, path));
        if commit.is_err() {
            let _ = fs::remove_file(&temp);
        }
        commit
    })();
    // Keep existing Keychain items until the replacement references are durable.
    let (retain, discard) = if result.is_ok() {
        (&current, &previous)
    } else {
        (&previous, &current)
    };
    for stored in discard.values() {
        if !retain.values().any(|value| value == stored) {
            crate::vault::forget(stored);
        }
    }
    result
}

#[test]
fn failed_save_preserves_existing_secret() {
    let dir = std::env::temp_dir().join(format!("aipm-vault-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.json");
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    let update = |s: &str| HashMap::from([("sample".into(), Some(s.into()))]);
    save_secrets_at(&path, &update("first")).unwrap();
    let original = fs::read(&path).unwrap();
    fs::create_dir(&temp).unwrap();
    assert!(save_secrets_at(&path, &update("second")).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    let old: HashMap<String, String> = serde_json::from_slice(&original).unwrap();
    assert_eq!(crate::vault::open(&old["sample"]).as_deref(), Some("first"));
    fs::remove_dir(&temp).unwrap();
    save_secrets_at(&path, &update("")).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

pub fn secret_status() -> Value {
    let secrets = load_secrets();
    json!({
        "openrouter": secrets.get("openrouter").map(|v| !v.is_empty()).unwrap_or(false),
        "openai_admin": secrets.get("openai_admin").map(|v| !v.is_empty()).unwrap_or(false),
        "anthropic_admin": secrets.get("anthropic_admin").map(|v| !v.is_empty()).unwrap_or(false),
        "deepseek": secrets.get("deepseek").map(|v| !v.is_empty()).unwrap_or(false),
    })
}

pub fn secret(name: &str) -> String {
    load_secrets()
        .get(name)
        .and_then(|value| crate::vault::open(value.trim()))
        .unwrap_or_default()
}

pub fn read_cursor_token(path: &std::path::Path) -> Option<String> {
    if !path.exists() {
        return None;
    }
    let open = |db: &std::path::Path| -> rusqlite::Result<Option<String>> {
        let conn = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let value: Option<rusqlite::types::Value> = conn
            .query_row(
                "SELECT value FROM ItemTable WHERE key = ?1",
                ["cursorAuth/accessToken"],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value.and_then(|item| match item {
            rusqlite::types::Value::Text(text) => Some(text),
            rusqlite::types::Value::Blob(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            _ => None,
        }))
    };
    // A locked client database can be retried without copying the user's profile.
    let value = open(path).ok()??;
    let text = value.trim().trim_matches('"').to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}
