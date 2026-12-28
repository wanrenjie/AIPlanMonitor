use crate::collectors::jsonl::{as_f64, as_i64};
use crate::model::SyncOutcome;
use crate::paths::home;
use serde_json::{json, Value};

const URL: &str = "https://open.bigmodel.cn/api/monitor/usage/quota/limit";

fn opencode_key() -> Option<String> {
    let file = home().join(".local/share/opencode/auth.json");
    let auth: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let entry = &auth["zhipuai-coding-plan"];
    if entry["type"] != "api" {
        return None;
    }
    let key = entry["key"].as_str()?.trim();
    (!key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic())).then(|| key.to_owned())
}

// https://github.com/zai-org/ZCode/blob/main/docs/coding-plan-quota-remaining-api.md
fn parse(payload: &Value) -> Option<Value> {
    if payload["success"] == false {
        return None;
    }
    let data = &payload["data"];
    let mut windows:Vec<_>=data["limits"].as_array()?.iter().filter_map(|row|{
        let kind=match(row["type"].as_str()?,as_i64(row.get("unit")),as_i64(row.get("number"))){
            ("TOKENS_LIMIT",3,5)=>"5 小时",
            ("TOKENS_LIMIT",6,_)=>"每周",
            ("TIME_LIMIT",5,1)=>"MCP 月度",
            _=>return None,
        };
        let used=as_f64(row.get("percentage")).filter(|v|v.is_finite()&&*v>=0.)?;
        let reset=as_i64(row.get("nextResetTime"));
        let mut w=json!({"label":kind,"remaining":(100.-used).max(0.),"reset":(reset>0).then_some(reset)});
        if kind=="MCP 月度"{
            if let (Some(left),Some(cap))=(row["remaining"].as_i64(),row["usage"].as_i64()){
                if cap>0&&left>=0{w["calls"]=json!(left);w["cap"]=json!(cap);}
            }
        }
        Some(w)
    }).collect();
    if windows.is_empty() {
        return None;
    }
    windows.sort_by_key(|w| match w["label"].as_str() {
        Some("5 小时") => 0,
        Some("每周") => 1,
        _ => 2,
    });
    let level = data["level"]
        .as_str()
        .filter(|s| s.len() < 32 && s.chars().all(|c| c.is_ascii_alphanumeric()));
    Some(json!({"windows":windows,"level":level}))
}

pub fn sync_glm() -> SyncOutcome {
    let empty = |message: String| SyncOutcome {
        events: vec![],
        message,
        snapshot: None,
    };
    let Some(key) = opencode_key() else {
        return empty("未找到 OpenCode 中的智谱 Coding Plan 配置".into());
    };
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(15))
        .build();
    let response = match agent
        .get(URL)
        .set("Authorization", &key)
        .set("Accept", "application/json")
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) => {
            return empty(format!("GLM 额度查询失败：HTTP {code}"))
        }
        Err(_) => return empty("GLM 额度查询失败，请检查网络".into()),
    };
    let Some(snapshot) = response.into_json::<Value>().ok().and_then(|v| parse(&v)) else {
        return empty("GLM 额度查询失败，请检查智谱套餐和 OpenCode 配置".into());
    };
    SyncOutcome {
        events: vec![],
        message: "已从智谱获取 Coding Plan 剩余额度".into(),
        snapshot: Some(snapshot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classify_and_sort_glm_limits_without_inventing_a_reset_time() {
        let q=parse(&json!({"data":{"level":"max","limits":[
            {"type":"TIME_LIMIT","unit":5,"number":1,"usage":2000,"remaining":1500,"percentage":25},
            {"type":"TOKENS_LIMIT","unit":6,"number":1,"percentage":40,"nextResetTime":1767830400000_i64},
            {"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":0}
        ]}})).unwrap();
        assert_eq!(q["windows"][0]["remaining"], 100.);
        assert!(q["windows"][0]["reset"].is_null());
        assert_eq!(q["windows"][1]["remaining"], 60.);
        assert_eq!(q["windows"][2]["calls"], 1500);
        assert!(parse(&json!({"data":{"limits":[]}})).is_none());
    }
}
