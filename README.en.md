# AI Plan Monitor

**[Download for Windows x64](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor.exe)** · [简体中文使用说明](README.md) · [Releases and checksums](https://github.com/wanrenjie/AIPlanMonitor/releases/latest) · [MITNC-1.0](LICENSE)

AI Plan Monitor is a Windows desktop app for checking AI subscription quotas, API balances and local token usage. It uses Rust, WebView2 and SQLite. The interface is in Simplified Chinese. Charts use UTC+8.

## Run the Windows app

1. Download [AIPlanMonitor.exe](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor.exe) to a folder on a Windows 10 or 11 x64 PC. The executable needs the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). No Rust, Visual Studio or Node.js installation is needed to run it.
2. Review the data sources below. Double-click the EXE and wait for **上次同步** (last sync) in the footer. Click **?** in the top bar and choose **English** for the offline guide. This switches the guide language only.
3. Click **同步** (Sync) to refresh. Select **全部历史** (All history) → **来源** (Sources) to see which clients have local records. No extra API keys are needed to view local usage.
4. To upgrade, exit the app and replace the EXE. Your records stay in the local data directory.

This release is unsigned. In PowerShell, run the following command in the download folder. Compare the result with `SHA256SUMS.txt` from the same release. Do not run the file if they differ.

```powershell
Get-FileHash .\AIPlanMonitor.exe -Algorithm SHA256
```

## Build from source (optional)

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

## Using the Chinese controls

| What you want to do | Where to click |
| --- | --- |
| Check plan limits | Click a card under 套餐剩余额度. 上次 indicates a saved reading. 待更新 means the reset time passed. Sync again for a new reading. |
| Connect Grok | Click 开启 X 自动刷新, choose Login with X in the separate window and wait for it to close. Use 重新连接 X if the session expires. |
| Check a DeepSeek balance | Select DeepSeek 密钥, paste your platform API key and click 保存并查询余额. Use the gear for other API credentials. |
| Filter usage | Choose 今天 (today), 近 7 天 (7 days), 近 30 天 (30 days) or 全部历史 (all history). These filters leave the provider quota periods unchanged. |
| Inspect calls | Click a chart bar or a row under 模型 (Models) or 来源 (Sources). 明细 (Details) shows up to 40 records per page. Click a record for cache and reasoning counts. |
| Set a personal budget | Click 全部套餐 (All plans), select the quota on the right and choose 每月 Token 预算上限. This estimate uses local records. |
| Add missing usage | Click 记一笔 for a manual entry or 导入 CSV for a batch. 查看套餐 ID lists valid plan IDs. |

Paste CSV with a header. This example uses fictional data. Reimporting a row with the same date, plan, model and row position updates the previous record. An invalid row cancels the batch.

```csv
date,plan,model,input_tokens,output_tokens,requests
2026-01-15,manual,example-model,1200,350,1
```

## Troubleshooting

- **No window** — check WebView2 and look for `startup-error.txt` in the data directory.
- **已跳过 (Skipped)** — check the relevant client installation, account sign-in or configured key. Click the footer for details.
- **暂无记录 (No records)** — expand the date range. A web subscription can have remaining quota without any local token history. Compressed Codex `.jsonl.zst` sessions are skipped.
- **Unexpected totals** — review the client and time window. Cursor reports a billing-period total. Local histories from different devices do not merge automatically.

## Privacy

The default data directory is `%LOCALAPPDATA%\AIPlanMonitor`. The `AIPM_DATA_DIR` environment variable changes this location without disabling client discovery. New keys saved in Settings use Windows DPAPI for the current user. Re-enter legacy plaintext keys to encrypt them. Keep the database, session logs, WebView profiles, credentials and unredacted account screenshots out of issues and commits.

## License

This project is source-available under [MIT + NO CLAUDE License, MITNC-1.0](LICENSE). The license excludes Anthropic and related parties as defined in its terms. It is not an OSI open-source license. Third-party dependencies retain [their own licenses](THIRD-PARTY-NOTICES.txt). Open **?** → **许可 / Licenses** to read the notices offline. This is an independent project.
