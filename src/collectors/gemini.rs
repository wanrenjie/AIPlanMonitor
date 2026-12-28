use crate::model::SyncOutcome;
use crate::timeutil::parse_time;
use serde_json::{json, Value};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn parse(value: &Value) -> Option<Value> {
    let groups = value.pointer("/command/data/groups")?.as_array()?;
    let mut windows = Vec::new();
    for group in groups {
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            // Antigravity also reports a separate third-party model pool.
            let minutes = match bucket["id"].as_str() {
                Some("gemini-5h") => 300,
                Some("gemini-weekly") => 10080,
                _ => continue,
            };
            let Some(left) = bucket["remaining_fraction"]
                .as_f64()
                .filter(|n| (0.0..=1.0).contains(n))
            else {
                continue;
            };
            let reset = bucket["reset_time"]
                .as_str()
                .and_then(parse_time)
                .map(|d| d.timestamp())
                .filter(|v| *v > 0);
            windows.push(json!({"minutes":minutes,"remaining":left*100.,"reset":reset}));
        }
    }
    windows.sort_by_key(|v| v["minutes"].as_i64());
    (!windows.is_empty()).then(|| json!({"windows":windows}))
}

pub fn sync_gemini() -> SyncOutcome {
    let empty = |s: &str| SyncOutcome {
        events: vec![],
        message: s.into(),
        snapshot: None,
    };
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return empty("未找到本机应用目录");
    };
    let exe = std::path::PathBuf::from(base).join("agy/bin/agy.exe");
    if !exe.is_file() {
        return empty("未安装 Antigravity CLI");
    }
    let mut command = Command::new(&exe);
    command
        .args(["usage", "--json"])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return empty("Gemini 额度查询失败，无法运行 agy usage");
    };
    let mut stdout = child.stdout.take().unwrap();
    let output = std::thread::spawn(move || {
        use std::io::Read;
        let mut buffer = Vec::new();
        stdout.read_to_end(&mut buffer).ok()?;
        serde_json::from_slice::<Value>(&buffer).ok()
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return empty("Gemini 额度查询失败，请检查 Antigravity 登录状态"),
            Ok(None) if start.elapsed() < Duration::from_secs(20) => {
                std::thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return empty("Gemini 额度查询失败，请稍后重试");
            }
        }
    }
    let Some(snapshot) = output.join().ok().flatten().as_ref().and_then(parse) else {
        return empty("Gemini 额度查询失败，未获取到 Antigravity 模型额度");
    };
    SyncOutcome {
        events: vec![],
        message: "已读取 Antigravity 中 Gemini 模型的剩余额度".into(),
        snapshot: Some(snapshot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_non_gemini_buckets_and_epoch_reset() {
        let q=parse(&json!({"command":{"data":{"groups":[
            {"buckets":[{"id":"3p-weekly","remaining_fraction":0.1}]},
            {"buckets":[{"id":"gemini-weekly","remaining_fraction":0.75,"reset_time":"2026-01-08T00:00:00Z"},
            {"id":"gemini-5h","remaining_fraction":0.25,"reset_time":"1970-01-01T00:00:00Z"}]}
        ]}}})).unwrap();
        assert_eq!(q["windows"].as_array().unwrap().len(), 2);
        assert_eq!(q["windows"][0]["remaining"], 25.);
        assert!(q["windows"][0]["reset"].is_null());
        assert_eq!(q["windows"][1]["remaining"], 75.);
    }
}
