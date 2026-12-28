use std::collections::HashMap;

use crate::db::connect;
use crate::timeutil::{day_hk, now_hk};

pub fn add_manual(
    plan_id: &str,
    model: &str,
    input_tokens: i64,
    output_tokens: i64,
    cost_usd: Option<f64>,
    note: &str,
) -> Result<(), String> {
    let occurred = now_hk();
    let external = format!("manual:{}:{plan_id}", occurred.to_rfc3339());
    let conn = connect().map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO usage_events (external_id, source, plan_id, occurred_at, day, model, input_tokens, output_tokens, requests, cost_usd, note)
         VALUES (?1, 'manual', ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9)",
        rusqlite::params![
            external,
            plan_id,
            occurred.to_rfc3339(),
            day_hk(occurred),
            model,
            input_tokens,
            output_tokens,
            cost_usd,
            note
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn import_csv(text: &str) -> Result<usize, String> {
    let conn = connect().map_err(|e| e.to_string())?;
    import_into(&conn, text)
}

fn import_into(conn: &rusqlite::Connection, text: &str) -> Result<usize, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let mut inserted = 0;
    for (index, row) in reader.deserialize::<HashMap<String, String>>().enumerate() {
        let error = |reason: &str| format!("第 {} 条记录：{reason}", index + 1);
        let row = row.map_err(|_| error("请检查 CSV 列数和格式"))?;
        let get = |name: &str| row.get(name).map(String::as_str).filter(|s| !s.is_empty());
        let day = get("date").or_else(|| get("day")).unwrap_or("");
        if day.len() != 10 || chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_err() {
            return Err(error("日期应为 YYYY-MM-DD"));
        }
        let plan = get("plan").or_else(|| get("plan_id")).unwrap_or("manual");
        let known: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM plans WHERE id=?1 AND enabled=1)",
                [plan],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !known {
            return Err(error("无法识别套餐 ID"));
        }
        let count = |name: &str| {
            get(name)
                .unwrap_or("0")
                .parse::<i64>()
                .ok()
                .filter(|v| (0..=9_007_199_254_740_991).contains(v))
                .ok_or_else(|| error(&format!("{name} 应为非负整数")))
        };
        let input = count("input_tokens")?;
        let output = count("output_tokens")?;
        let cached = count("cache_read_tokens")?;
        let requests = count("requests")?;
        let cost = get("cost_usd")
            .map(|s| {
                s.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .ok_or_else(|| error("请检查费用"))
            })
            .transpose()?;
        if input + output + cached + requests == 0 && cost.is_none() {
            return Err(error("请填写用量并检查表头"));
        }
        let model = get("model").unwrap_or("");
        let external = format!("import:{day}:{plan}:{model}:{}", index + 1);
        tx.execute(
            "INSERT INTO usage_events (external_id, source, plan_id, occurred_at, day, model, input_tokens, output_tokens, cache_read_tokens, requests, cost_usd, note)
             VALUES (?1, 'import', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(external_id) DO UPDATE SET input_tokens=excluded.input_tokens, output_tokens=excluded.output_tokens,
              cache_read_tokens=excluded.cache_read_tokens, requests=excluded.requests, cost_usd=excluded.cost_usd, note=excluded.note",
            rusqlite::params![external,plan,format!("{day}T12:00:00+08:00"),day,model,input,output,cached,requests,cost,get("note").unwrap_or("")],
        ).map_err(|e|e.to_string())?;
        inserted += 1;
    }
    if inserted == 0 {
        return Err("没有记录，请粘贴表头和数据行".into());
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_rolls_back_bad_rows_and_reimport_is_idempotent() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(crate::db::SCHEMA).unwrap();
        conn.execute(
            "INSERT INTO plans(id,name,vendor,kind) VALUES('manual','Manual','','')",
            [],
        )
        .unwrap();
        let csv = "date,input_tokens,output_tokens\n2026-12-21,12,14";
        let count = || {
            conn.query_row("SELECT COUNT(*) FROM usage_events", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };
        for bad in [
            "2026-12-22,-1,10",
            "2026-02-30,4,1",
            "2026-12-22,x,1",
            "broken",
        ] {
            assert!(import_into(&conn, &format!("{csv}\n{bad}")).is_err());
            assert_eq!(count(), 0);
        }
        assert_eq!(import_into(&conn, csv), Ok(1));
        assert_eq!(import_into(&conn, csv), Ok(1));
        assert_eq!(count(), 1);
    }
}
