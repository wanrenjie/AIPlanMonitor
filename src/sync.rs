use rusqlite::params;
use crate::collectors::anthropic::sync_anthropic;
use crate::collectors::claude::scan_claude;
use crate::collectors::codex_account;
use crate::collectors::cursor::sync_cursor;
use crate::collectors::deepseek::sync_deepseek;
use crate::collectors::openai::sync_openai;
use crate::collectors::openrouter::sync_openrouter;
use crate::db::connect;
use crate::model::{SyncOutcome, SyncResult, UsageEvent};
use crate::timeutil::now_hk;

fn save_events(conn: &rusqlite::Connection, events: &[UsageEvent]) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare(
        r#"
        INSERT INTO usage_events (
          external_id, source, plan_id, occurred_at, day, model,
          input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
          reasoning_tokens, requests, cost_usd, note
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        ON CONFLICT(external_id) DO UPDATE SET
          occurred_at = excluded.occurred_at,
          day = excluded.day,
          model = excluded.model,
          input_tokens = excluded.input_tokens,
          output_tokens = excluded.output_tokens,
          cache_read_tokens = excluded.cache_read_tokens,
          cache_write_tokens = excluded.cache_write_tokens,
          reasoning_tokens = excluded.reasoning_tokens,
          requests = excluded.requests,
          cost_usd = excluded.cost_usd,
          note = excluded.note
        "#,
    )?;
    for event in events {
        stmt.execute(params![
            event.external_id,
            event.source,
            event.plan_id,
            event.occurred_at,
            event.day,
            event.model,
            event.input_tokens,
            event.output_tokens,
            event.cache_read_tokens,
            event.cache_write_tokens,
            event.reasoning_tokens,
            event.requests,
            event.cost_usd,
            event.note,
        ])?;
    }
    Ok(events.len() as i64)
}

fn record(conn: &rusqlite::Connection, source: &str, status: &str, message: &str, inserted: i64) -> rusqlite::Result<()> {
    let now = now_hk().to_rfc3339();
    conn.execute(
        "INSERT INTO sync_runs (started_at, finished_at, source, status, message, inserted) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![now, now, source, status, message, inserted],
    )?;
    Ok(())
}

fn status_for(message: &str) -> &'static str {
    if message.contains("失败") || message.contains("出错") {
        "error"
    } else if message.starts_with('未') {
        "skipped"
    } else {
        "ok"
    }
}

type Job = (&'static str, fn() -> SyncOutcome, Option<&'static str>);

pub fn save_grok(snapshot: Option<serde_json::Value>) -> rusqlite::Result<()> {
    let conn = connect()?;
    let tx = conn.unchecked_transaction()?;
    if let Some(value) = snapshot {
        tx.execute(
            "INSERT INTO snapshots (key, value, updated_at) VALUES ('grok', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![value.to_string(), now_hk().to_rfc3339()],
        )?;
        record(&tx, "grok", "ok", "Grok 周额度已自动更新。", 0)?;
    } else {
        record(&tx, "grok", "skipped", "暂未读到周额度。可打开 Grok 查看，仅在页面提示登录时验证 X。", 0)?;
    }
    tx.commit()
}

pub fn refresh_deepseek() -> String {
    run_jobs(vec![("deepseek", sync_deepseek, None)]).remove(0).message
}

pub fn run_sync(read_browser: bool) -> Vec<SyncResult> {
    let mut jobs: Vec<Job> = vec![
        ("codex", codex_account::sync, Some("codex-local")),
        ("claude", scan_claude, Some("claude-local")),
        ("zcode", crate::collectors::local::zcode, Some("zcode")),
        ("opencode", crate::collectors::local::opencode, Some("opencode")),
        ("antigravity", crate::collectors::antigravity::scan, None),
        ("deepseek-desktop", crate::collectors::local::dsh, None),
        ("grok-build", crate::collectors::local::grok_build, Some("grok-build")),
        ("glm", crate::collectors::glm::sync_glm, None),
        ("gemini", crate::collectors::gemini::sync_gemini, None),
        ("cursor", sync_cursor, Some("cursor-dashboard")),
        ("openrouter", sync_openrouter, None),
        ("openai", sync_openai, None),
        ("anthropic", sync_anthropic, None),
        ("deepseek", sync_deepseek, None),
    ];
    if read_browser {
        jobs.insert(0, ("grok", crate::collectors::grok::sync_grok, None));
    }
    run_jobs(jobs)
}

pub fn connect_grok() -> String {
    fn wait_for_dashboard() -> SyncOutcome {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let outcome = crate::collectors::grok::sync_grok();
            if outcome.snapshot.is_some() || std::time::Instant::now() >= deadline {
                return outcome;
            }
        }
    }
    run_jobs(vec![("grok", wait_for_dashboard, None)])
        .into_iter()
        .next()
        .map(|result| result.message)
        .unwrap_or_else(|| "未读取到 Grok 额度".into())
}

fn run_jobs(jobs: Vec<Job>) -> Vec<SyncResult> {
    let mut results = Vec::new();
    let Ok(conn) = connect() else {
        return vec![SyncResult {
            source: "db".into(),
            status: "error".into(),
            message: "无法打开本地数据库".into(),
            inserted: 0,
        }];
    };
    for (source, job, replace) in jobs {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)) {
            Ok(outcome) => {
                let write = (|| -> rusqlite::Result<i64> {
                    // Keep the previous snapshot visible until every row has been written.
                    let tx = conn.unchecked_transaction()?;
                    if let Some(source_name) = replace {
                        if !outcome.events.is_empty() && status_for(&outcome.message) == "ok" {
                            tx.execute("DELETE FROM usage_events WHERE source = ?1", [source_name])?;
                        }
                    }
                    let inserted = save_events(&tx, &outcome.events)?;
                    if let Some(snapshot) = &outcome.snapshot {
                        if snapshot.as_object().map(|obj| !obj.is_empty()).unwrap_or(false) {
                            tx.execute(
                                "INSERT INTO snapshots (key, value, updated_at) VALUES (?1, ?2, ?3)
                                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                                params![source, snapshot.to_string(), now_hk().to_rfc3339()],
                            )?;
                        }
                    }
                    tx.commit()?;
                    Ok(inserted)
                })();
                match write {
                    Ok(inserted) => {
                        let status = status_for(&outcome.message);
                        let _ = record(&conn, source, status, &outcome.message, inserted);
                        results.push(SyncResult {
                            source: source.into(),
                            status: status.into(),
                            message: outcome.message,
                            inserted,
                        });
                    }
                    Err(error) => {
                        let message = format!("{source} 同步出错：{error}");
                        let _ = record(&conn, source, "error", &message, 0);
                        results.push(SyncResult {
                            source: source.into(),
                            status: "error".into(),
                            message,
                            inserted: 0,
                        });
                    }
                }
            }
            Err(_) => {
                let message = format!("{source} 同步出错");
                let _ = record(&conn, source, "error", &message, 0);
                results.push(SyncResult {
                    source: source.into(),
                    status: "error".into(),
                    message,
                    inserted: 0,
                });
            }
        }
    }
    results
}
