//! Ask the installed Codex CLI for its current account limits over stdio.
//! No chat thread, model request, token export or listening network port.
use crate::model::SyncOutcome;
use crate::timeutil::now_hk;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn executable() -> Option<PathBuf> {
    // Only launch the native binary in known installation directories, never a
    // shell wrapper or a binary found in the working directory.
    candidates()
        .into_iter()
        .find(|path| path.is_absolute() && path.is_file() && native_binary(path))
}

#[cfg(windows)]
fn candidates() -> Vec<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let npm = std::env::var_os("APPDATA").map(|p| {
        let (pkg, arch) = if cfg!(target_arch = "aarch64") {
            ("codex-win32-arm64", "aarch64")
        } else {
            ("codex-win32-x64", "x86_64")
        };
        PathBuf::from(p)
            .join("npm/node_modules/@openai/codex/node_modules/@openai")
            .join(pkg)
            .join(format!("vendor/{arch}-pc-windows-msvc/bin/codex.exe"))
    });
    [local.map(|p| p.join("OpenAI/Codex/bin/codex.exe")), npm]
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<PathBuf> {
    let home = crate::paths::home();
    let (pkg, triple) = if cfg!(target_arch = "aarch64") {
        ("codex-darwin-arm64", "aarch64-apple-darwin")
    } else {
        ("codex-darwin-x64", "x86_64-apple-darwin")
    };
    let npm_tail = format!(
        "lib/node_modules/@openai/codex/node_modules/@openai/{pkg}/vendor/{triple}/bin/codex"
    );
    [
        home.join(".local/bin/codex"),
        home.join(".codex/bin/codex"),
        PathBuf::from("/opt/homebrew").join(&npm_tail),
        PathBuf::from("/usr/local").join(&npm_tail),
        home.join(".npm-global").join(&npm_tail),
    ]
    .into_iter()
    .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn candidates() -> Vec<PathBuf> {
    Vec::new()
}

fn native_binary(path: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        path.extension().and_then(|ext| ext.to_str()) == Some("exe")
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        let Ok(mut file) = std::fs::File::open(path) else {
            return false;
        };
        let mut magic = [0u8; 4];
        file.read_exact(&mut magic).is_ok()
            && matches!(
                magic,
                [0xcf, 0xfa, 0xed, 0xfe]
                    | [0xfe, 0xed, 0xfa, 0xcf]
                    | [0xca, 0xfe, 0xba, 0xbe]
                    | [0xbe, 0xba, 0xfe, 0xca]
            )
    }
}

fn snapshot(result: &Value) -> Option<Value> {
    let bucket = result
        .pointer("/rateLimitsByLimitId/codex")
        .filter(|v| v.is_object())
        .or_else(|| result.get("rateLimits"))?;
    if !matches!(bucket["limitId"].as_str(), None | Some("codex")) {
        return None;
    }
    let now = now_hk();
    let windows: Vec<_> = ["primary", "secondary"]
        .into_iter()
        .filter_map(|name| {
            let w = &bucket[name];
            let used = w["usedPercent"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.)?;
            let minutes = w["windowDurationMins"].as_i64().filter(|m| *m > 0)?;
            let reset = w["resetsAt"].as_i64();
            if reset.is_some_and(|r| r <= now.timestamp()) {
                return None;
            }
            Some(json!({"minutes":minutes,"remaining":(100.-used).max(0.),"reset":reset}))
        })
        .collect();
    (!windows.is_empty()).then(|| {
        json!({
            "source":"account", "observed":now.to_rfc3339(), "windows":windows
        })
    })
}

