use rusqlite::types::ValueRef;
use serde_json::{json, Map, Value};

use crate::db::connect;
use crate::timeutil::{now_hk, since_day};

const TOKEN_SUM: &str = "
  COALESCE(SUM(input_tokens), 0) AS input_tokens,
  COALESCE(SUM(output_tokens), 0) AS output_tokens,
  COALESCE(SUM(cache_read_tokens), 0) AS cache_read_tokens,
  COALESCE(SUM(cache_write_tokens), 0) AS cache_write_tokens,
  COALESCE(SUM(reasoning_tokens), 0) AS reasoning_tokens,
  COALESCE(SUM(input_tokens + output_tokens), 0) AS total_tokens,
  COALESCE(SUM(requests), 0) AS requests,
  COALESCE(SUM(cost_usd), 0) AS cost_usd
";

fn cell(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => json!(number),
        ValueRef::Real(number) => json!(number),
        ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => json!(String::from_utf8_lossy(bytes)),
    }
}

fn rows(
    conn: &rusqlite::Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(sql)?;
    let names: Vec<String> = stmt
        .column_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    let mut query = stmt.query(params)?;
    let mut out = Vec::new();
    while let Some(row) = query.next()? {
        let mut map = Map::new();
        for (index, name) in names.iter().enumerate() {
            map.insert(name.clone(), cell(row.get_ref(index)?));
        }
        out.push(Value::Object(map));
    }
    Ok(out)
}

pub fn summary(days: i64) -> rusqlite::Result<Value> {
    let conn = connect()?;
    dashboard(&conn, days)
}

fn range_start(conn: &rusqlite::Connection, days: i64) -> rusqlite::Result<String> {
    if days == 0 {
        conn.query_row(
            "SELECT coalesce(min(day),?1) FROM usage_events WHERE day<=?1",
            [since_day(1)],
            |r| r.get(0),
        )
    } else {
        Ok(since_day(days))
    }
}

fn dashboard(conn: &rusqlite::Connection, days: i64) -> rusqlite::Result<Value> {
    let tx = conn.unchecked_transaction()?;
    let since = range_start(conn, days)?;
    let today = now_hk().date_naive().to_string();
    let period = "e.day BETWEEN ?1 AND ?2";
    let args: &[&dyn rusqlite::ToSql] = &[&since, &today];
    let aggregate = |select: &str, group: &str| {
        rows(
            &tx,
            &format!(
                "SELECT {select}, {TOKEN_SUM} FROM usage_events e
             LEFT JOIN plans p ON p.id=e.plan_id WHERE {period}
             GROUP BY {group} ORDER BY total_tokens DESC, e.plan_id"
            ),
            args,
        )
    };
    let plan = "e.plan_id, COALESCE(p.name,e.plan_id) AS plan_name";
    let by_source = aggregate("e.source, MAX(e.day) AS last_day", "e.source")?;
    let by_plan = aggregate(plan, "e.plan_id")?;
    let by_model = aggregate(&format!("{plan}, e.model"), "e.plan_id,e.model")?;
    let by_day = rows(&tx, &format!("SELECT e.day, {TOKEN_SUM} FROM usage_events e WHERE {period} GROUP BY day ORDER BY day"), args)?;
    let hours = if days == 1 {
        rows(
            &tx,
            &format!(
                "SELECT substr(occurred_at,12,2) AS hour, {TOKEN_SUM}
          FROM usage_events WHERE day = ?1 GROUP BY hour ORDER BY hour"
            ),
            &[&today],
        )?
    } else {
        vec![]
    };
    let plans = rows(
        &tx,
        "SELECT p.id,p.name,coalesce(sum(e.input_tokens+e.output_tokens),0) AS month_used
         FROM plans p LEFT JOIN usage_events e ON p.id=e.plan_id
         AND e.day BETWEEN date(?1,'start of month') AND ?1
         WHERE p.enabled=1 GROUP BY p.id ORDER BY p.name",
        &[&today],
    )?;
    let mut snapshots = Map::new();
    for row in rows(
        &tx,
        "SELECT key,value,updated_at FROM snapshots WHERE key IN ('deepseek','openrouter','cursor','codex','glm','gemini','grok') OR key LIKE 'quota:%'",
        &[],
    )? {
        if let (Some(key), Some(value)) = (row["key"].as_str(), row["value"].as_str()) {
            if let Ok(mut data) = serde_json::from_str::<Value>(value) {
                if !data.is_object(){continue;}
                data["updated_at"]=row["updated_at"].clone();
                snapshots.insert(key.to_owned(), data);
            }
        }
    }
    let last_sync = rows(
        &tx,
        "SELECT source,status,
         CASE WHEN instr(message,'HTTP ')>0 THEN substr(message,1,instr(message,'HTTP ')+7)
              ELSE message END AS message, finished_at FROM sync_runs
         WHERE id IN (SELECT MAX(id) FROM sync_runs GROUP BY source) ORDER BY id",
        &[],
    )?;
    Ok(
        json!({ "days":days, "today":today, "since":since, "by_plan":by_plan,
        "by_source":by_source, "by_model":by_model, "by_day":by_day, "hours":hours, "plans":plans,
        "last_sync":last_sync, "snapshots":snapshots, "keys":crate::db::secret_status() }),
    )
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    plan: Option<String>,
    model: Option<String>,
    day: Option<String>,
    hour: Option<String>,
    month: Option<String>,
    source: Option<String>,
    search: String,
    page: u32,
}

