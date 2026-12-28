//! Read only local client usage metadata. Never persist prompts, session paths or tool output.
use super::jsonl::as_i64;
use crate::{
    model::{SyncOutcome, UsageEvent},
    paths::home,
    timeutil::{hk, parse_time},
};
use chrono::{DateTime, FixedOffset};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};
use walkdir::WalkDir;

pub(super) fn read_db(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
    Ok(c)
}

pub(super) fn stamp(ms: i64) -> Option<DateTime<FixedOffset>> {
    let t = DateTime::from_timestamp_millis(ms)?.with_timezone(&hk());
    (ms >= 1_577_836_800_000 && ms <= crate::timeutil::now_hk().timestamp_millis() + 300_000)
        .then_some(t)
}

fn plan(model: &str) -> &'static str {
    let m = model.to_ascii_lowercase();
    if m.contains("deepseek") {
        "deepseek"
    } else if m.contains("glm") {
        "glm"
    } else if m.contains("gemini") {
        "gemini"
    } else if m.contains("grok") {
        "x-super"
    } else if m.contains("claude") {
        "claude-code"
    } else if m.contains("gpt") {
        "openai-api"
    } else {
        "other-local"
    }
}

#[derive(Default, Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Counts {
    pub input: i64,
    pub output: i64,
    pub read: i64,
    pub write: i64,
    pub reasoning: i64,
}
impl Counts {
    fn inclusive(mut self) -> Self {
        if self.input >= self.read + self.write {
            self.input -= self.read + self.write;
        }
        self
    }
    pub fn event(
        self,
        source: &str,
        id: &str,
        model: &str,
        time: DateTime<FixedOffset>,
        calls: i64,
    ) -> Option<UsageEvent> {
        let model = model.trim();
        if id.is_empty()
            || model.is_empty()
            || model.len() > 160
            || [
                self.input,
                self.output,
                self.read,
                self.write,
                self.reasoning,
            ]
            .iter()
            .any(|v| !(0..=1_000_000_000_000).contains(v))
            || self.input + self.output + self.read + self.write == 0
        {
            return None;
        }
        Some(UsageEvent {
            external_id: format!("{source}:{id}"),
            source: source.into(),
            plan_id: plan(model).into(),
            occurred_at: time.to_rfc3339(),
            day: time.date_naive().to_string(),
            model: model.to_owned(),
            input_tokens: self.input,
            output_tokens: self.output,
            cache_read_tokens: self.read,
            cache_write_tokens: self.write,
            reasoning_tokens: self.reasoning,
            requests: calls.max(1),
            cost_usd: None,
            note: String::new(),
        })
    }
}

pub(super) fn outcome(name: &str, events: Vec<UsageEvent>, errors: usize) -> SyncOutcome {
    let message = if errors > 0 {
        format!(
            "{name} 有 {errors} 个文件读取失败，已读取 {} 条",
            events.len()
        )
    } else if events.is_empty() {
        format!("未找到 {name} 的本地 Token 记录")
    } else {
        format!("{name} 已读取 {} 条本地用量", events.len())
    };
    SyncOutcome {
        events,
        message,
        snapshot: None,
    }
}

