#![cfg_attr(windows, windows_subsystem = "windows")]

mod actions;
mod collectors;
mod db;
mod desktop;
mod http;
mod vault;
mod model;
mod notion;
mod paths;
mod queries;
mod quota;
mod sync;
mod timeutil;

fn main() {
    desktop::run();
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use crate::collectors::claude::{parse_claude_file, scan_claude};
    use crate::collectors::codex::{parse_codex_file, scan_codex};
    use crate::model::plan_for_model;

    fn temp_file(name: &str, contents: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aipm-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn codex_uses_last_usage_and_skips_repeated_cumulative() {
        let body = concat!(
            "\u{feff}",
            r#"{"timestamp":"2026-12-26T02:00:00Z","type":"session_meta","payload":{"id":"sess-1","model":"gpt-5.4"}}"#,
            "\n",
            r#"{"timestamp":"2026-12-26T02:01:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":120},"last_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":20,"total_tokens":120}}}}"#,
            "\n",
            r#"{"timestamp":"2026-12-26T02:01:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":120},"last_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":20,"total_tokens":120}}}}"#,
            "\n",
            r#"{"timestamp":"2026-12-26T02:02:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":230},"last_token_usage":{"input_tokens":80,"cached_input_tokens":10,"output_tokens":30,"reasoning_output_tokens":5,"total_tokens":110}}}}"#,
            "\n",
        );
        let path = temp_file("rollout-demo.jsonl", body);
        let events = parse_codex_file(&path);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].input_tokens, 60);
        assert_eq!(events[0].cache_read_tokens, 40);
        assert_eq!(events[0].model, "gpt-5.4");
        assert_eq!(events[1].output_tokens, 30);
        assert_eq!(events[1].reasoning_tokens, 5);
    }

    #[test]
    fn claude_counts_each_message_once() {
        let body = concat!(
            r#"{"type":"assistant","timestamp":"2026-12-26T03:00:00Z","message":{"id":"msg_1","model":"claude-sonnet","usage":{"input_tokens":12,"output_tokens":30,"cache_read_input_tokens":8,"cache_creation_input_tokens":2}}}"#,
            "\n",
            r#"{"type":"assistant","timestamp":"2026-12-26T03:00:01Z","message":{"id":"msg_1","model":"claude-sonnet","usage":{"input_tokens":12,"output_tokens":30,"cache_read_input_tokens":8,"cache_creation_input_tokens":2}}}"#,
            "\n",
            r#"{"type":"assistant","timestamp":"2026-12-26T03:01:00Z","message":{"id":"msg_2","model":"claude-sonnet","usage":{"input_tokens":4,"output_tokens":6}}}"#,
            "\n",
        );
        let path = temp_file("session.jsonl", body);
        let events = parse_claude_file(&path);
        assert_eq!(events.len(), 2);
        let first = events.iter().find(|event| event.external_id == "claude:msg_1").unwrap();
        assert_eq!(first.input_tokens, 12);
        assert_eq!(first.cache_write_tokens, 2);
    }

    #[test]
    fn deepseek_models_leave_the_host_plan() {
        assert_eq!(plan_for_model("deepseek-v4-pro", "chatgpt"), "deepseek");
        assert_eq!(plan_for_model("gpt-5.4", "chatgpt"), "chatgpt");
    }

    #[test]
    fn scan_reads_windows_style_homes() {
        let root = std::env::temp_dir().join(format!("aipm-scan-{}", std::process::id()));
        let codex = root.join("codex").join("sessions").join("2026").join("12").join("26");
        let claude = root.join("claude").join("projects").join("demo");
        fs::create_dir_all(&codex).unwrap();
        fs::create_dir_all(&claude).unwrap();
        fs::write(
            codex.join("rollout-a.jsonl"),
            r#"{"timestamp":"2026-12-26T04:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":9,"output_tokens":3,"total_tokens":12}}}}"#,
        )
        .unwrap();
        fs::write(
            claude.join("s.jsonl"),
            r#"{"type":"assistant","timestamp":"2026-12-26T04:00:00Z","message":{"id":"msg_x","model":"claude","usage":{"input_tokens":5,"output_tokens":7}}}"#,
        )
        .unwrap();
        std::env::set_var("CODEX_HOME", root.join("codex"));
        std::env::set_var("CLAUDE_CONFIG_DIR", root.join("claude"));
        let codex_events = scan_codex().events;
        let claude_events = scan_claude().events;
        assert_eq!(codex_events.len(), 1);
        assert_eq!(codex_events[0].input_tokens, 9);
        assert_eq!(claude_events.len(), 1);
        assert_eq!(claude_events[0].output_tokens, 7);
    }
}