pub fn events(days: i64, filter: &Filter) -> rusqlite::Result<Value> {
    let conn = connect()?;
    event_page(&conn, days, filter)
}

fn event_page(conn: &rusqlite::Connection, days: i64, f: &Filter) -> rusqlite::Result<Value> {
    let since = range_start(conn, days)?;
    let today = now_hk().date_naive().to_string();
    let region = "FROM usage_events e LEFT JOIN plans p ON p.id=e.plan_id
        WHERE e.day BETWEEN ?1 AND ?2 AND (?3 IS NULL OR e.plan_id=?3)
        AND (?4 IS NULL OR e.model=?4) AND (?5 IS NULL OR e.day=?5)
        AND (?6 IS NULL OR substr(e.occurred_at,12,2)=?6)
        AND (?7='' OR instr(lower(e.model||' '||coalesce(p.name,e.plan_id)), lower(?7))>0)
        AND (?8 IS NULL OR substr(e.day,1,7)=?8) AND (?9 IS NULL OR e.source=?9)";
    let tx = conn.unchecked_transaction()?;
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![
        &since, &today, &f.plan, &f.model, &f.day, &f.hour, &f.search, &f.month, &f.source,
    ];
    let count: i64 = tx.query_row(
        &format!("SELECT COUNT(*) {region}"),
        params.as_slice(),
        |row| row.get(0),
    )?;
    let limit = 40;
    let page = (f.page as i64).min((count - 1).max(0) / limit);
    let offset = page * limit;
    params.extend([&limit as &dyn rusqlite::ToSql, &offset]);
    let items = rows(
        &tx,
        &format!(
            "SELECT e.day,e.occurred_at,e.model,e.plan_id,e.source,
        coalesce(p.name,e.plan_id) AS plan_name,input_tokens,output_tokens,cache_read_tokens,
        cache_write_tokens,reasoning_tokens,requests,cost_usd,
        CASE WHEN e.source IN ('manual','import','cursor-dashboard') THEN e.note ELSE '' END AS note
        {region} ORDER BY e.occurred_at DESC,e.id DESC LIMIT ?10 OFFSET ?11"
        ),
        &params,
    )?;
    Ok(json!({"items":items,"count":count,"page":page,"size":limit}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashboard_matches_hourly_details_and_pagination() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(crate::db::SCHEMA).unwrap();
        let today = since_day(1);
        for i in 0..42 {
            let day = if i == 41 { since_day(2) } else { today.clone() };
            conn.execute("INSERT INTO usage_events(external_id,source,plan_id,model,occurred_at,day,input_tokens,output_tokens,cache_read_tokens,note)
            VALUES (?1,'codex-local','chatgpt','model-X',?2,?3,10,2,98,'private file')",
            rusqlite::params![i,format!("{day}T15:03:00+08:00"),day]).unwrap();
        }
        let data = dashboard(&conn, 1).unwrap();
        for group in ["hours", "by_day", "by_plan", "by_model", "by_source"] {
            assert_eq!(data[group][0]["total_tokens"], 41 * 12);
        }
        assert_eq!(
            dashboard(&conn, 7).unwrap()["by_model"][0]["total_tokens"],
            42 * 12
        );
        let mut by_source = Filter {
            source: Some("codex-local".into()),
            month: Some(today[..7].into()),
            ..Default::default()
        };
        assert!(
            event_page(&conn, 0, &by_source).unwrap()["count"]
                .as_u64()
                .unwrap()
                >= 41
        );
        by_source.source = Some("other".into());
        assert_eq!(event_page(&conn, 0, &by_source).unwrap()["count"], 0);
        assert_eq!(
            dashboard(&conn, 0).unwrap()["by_source"][0]["total_tokens"],
            42 * 12
        );
        let mut f = Filter {
            search: "MODEL-x".into(),
            hour: Some("15".into()),
            day: Some(today),
            plan: Some("chatgpt".into()),
            ..Default::default()
        };
        let first = event_page(&conn, 7, &f).unwrap();
        assert_eq!(first["count"], 41);
        assert_eq!(first["items"].as_array().unwrap().len(), 40);
        assert_eq!(first["items"][0]["note"], "");
        f.page = 1;
        assert_eq!(
            event_page(&conn, 7, &f).unwrap()["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        f.hour = Some("16".into());
        assert_eq!(event_page(&conn, 7, &f).unwrap()["count"], 0);
    }
}
