use chrono::{DateTime, FixedOffset};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::collectors::jsonl::as_f64;
use crate::timeutil::{now_hk, parse_time};

// Limit updates can occur without a new billable event, or in an older session file.
#[derive(Default)]
pub struct CodexLimits {
    latest: Option<(DateTime<FixedOffset>, Value)>,
}
impl CodexLimits {
    pub fn observe(&mut self, record: &Value) {
        let Some(limits) = record
            .pointer("/payload/rate_limits")
            .filter(|v| v.is_object())
        else {
            return;
        };
        if !matches!(limits["limit_id"].as_str(), None | Some("codex")) {
            return;
        }
        let Some(at) = record["timestamp"].as_str().and_then(parse_time) else {
            return;
        };
        if self.latest.as_ref().is_some_and(|(prev, _)| at <= *prev) {
            return;
        }
        let windows: Vec<_> = ["primary", "secondary"]
            .into_iter()
            .filter_map(|name| {
                let w = &limits[name];
                let used = as_f64(w.get("used_percent")).filter(|n| n.is_finite() && *n >= 0.)?;
                let minutes = w["window_minutes"].as_i64().filter(|m| *m > 0)?;
                let reset = w["resets_at"].as_i64().filter(|r| *r > 0);
                Some(json!({"minutes":minutes,"remaining":(100.-used).max(0.),"reset":reset}))
            })
            .collect();
        if !windows.is_empty() {
            self.latest = Some((at, json!({"observed":at.to_rfc3339(),"windows":windows})));
        }
    }
    pub fn snapshot(self) -> Option<Value> {
        self.latest.map(|(_, v)| v)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Percent,
    Tokens,
    Monthly,
    Usd,
    Cny,
}

#[derive(Deserialize, Serialize)]
pub struct Quota {
    unit: Unit,
    amount: f64,
}

pub fn save(conn: &Connection, plan: &str, quota: Option<Quota>) -> Result<(), String> {
    let known: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM plans WHERE enabled=1 AND id=?1)",
            [plan],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !known {
        return Err("未知套餐".into());
    }
    let key = format!("quota:{plan}");
    if let Some(q) = quota {
        let n = q.amount;
        if !n.is_finite()
            || !(0.0..=9_007_199_254_740_991.0).contains(&n)
            || matches!(q.unit, Unit::Percent) && n > 100.
            || matches!(q.unit, Unit::Tokens | Unit::Monthly) && n.fract() != 0.
            || matches!(q.unit, Unit::Monthly) && n == 0.
        {
            return Err("请输入有效的额度，百分比为 0 到 100，Token 数量为整数".into());
        }
        conn.execute(
            "INSERT INTO snapshots(key,value,updated_at) VALUES(?1,?2,?3)
           ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
            params![key, json!(q).to_string(), now_hk().to_rfc3339()],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute("DELETE FROM snapshots WHERE key=?1", [key])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newest_codex_snapshot_is_independent_of_file_order_and_token_events() {
        let mut limits = CodexLimits::default();
        for (id, stamp, used) in [("codex", 12, 25), ("codex", 10, 27), ("other", 15, 80)] {
            limits.observe(&json!({"timestamp":format!("2026-01-01T{stamp}:01:00Z"),"payload":{"rate_limits":{
                "limit_id":id,"primary":{"used_percent":used,"window_minutes":10080,"resets_at":1767830400_i64},
                "secondary":{"used_percent":104,"window_minutes":300}}}}));
        }
        let q = limits.snapshot().unwrap();
        assert_eq!(q["windows"][0]["remaining"], 75.);
        assert_eq!(q["windows"][0]["reset"], 1767830400_i64);
        assert_eq!(q["windows"][1]["remaining"], 0.);
        assert_eq!(q["observed"], "2026-01-01T20:01:00+08:00");
    }
    #[test]
    fn manual_settings_allow_zero_and_do_not_replace_provider_data() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(crate::db::SCHEMA).unwrap();
        conn.execute_batch(
            "INSERT INTO plans(id,name,vendor,kind) VALUES('chatgpt','ChatGPT','','');
          INSERT INTO snapshots VALUES('codex','{}','now')",
        )
        .unwrap();
        for (amount, valid) in [(0., true), (101., false), (-1., false), (99., true)] {
            assert_eq!(
                save(
                    &conn,
                    "chatgpt",
                    Some(Quota {
                        amount,
                        unit: Unit::Percent
                    })
                )
                .is_ok(),
                valid
            );
        }
        assert_eq!(
            conn.query_row("SELECT count(*) FROM snapshots", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        save(&conn, "chatgpt", None).unwrap();
        assert_eq!(
            conn.query_row("SELECT key FROM snapshots", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "codex"
        );
    }
}
