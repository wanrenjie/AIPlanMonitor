<img src="assets/monitor.svg" alt="" width="64" />

# AI Plan Monitor

Check AI subscription quotas, API balances and token usage in one window on macOS or Windows. See when a limit resets, compare usage across clients and drill down to individual requests.

**[Download for Windows x64](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor.exe)** · **[Download for macOS](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor-macOS-universal.dmg)** · [简体中文](README.zh-CN.md) · [Releases and checksums](https://github.com/wanrenjie/AIPlanMonitor/releases/latest) · [MITNC-1.0](LICENSE)

## Quick start

### macOS 13 or later

The universal DMG runs on Apple Silicon and Intel Macs. It has an ad hoc signature and has not been notarized by Apple. **If your organization requires notarized apps, stop here.**

#### 1. Download and verify

Save both files from the [same GitHub release](https://github.com/wanrenjie/AIPlanMonitor/releases/latest) to **Downloads** with their original names. You only need [AIPlanMonitor-macOS-universal.dmg](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor-macOS-universal.dmg) and [SHA256SUMS.txt](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/SHA256SUMS.txt).

Open **Terminal** and paste all three lines together. The command checks only the Mac download.

```sh
cd ~/Downloads && tr -d '\r' < SHA256SUMS.txt |
  awk '$2 == "AIPlanMonitor-macOS-universal.dmg" {print $1 " *" $2}' |
  shasum -a 256 -c -
```

![The two highlighted release files and the expected Terminal result, AIPlanMonitor-macOS-universal.dmg: OK](assets/macos-check.svg)

Continue only if you see **`AIPlanMonitor-macOS-universal.dmg: OK`**. This confirms the file matches the published checksum. It does not establish that the app is safe. For any other result, check the filenames and download both files again.

#### 2. Install and launch

Open the DMG and drag **AI Plan Monitor** to **Applications**. Eject the disk image. Review the [data sources](#data-sources), then open the app from **Applications**. If it opens, skip to [First sync](#first-sync-on-either-platform).

![Illustration of dragging AI Plan Monitor into Applications and the app-specific Open Anyway button under Privacy and Security](assets/macos-install.svg)

#### 3. If Apple cannot verify the app

**Stop if macOS reports malware, damage or tampering.** The steps below apply only to the verification warning, and only if you have verified the file and trust the source.

1. Dismiss the alert and go to **System Settings → Privacy & Security → Security**.
2. Find **AI Plan Monitor** and select **Open Anyway**. Confirm **Open** if prompted.
3. The button is available for about an hour after the launch attempt. If it disappears, try opening the app from Applications once more. On a managed Mac, contact your administrator if the option is unavailable.

See [Apple’s guide to opening Mac apps](https://support.apple.com/en-us/102445) and [when Open Anyway is available](https://support.apple.com/guide/mac-help/mh40616/mac).

### Windows x64

Download [AIPlanMonitor.exe](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor.exe) to a folder on a Windows 10 or 11 x64 PC. The executable needs the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). No Rust, Visual Studio or Node.js installation is needed to run it.

The Windows EXE is unsigned. In PowerShell, run the following command in the download folder. Compare the result with `SHA256SUMS.txt` from the same release. Do not run the file if they differ.

```powershell
Get-FileHash .\AIPlanMonitor.exe -Algorithm SHA256
```

### First sync on either platform

1. Review the [data sources](#data-sources) below. Launch the app and wait for the first sync to finish.
2. Click **?** in the top bar and choose **English** for the offline guide. The main interface is in Simplified Chinese. See the [control labels](#control-labels) below.
3. Choose **All history** → **Sources** to see which clients have usage records on this computer. Local history requires no extra API keys.
4. Click **Sync** to refresh. The footer shows the latest result for each source.

To upgrade, quit the app and replace the macOS app or Windows EXE. Your records stay in the [local data directory](#privacy).

### Optional Notion logging

This is off by default. Open the gear icon, enable **Notion usage logging**, paste your own Notion integration token, and enter the destination page or database ID. After each usage sync, the app writes a record with the platform, time, sources, models, token totals and quota numbers it already has. The token is stored with the other keys (Windows DPAPI or the macOS Keychain). Share the destination with your integration first. If Notion is not configured, sync behaves as before.

## Data sources

On startup and manual sync, the app reads supported local histories and uses existing sign-ins or configured keys to query the corresponding providers. It stores usage metadata locally and does not upload chat transcripts.

| Source | What the app reads |
| --- | --- |
| Codex | Account limits through the installed Codex CLI, with a timestamped fallback. Token counts come from uncompressed session logs. |
| GLM Coding Plan | Quotas from the Chinese service using the existing OpenCode configuration. |
| Gemini | Gemini quota groups from the local Antigravity CLI. |
| Grok | Weekly usage from the English dashboard. Sign in within the app to refresh every 15 minutes while running. Windows also supports a one-time read from an active Chrome or Edge dashboard tab. |
| Cursor | Current billing period via the signed-in desktop client. |
| DeepSeek | API balance using an optional key. |
| OpenRouter, OpenAI API and Anthropic API | Provider usage with a configured management or admin key. |

For **Grok**, enable automatic refresh, select **Login with X** in the separate window and wait for it to close. On the UTC reset date, the app hides the previous day's reading until it can fetch a fresh one. If a refresh times out, the app keeps retrying. Select **检查 X 同步** (Check X sync) to view the dashboard. Sign in again only if Grok asks you to.

For **DeepSeek**, open the key dialog, paste your platform API key and select **Save and check balance**. The gear icon opens settings for other providers.

## Explore usage

- **Quotas** — Click a plan card to see the source, observation time and next reset. Changing the chart dates leaves the provider's quota period unchanged.
- **History** — Choose today, the last 7 days, the last 30 days or all history. Charts use UTC+8. All history groups records by month.
- **Clients** — Compare Codex, Claude Code, ZCode, OpenCode, Antigravity, DeepSeek desktop and Grok Build under **Sources**.
- **Requests** — Click a chart bar, model or source to open the matching records. Each page holds 40 entries. Click a record for cache and reasoning counts.
- **Budgets** — Open **All plans**, click the quota on the right and choose the monthly token budget. The estimate uses local records.

Token totals combine input and output. A model name alone cannot identify the billing account. Avoid importing calls already counted by another source.

## Control labels

<details>
<summary>Show the Chinese labels used in the app and their English meanings</summary>

| English | In the app |
| --- | --- |
| Sync / Last sync | 同步 / 上次同步 |
| Remaining quotas / All plans | 套餐剩余额度 / 全部套餐 |
| Previous reading / Awaiting refresh | 上次 / 待更新 |
| Enable X auto-refresh / Check X sync | 开启 X 自动刷新 / 检查 X 同步 |
| DeepSeek key / Save and check balance | DeepSeek 密钥 / 保存并查询余额 |
| Today / Last 7 days / Last 30 days / All history | 今天 / 近 7 天 / 近 30 天 / 全部历史 |
| Models / Sources / Details | 模型 / 来源 / 明细 |
| Monthly token budget | 每月 Token 预算上限 |
| Add record / Import CSV / View plan IDs | 记一笔 / 导入 CSV / 查看套餐 ID |
| Skipped / No records | 已跳过 / 暂无记录 |

</details>

## Manual entries and CSV import

Choose **Add record** to log usage manually. For a batch, select **Import CSV** and use **View plan IDs** to find valid plan identifiers.

Paste CSV with a header. This example uses fictional data. Reimporting a row with the same date, plan, model and row position updates the previous record. An invalid row cancels the batch.

```csv
date,plan,model,input_tokens,output_tokens,requests
2026-01-15,manual,example-model,1200,350,1
```

## Troubleshooting

- **No window** — On Windows, check WebView2. On either platform, look for `startup-error.txt` in the data directory.
- **Skipped** — Check the client installation, sign-in or configured key. Click the footer for details.
- **Previous reading or awaiting refresh** — Check the observation time on the plan card, then sync again.
- **No records** — Expand the date range. A web subscription can have remaining quota without any local token history. Compressed Codex `.jsonl.zst` sessions are skipped.
- **Unexpected totals** — Check the client and time window. Cursor reports a billing-period total. Local histories from different devices do not merge automatically.

## Privacy

On Windows the default data directory is `%LOCALAPPDATA%\AIPlanMonitor`. On macOS it is `~/Library/Application Support/AIPlanMonitor`. The `AIPM_DATA_DIR` environment variable changes this location without disabling client discovery. New keys saved in Settings use Windows DPAPI or the macOS Keychain for the current user. Re-enter legacy plaintext keys to protect them. Optional Notion logging sends only the usage summary to the destination you configure. Keep the database, session logs, WebView profiles, credentials and unredacted account screenshots out of issues and commits.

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

On macOS, install Rust and the Xcode Command Line Tools, then run `./Setup.command` and `./Start.command`. The window uses the system WebKit view. Reading an already open Chrome or Edge Grok tab is Windows-only; on macOS, use the in-app Grok sign-in window.

## License

This project is source-available under [MIT + NO CLAUDE License, MITNC-1.0](LICENSE). The license excludes Anthropic and related parties as defined in its terms. It is not an OSI open-source license. Third-party dependencies retain [their own licenses](THIRD-PARTY-NOTICES.txt). Open **?** → **Licenses** to read the notices offline. This is an independent project.