fn exchange(mut input: impl Write, output: impl Read) -> Option<Value> {
    let init = json!({"id":1,"method":"initialize","params":{"clientInfo":{
        "name":"ai_plan_monitor","title":"AI Plan Monitor","version":env!("CARGO_PKG_VERSION")
    }}});
    writeln!(input, "{init}").ok()?;
    input.flush().ok()?;
    let mut initialized = false;
    for line in BufReader::new(output.take(2 * 1024 * 1024)).lines() {
        let reply: Value = serde_json::from_str(&line.ok()?).ok()?;
        if reply.get("method").is_some() {
            continue;
        }
        match reply["id"].as_i64() {
            Some(1) if !initialized => {
                reply.get("result")?.as_object()?;
                writeln!(input, r#"{{"method":"initialized"}}"#).ok()?;
                writeln!(
                    input,
                    r#"{{"id":2,"method":"account/rateLimits/read","params":null}}"#
                )
                .ok()?;
                input.flush().ok()?;
                initialized = true;
            }
            Some(2) if initialized => return snapshot(reply.get("result")?),
            _ => {}
        }
    }
    None
}

fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn query() -> Option<Value> {
    let mut command = Command::new(executable()?);
    command
        .args(["app-server", "--listen", "stdio://"])
        .current_dir(crate::paths::data_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_console(&mut command);
    let mut child = command.spawn().ok()?;
    let input = child.stdin.take()?;
    let output = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(exchange(input, output));
    });
    let result = receiver
        .recv_timeout(Duration::from_secs(12))
        .ok()
        .flatten();
    // EOF normally closes app-server. Reap a hung process even if no reply arrived.
    for _ in 0..10 {
        if let Ok(Some(_)) = child.try_wait() {
            return result;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    result
}

pub fn sync() -> SyncOutcome {
    let account = std::thread::spawn(query);
    let mut local = super::codex::scan_codex();
    if let Ok(Some(limits)) = account.join() {
        local.snapshot = Some(limits);
        local.message = format!("已查询 Codex 账号额度。{}", local.message);
    } else {
        let previous = crate::db::connect().ok().and_then(|db| {
            let raw: String = db
                .query_row("SELECT value FROM snapshots WHERE key='codex'", [], |row| {
                    row.get(0)
                })
                .ok()?;
            serde_json::from_str(&raw).ok()
        });
        local.snapshot = fallback(previous, local.snapshot);
        local.message.push_str("。未能查询账号额度，仅显示上次记录");
    }
    local
}

fn fallback(previous: Option<Value>, log: Option<Value>) -> Option<Value> {
    let mut saved = [previous, log]
        .into_iter()
        .flatten()
        .filter_map(|v| Some((crate::timeutil::parse_time(v["observed"].as_str()?)?, v)))
        .max_by_key(|(at, _)| *at)?
        .1;
    saved["cached"] = json!(true);
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_sync_keeps_the_newest_observation_and_its_real_timestamp() {
        let account = json!({"source":"account","observed":"2026-01-02T01:00:00+08:00"});
        let old = json!({"observed":"2026-01-01T16:00:00Z"});
        let recent = json!({"observed":"2026-01-01T18:00:00Z"});
        let q = fallback(Some(account.clone()), Some(old)).unwrap();
        assert_eq!(q["source"], "account");
        assert_eq!(q["observed"], account["observed"]);
        assert_eq!(q["cached"], true);
        assert_eq!(
            fallback(Some(account), Some(recent.clone())).unwrap()["observed"],
            recent["observed"]
        );
        assert!(fallback(None, None).is_none());
    }

    #[test]
    fn reads_reset_weekly_quota_even_without_usage_and_ignores_other_pools() {
        let replies = concat!(
            "{\"id\":1,\"result\":{}}\n",
            "{\"method\":\"account/updated\"}\n",
            r#"{"id":2,"result":{"rateLimits":{"limitId":"other"},"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":0,"windowDurationMins":10080,"resetsAt":4102444800},"secondary":{"usedPercent":14,"windowDurationMins":300}}}}}"#
        );
        let mut sent = Vec::new();
        let q = exchange(&mut sent, replies.as_bytes()).unwrap();
        assert_eq!(q["source"], "account");
        assert_eq!(q["windows"][0]["remaining"], 100.);
        assert_eq!(q["windows"][1]["remaining"], 86.);
        assert_eq!(q["windows"][0]["reset"], 4102444800_i64);
        let methods: Vec<_> = String::from_utf8(sent)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap()["method"].clone())
            .collect();
        assert_eq!(
            methods,
            ["initialize", "initialized", "account/rateLimits/read"]
        );
    }

    #[test]
    fn errors_and_expired_windows_do_not_imply_full_quota() {
        for w in [
            json!({"usedPercent":0,"windowDurationMins":300,"resetsAt":123}),
            json!({"windowDurationMins":300}),
            json!({"usedPercent":-1,"windowDurationMins":300}),
        ] {
            assert!(snapshot(&json!({"rateLimits":{"primary":w}})).is_none());
        }
        assert!(exchange(Vec::new(), &b"{\"id\":1,\"error\":{}}\n"[..]).is_none());
        assert!(snapshot(&json!({"rateLimits":{"limitId":"other","primary":{"usedPercent":0,"windowDurationMins":300}}})).is_none());
    }
}
