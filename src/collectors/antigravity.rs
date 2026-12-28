//! Antigravity's local conversation DB. Decode only the usage and identity
//! fields, skipping all unknown protobuf fields, including messages.
use super::local::{outcome, read_db, stamp, Counts};
use crate::{
    model::{SyncOutcome, UsageEvent},
    paths::home,
};
use prost::Message;
use std::collections::{HashMap, HashSet};

#[derive(Message)]
struct Timestamp {
    #[prost(int64, tag = "1")]
    seconds: i64,
    #[prost(int32, tag = "2")]
    nanos: i32,
}
#[derive(Message)]
struct GenerationRef {
    #[prost(uint64, tag = "3")]
    index: u64,
}
#[derive(Message)]
struct Step {
    #[prost(message, optional, tag = "1")]
    started: Option<Timestamp>,
    #[prost(message, optional, tag = "9")]
    usage: Option<Usage>,
    #[prost(message, optional, tag = "20")]
    generation: Option<GenerationRef>,
}
#[derive(Message)]
struct Usage {
    #[prost(uint32, tag = "1")]
    model: u32,
    #[prost(int64, tag = "2")]
    input: i64,
    #[prost(int64, tag = "3")]
    output: i64,
    #[prost(int64, tag = "4")]
    write: i64,
    #[prost(int64, tag = "5")]
    read: i64,
    #[prost(string, tag = "7")]
    request: String,
}
#[derive(Message)]
struct Generation {
    #[prost(message, optional, tag = "1")]
    info: Option<Metadata>,
}
#[derive(Message)]
struct Metadata {
    #[prost(message, optional, tag = "4")]
    usage: Option<Usage>,
    #[prost(string, tag = "19")]
    model: String,
}

fn model_name(db: &rusqlite::Connection, index: u64, model: u32) -> Option<String> {
    let mut stmt = db
        .prepare_cached("SELECT data FROM gen_metadata WHERE idx=?1")
        .ok()?;
    let mut rows = stmt.query([index]).ok()?;
    let blob = rows.next().ok()??.get_ref(0).ok()?.as_blob().ok()?;
    let meta = Generation::decode(blob).ok()?.info?;
    (meta.usage?.model == model
        && !meta.model.is_empty()
        && meta.model.len() < 100
        && meta
            .model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:/- ".contains(&b)))
    .then_some(meta.model)
}

fn conversation(
    db: &rusqlite::Connection,
    session: &str,
    events: &mut Vec<UsageEvent>,
    seen: &mut HashSet<String>,
) -> rusqlite::Result<()> {
    let mut stmt = db.prepare("SELECT idx,metadata FROM steps WHERE metadata IS NOT NULL")?;
    let mut rows = stmt.query([])?;
    let mut names = HashMap::new();
    while let Some(row) = rows.next()? {
        let Ok(blob) = row.get_ref(1)?.as_blob() else {
            continue;
        };
        let Ok(Step {
            usage: Some(u),
            started: Some(when),
            generation,
        }) = Step::decode(blob)
        else {
            continue;
        };
        let Some(time) = stamp(
            when.seconds
                .saturating_mul(1000)
                .saturating_add((when.nanos / 1_000_000) as i64),
        ) else {
            continue;
        };
        let index = generation.map(|g| g.index).unwrap_or_default();
        let name = names.entry(u.model).or_insert_with(|| {
            model_name(db, index, u.model).unwrap_or_else(|| format!("Antigravity #{}", u.model))
        });
        let key = if u.request.is_empty() {
            format!("{}:{}", session, row.get::<_, i64>(0)?)
        } else {
            u.request
        };
        let counts = Counts {
            input: u.input,
            output: u.output,
            write: u.write,
            read: u.read,
            reasoning: 0,
        };
        if let Some(e) = counts.event("antigravity", &key, name, time, 1) {
            if seen.insert(e.external_id.clone()) {
                events.push(e);
            }
        }
    }
    Ok(())
}

pub fn scan() -> SyncOutcome {
    let mut events = vec![];
    let mut seen = HashSet::new();
    let mut errors = 0;
    for client in ["antigravity", "antigravity-cli"] {
        let root = home().join(".gemini").join(client).join("conversations");
        let Ok(files) = std::fs::read_dir(root) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().and_then(|s| s.to_str()) != Some("db") {
                continue;
            }
            let session = path.file_stem().unwrap_or_default().to_string_lossy();
            if read_db(&path)
                .and_then(|mut c| {
                    let tx = c.transaction()?;
                    conversation(&tx, &session, &mut events, &mut seen)
                })
                .is_err()
            {
                errors += 1;
            }
        }
    }
    outcome("Antigravity", events, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_read_is_separate_and_duplicate_requests_are_ignored() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE steps(idx,metadata); CREATE TABLE gen_metadata(idx,data);")
            .unwrap();
        let usage = || {
            Some(Usage {
                model: 10,
                request: "call".into(),
                input: 8,
                read: 50,
                output: 4,
                ..Default::default()
            })
        };
        let step = Step {
            usage: usage(),
            started: Some(Timestamp {
                seconds: 1700000000,
                nanos: 0,
            }),
            generation: None,
        };
        c.execute(
            "INSERT INTO steps VALUES(1,?1),(2,?1)",
            [step.encode_to_vec()],
        )
        .unwrap();
        let generation = Generation {
            info: Some(Metadata {
                usage: usage(),
                model: "gemini-test".into(),
            }),
        };
        c.execute(
            "INSERT INTO gen_metadata VALUES(0,?1)",
            [generation.encode_to_vec()],
        )
        .unwrap();
        let mut events = vec![];
        conversation(&c, "s", &mut events, &mut HashSet::new()).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].model, "gemini-test");
        assert_eq!(
            (events[0].input_tokens, events[0].cache_read_tokens),
            (8, 50)
        );
    }
}