fn coding_db(c: &Connection, zcode: bool) -> rusqlite::Result<Vec<UsageEvent>> {
    let source = if zcode { "zcode" } else { "opencode" };
    let mut result = Vec::new();
    let mut linked = HashSet::new();
    // New ZCode versions record every request, including calls without a chat message.
    let has_table = |name: &str| {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            [name],
            |r| r.get::<_, bool>(0),
        )
    };
    if zcode && has_table("model_usage")? {
        let mut stmt = c.prepare(
            "SELECT id,assistant_message_id,model_id,started_at,input_tokens,output_tokens,
            cache_read_input_tokens,cache_creation_input_tokens,reasoning_tokens FROM model_usage
            WHERE (input_tokens>0 OR output_tokens>0) AND model_id IS NOT NULL",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let Some(time) = stamp(row.get(3)?) else {
                continue;
            };
            let number = |i: usize| row.get::<_, i64>(i).unwrap_or_default();
            let counts = Counts {
                input: number(4),
                output: number(5),
                read: number(6),
                write: number(7),
                reasoning: number(8),
            };
            if let Some(event) = counts.inclusive().event(
                source,
                &format!("call:{}", row.get::<_, String>(0)?),
                &row.get::<_, String>(2)?,
                time,
                1,
            ) {
                if let Some(id) = row.get::<_, Option<String>>(1)? {
                    linked.insert(id);
                }
                result.push(event);
            }
        }
    }
    if !has_table("message")? {
        return Ok(result);
    }
    let mut stmt = c.prepare(
        "SELECT id,time_created,
        coalesce(json_extract(data,'$.modelID'), json_extract(data,'$.modelId')),
        json_extract(data,'$.tokens')
        FROM message WHERE json_valid(data) AND json_extract(data,'$.role')='assistant'
        AND json_type(data,'$.tokens')='object' ORDER BY time_created,id",
    )?;
    let mut rows = stmt.query([])?;
    let mut earlier = HashMap::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let ms: i64 = row.get(1)?;
        let Some(time) = stamp(ms) else { continue };
        let Some(model) = row.get::<_, Option<String>>(2)? else {
            continue;
        };
        let Ok(t) = serde_json::from_str::<Value>(&row.get::<_, String>(3)?) else {
            continue;
        };
        let mut counts = Counts {
            input: as_i64(t.get("input")),
            output: as_i64(t.get("output")),
            reasoning: as_i64(t.get("reasoning")),
            read: as_i64(t.pointer("/cache/read")),
            write: as_i64(t.pointer("/cache/write")),
        };
        if zcode {
            // A fork copies historical messages with new IDs but unchanged timestamps and counters.
            // A linked request takes precedence even when the copy appears first.
            let key = (ms, model.clone(), counts);
            if linked.contains(&id) {
                earlier.insert(key, None);
            } else {
                earlier.entry(key).or_insert(Some(id));
            }
        } else {
            // OpenCode stores cache separately. Reasoning can be separate or included in output.
            let total = as_i64(t.get("total"));
            if total > 0
                && total
                    == counts.input + counts.output + counts.read + counts.write + counts.reasoning
            {
                counts.output += counts.reasoning;
            }
            if let Some(event) = counts.event(source, &id, &model, time, 1) {
                result.push(event);
            }
        }
    }
    for ((ms, model, counts), id) in earlier {
        if let (Some(id), Some(time)) = (id, stamp(ms)) {
            if let Some(event) =
                counts
                    .inclusive()
                    .event(source, &format!("msg:{id}"), &model, time, 1)
            {
                result.push(event);
            }
        }
    }
    Ok(result)
}

fn coding(name: &str, path: &Path, zcode: bool) -> SyncOutcome {
    if !path.is_file() {
        return outcome(name, vec![], 0);
    }
    match read_db(path).and_then(|mut c| {
        let tx = c.transaction()?;
        coding_db(&tx, zcode)
    }) {
        Ok(rows) => outcome(name, rows, 0),
        Err(_) => outcome(name, vec![], 1),
    }
}
pub fn zcode() -> SyncOutcome {
    coding("ZCode", &home().join(".zcode/cli/db/db.sqlite"), true)
}
pub fn opencode() -> SyncOutcome {
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"));
    coding("OpenCode", &root.join("opencode/opencode.db"), false)
}

