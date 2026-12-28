# AI Plan Monitor

[简体中文](README.md) · [MITNC-1.0](LICENSE)

AI Plan Monitor is a Windows desktop app for checking AI subscription quotas, API balances and local token usage. It uses Rust, WebView2 and SQLite. The interface is in Simplified Chinese. Charts use UTC+8.

## Build and run

Install [Rust for Windows MSVC](https://rustup.rs/), [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with Desktop development with C++, and the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

```powershell
git clone https://github.com/wanrenjie/AIPlanMonitor.git
Set-Location AIPlanMonitor
cargo test --locked
cargo build --release --locked
.\Start.cmd
```

You can also extract the source ZIP, run `Setup.cmd` to build, then launch `Start.cmd`. No Node.js runtime is required.

## Before first launch

On startup and when you click **同步** (Sync), the app reads supported local client histories and uses existing sign-ins or configured keys to query the corresponding providers. It stores usage metadata locally. It does not upload chat transcripts.

| Source | What the app reads |
| --- | --- |
| Codex | Account limits through the installed Codex CLI, with a timestamped fallback. Token counts come from uncompressed session logs. |
| GLM Coding Plan | Quotas from the Chinese service using the existing OpenCode configuration. |
| Gemini | Gemini quota groups from the local Antigravity CLI. |
| Grok | Weekly usage from the English dashboard. An optional separate WebView2 sign-in enables background refresh every 15 minutes while running. With automatic refresh off, the app can read an active dashboard tab in Chrome or Edge. |
| Cursor | Current billing period via the signed-in desktop client. |
| DeepSeek | API balance using an optional key. |
| OpenRouter, OpenAI API and Anthropic API | Provider usage with a configured management or admin key. |

Local token sources include Codex, Claude Code, ZCode, OpenCode, Antigravity, DeepSeek desktop and Grok Build. Click **来源** (Sources) to compare clients, or **全部历史** (All history) to view monthly totals. Click a card to check the observation and reset times. The footer lists the last sync result for each source.

Token totals combine input and output. Local records can be incomplete, and model names alone cannot identify a billing account. Avoid importing calls already covered by another source. Quotas and balances keep their original units.

## Privacy

The default data directory is `%LOCALAPPDATA%\AIPlanMonitor`. The `AIPM_DATA_DIR` environment variable changes this location without disabling client discovery. New keys saved in Settings use Windows DPAPI for the current user. Re-enter legacy plaintext keys to encrypt them. Keep the database, session logs, WebView profiles, credentials and unredacted account screenshots out of issues and commits.

## License

This project is source-available under [MIT + NO CLAUDE License, MITNC-1.0](LICENSE). The license excludes Anthropic and related parties as defined in its terms. It is not an OSI open-source license. Third-party dependencies retain their own licenses. This is an independent project.