fn grok_turn(
    session: &str,
    id: &str,
    time: DateTime<FixedOffset>,
    turn: &Value,
    events: &mut Vec<UsageEvent>,
) {
    let mut add = |model: &str, t: &Value| {
        let counts = Counts {
            input: as_i64(t.get("inputTokens")),
            output: as_i64(t.get("outputTokens")),
            read: as_i64(t.get("cachedReadTokens")),
            write: as_i64(t.get("cacheCreationTokens")),
            reasoning: as_i64(t.get("reasoningTokens")),
        };
        if let Some(event) = counts.inclusive().event(
            "grok-build",
            &format!("{session}:{id}:{model}"),
            model,
            time,
            as_i64(t.get("modelCalls")),
        ) {
            events.push(event);
        }
    };
    if let Some(models) = turn
        .get("modelUsage")
        .and_then(Value::as_object)
        .filter(|v| !v.is_empty())
    {
        for (name, t) in models {
            add(name, t)
        }
    } else {
        add(
            turn["primaryModelId"].as_str().unwrap_or("Grok Build"),
            turn,
        );
    }
}
fn grok_session(dir: &Path, events: &mut Vec<UsageEvent>) -> std::io::Result<()> {
    let id = dir.file_name().unwrap_or_default().to_string_lossy();
    let path = dir.join("usage.json");
    if path.exists() {
        let summary: Value = serde_json::from_reader(BufReader::new(File::open(path)?))?;
        for (i, t) in summary["turns"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if let Some(time) = t["endedAt"].as_str().and_then(parse_time) {
                grok_turn(
                    &id,
                    &t["turnNumber"].as_u64().unwrap_or(i as u64).to_string(),
                    time,
                    t,
                    events,
                );
            }
        }
    } else if dir.join("updates.jsonl").exists() {
        for line in BufReader::new(File::open(dir.join("updates.jsonl"))?).lines() {
            let line = line?;
            if !line.contains("turn_completed") {
                continue;
            }
            let Ok(r) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let u = &r["params"]["update"];
            if u["sessionUpdate"] != "turn_completed" {
                continue;
            }
            let Some(time) = stamp(as_i64(r.get("timestamp")).saturating_mul(1000)) else {
                continue;
            };
            let marker = u["prompt_id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| time.timestamp().to_string());
            grok_turn(&id, &marker, time, &u["usage"], events);
        }
    }
    Ok(())
}
pub fn grok_build() -> SyncOutcome {
    let mut events = vec![];
    let mut errors = 0;
    for d in WalkDir::new(home().join(".grok/sessions"))
        .min_depth(2)
        .max_depth(2)
        .into_iter()
        .flatten()
    {
        if d.file_type().is_dir() && grok_session(d.path(), &mut events).is_err() {
            errors += 1
        }
    }
    outcome("Grok Build", events, errors)
}
#[derive(serde::Deserialize)]
struct LogRecord {
    #[serde(rename = "type")]
    kind: String,
    time: i64,
    data: LogData,
}
#[derive(serde::Deserialize)]
struct LogData {
    message: LogMessage,
    usage: Value,
}
#[derive(serde::Deserialize)]
struct LogMessage {
    id: String,
    source: LogModel,
}
#[derive(serde::Deserialize)]
struct LogModel {
    model: String,
}

fn dsh_records(reader: impl BufRead, events: &mut Vec<UsageEvent>) -> std::io::Result<()> {
    for line in reader.lines() {
        let line = line?;
        if !line.contains("assistant/message") {
            continue;
        }
        let Ok(r) = serde_json::from_str::<LogRecord>(&line) else {
            continue;
        };
        if r.kind != "assistant/message" {
            continue;
        }
        let Some(time) = stamp(r.time) else { continue };
        let u = r.data.usage;
        let c = Counts {
            input: as_i64(u.get("inputTokens")),
            output: as_i64(u.get("outputTokens")),
            read: as_i64(u.get("cacheReadTokens")),
            write: as_i64(u.get("cacheWriteTokens")),
            reasoning: as_i64(u.get("reasoningTokens")),
        };
        if let Some(event) = c.event(
            "deepseek-desktop",
            &r.data.message.id,
            &r.data.message.source.model,
            time,
            1,
        ) {
            events.push(event)
        }
    }
    Ok(())
}

pub fn dsh() -> SyncOutcome {
    let mut events = vec![];
    let mut errors = 0;
    for p in WalkDir::new(home().join(".dsh/sessions"))
        .max_depth(4)
        .into_iter()
        .flatten()
    {
        if !p.file_type().is_file() || p.file_name() != "session.v4.jsonl.zstd" {
            continue;
        }
        let read = File::open(p.path())
            .and_then(zstd::stream::read::Decoder::new)
            .and_then(|stream| dsh_records(BufReader::new(stream), &mut events));
        if read.is_err() {
            errors += 1;
        }
    }
    outcome("DeepSeek 桌面端", events, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copied_messages_and_new_usage_do_not_stack() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(r#"CREATE TABLE model_usage(id,assistant_message_id,model_id,started_at,input_tokens,output_tokens,cache_read_input_tokens,cache_creation_input_tokens,reasoning_tokens);
        CREATE TABLE message(id,time_created,data);
        INSERT INTO model_usage VALUES('c','original','GLM-test',1700000000000,100,20,80,0,5);
        INSERT INTO message VALUES ('original',1700000000000,'{"role":"assistant","modelId":"GLM-test","tokens":{"input":100,"output":20,"cache":{"read":80}}}');
        INSERT INTO message SELECT 'copy',time_created,data FROM message;
        INSERT INTO message VALUES('old',1699999999999,'{"role":"assistant","modelID":"deepseek-test","tokens":{"input":32,"output":6,"cache":{"read":20}}}');"#).unwrap();
        let rows = coding_db(&c, true).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (
                rows[0].input_tokens,
                rows[0].output_tokens,
                rows[0].cache_read_tokens
            ),
            (20, 20, 80)
        );
        assert_eq!(rows[1].plan_id, "deepseek");
        assert_eq!(rows[1].input_tokens, 12);
        let oc = coding_db(&c, false).unwrap();
        assert_eq!(oc.last().unwrap().input_tokens, 100);
    }
    #[test]
    fn dsh_counts_only_final_message() {
        let mut rows = vec![];
        let data=br#"{"type":"assistant/message","time":1700000000000,"data":{"message":{"id":"a","source":{"model":"deepseek-test"}},"usage":{"inputTokens":5,"outputTokens":3,"cacheReadTokens":20}}}
{"type":"step/end","time":1700000000000,"data":{"message":{"id":"b","source":{"model":"deepseek-test"}},"usage":{"inputTokens":5}}}"#;
        dsh_records(&data[..], &mut rows).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].input_tokens, 5);
    }
    #[test]
    fn grok_model_breakdown_wins_over_turn_sum() {
        let mut rows = vec![];
        let data = serde_json::json!({"inputTokens":500,"modelUsage":{"grok-test":{"inputTokens":500,"cachedReadTokens":400,"outputTokens":15,"modelCalls":4}}});
        grok_turn("a", "1", stamp(1700000000000).unwrap(), &data, &mut rows);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].input_tokens, rows[0].requests), (100, 4));
    }
}
#[test]
#[ignore = "reads locally installed clients in read-only mode"]
fn audit_clients() {
    for scan in [opencode, zcode, super::antigravity::scan, dsh, grok_build] {
        let start = std::time::Instant::now();
        let result = scan();
        let mut totals = std::collections::BTreeMap::new();
        let mut ids = HashSet::new();
        for e in &result.events {
            let row = totals
                .entry((e.plan_id.clone(), e.model.clone()))
                .or_insert((0, 0i64, String::new()));
            row.0 += 1;
            row.1 += e.input_tokens + e.output_tokens;
            if row.2 < e.day {
                row.2 = e.day.clone();
            }
            ids.insert(&e.external_id);
        }
        println!(
            "{} · {:?} · {} distinct · {:?}",
            result.message,
            start.elapsed(),
            ids.len(),
            totals
        );
        assert_eq!(ids.len(), result.events.len());
        assert!(!result.message.contains("失败"));
    }
}
