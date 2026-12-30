<img src="assets/monitor.svg" alt="" width="64" />

# AI Plan Monitor

一款适用于 macOS 和 Windows 的桌面应用，把 AI 套餐剩余额度、API 余额和本机 Token 用量放在同一个窗口。点击额度卡片查看来源和重置时间，点击图表、模型或客户端查看对应的用量明细。

**[下载 Windows x64 单文件版](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor.exe)** · **[下载 macOS 通用版](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor-macOS-universal.dmg)** · [English user guide](README.md) · [版本与校验值](https://github.com/wanrenjie/AIPlanMonitor/releases/latest) · [MITNC-1.0](LICENSE)

| 想查看什么 | 在哪里看 |
| --- | --- |
| 这个星期还有多少额度 | 首页的 Codex、GLM、Gemini 和 Grok 卡片，按各平台自己的周期显示 |
| 哪个客户端用量最大 | 在「用量概览」选择时间范围，点击「来源」 |
| 某个模型何时消耗了 Token | 在「模型」里点击模型名，或点击图表中的柱子 |
| 数据是否刚刚更新 | 点击底部的同步状态，逐个查看成功、跳过或失败的原因 |

**首次启动前**请了解程序会自动读取受支持客户端的本地用量记录，并使用本机已有的登录状态或配置向对应平台查询额度。详情见下方的数据来源表。界面使用简体中文，统计日期按 UTC+8 计算。

## 安装 macOS 版

通用版支持 macOS 13 及以上的 Apple Silicon 和 Intel Mac。应用使用临时签名，未经 Apple 公证。**如果单位要求应用经过公证，请勿安装。**

### 1. 下载并校验

从[同一版本的发布页](https://github.com/wanrenjie/AIPlanMonitor/releases/latest)下载 [AIPlanMonitor-macOS-universal.dmg](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor-macOS-universal.dmg) 和 [SHA256SUMS.txt](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/SHA256SUMS.txt)。把两个文件放在「下载」文件夹中，保留原文件名。

打开「终端」，将下面三行一起复制进去并按回车。这条命令只校验 Mac 安装包。

```sh
cd ~/Downloads && tr -d '\r' < SHA256SUMS.txt |
  awk '$2 == "AIPlanMonitor-macOS-universal.dmg" {print $1 " *" $2}' |
  shasum -a 256 -c -
```

![从发布页下载 DMG 和校验文件，终端应显示 AIPlanMonitor-macOS-universal.dmg: OK](assets/macos-check.svg)

只有看到 **`AIPlanMonitor-macOS-universal.dmg: OK`** 才继续。校验通过说明文件与发布页提供的校验值一致，无法证明应用安全。如果显示 `FAILED` 或其他结果，请检查文件名并重新下载两个文件。

### 2. 安装并首次打开

双击 DMG，将 **AI Plan Monitor** 拖入「应用程序」，然后推出磁盘映像。从「应用程序」打开 **AI Plan Monitor**。如果能正常启动，跳过第 3 步即可。

![安装示意图。左侧将应用拖入「应用程序」，右侧在「隐私与安全性」中找到 AI Plan Monitor 对应的「仍要打开」按钮](assets/macos-install.zh-CN.svg)

### 3. 仅当 Apple 提示无法验证应用时

**如果系统提示检测到恶意软件、应用已损坏或被篡改，请停止操作。** 只有在校验通过、信任下载来源，且提示仅涉及 Apple 无法验证应用时，才考虑以下步骤。

1. 关闭提示，打开「系统设置」→「隐私与安全性」，向下滚动到「安全性」。
2. 找到 **AI Plan Monitor**，点「仍要打开」（Open Anyway）。如果再次提示，确认后点「打开」。
3. 按钮通常在尝试打开后约一小时内可见。若已经消失，可从「应用程序」再打开一次。如果是单位管理的 Mac 且没有此选项，请联系管理员。

参阅 Apple 的[安全打开应用说明](https://support.apple.com/zh-cn/102445)和[「仍要打开」按钮的显示条件](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac)。

## 直接运行 Windows EXE

1. 在 Windows 10 或 11 的 x64 电脑上下载 [AIPlanMonitor.exe](https://github.com/wanrenjie/AIPlanMonitor/releases/latest/download/AIPlanMonitor.exe)，放到日常使用的文件夹。无需安装 Rust、Visual Studio 或 Node.js。
2. 双击程序，等待底部出现「上次同步」。点右上角 **?** 打开离线使用说明，可切换中文与 English。主界面使用简体中文。
3. 点击「同步」刷新数据。第一次使用可以先看「全部历史」→「来源」，了解这台电脑上有哪些本地记录。只查看本地用量无需额外配置 API 密钥。
4. 更新时先退出正在运行的程序，再用新版替换原 EXE。本地数据默认保存在 `%LOCALAPPDATA%\AIPlanMonitor`，换电脑时不会自动同步。

程序需要 [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)。如果窗口无法打开，请检查运行库和数据目录中的 `startup-error.txt`。本版未做代码签名。可在下载文件夹中打开 PowerShell，运行以下命令，将结果与同一版本的 `SHA256SUMS.txt` 对照。若不一致，请勿运行。

```powershell
Get-FileHash .\AIPlanMonitor.exe -Algorithm SHA256
```

## 从源码编译（可选）

1. 安装 [Rust](https://rustup.rs/)。安装时选择默认的 `stable-x86_64-pc-windows-msvc`。
2. 安装 [Visual Studio C++ 生成工具](https://visualstudio.microsoft.com/visual-cpp-build-tools/)，勾选 **使用 C++ 的桌面开发**。
3. 确保 Windows 已安装 [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)。下载本仓库的 ZIP 并解压，双击 `Setup.cmd` 编译。界面打包在可执行文件内，无需安装 Node.js。
4. 双击 `Start.cmd` 打开桌面窗口。窗口默认置顶，可取消「置顶」。
5. 如需桌面快捷方式，请右键单击 `target\release\ai-plan-monitor.exe`，选择「发送到 → 桌面快捷方式」。应用图标已嵌入程序。

在 macOS 上从源码编译时，先安装 Rust 和 Xcode Command Line Tools，然后运行 `./Setup.command` 和 `./Start.command`。窗口使用系统自带的 WebKit。读取已经打开的 Chrome 或 Edge 里的 Grok 页面目前只在 Windows 上可用；macOS 请用应用内的 Grok 登录窗口。

也可以在 PowerShell 中运行以下命令。

```powershell
git clone https://github.com/wanrenjie/AIPlanMonitor.git
Set-Location AIPlanMonitor
cargo build --release --locked
.\Start.cmd
```

## 使用方法

- 顶栏可切换置顶和深浅主题。时间范围、主题和置顶偏好在下次打开时恢复。
- 「今天」按小时显示，近 7 天和近 30 天按香港日期显示。「全部历史」按有记录的月份显示。点击柱形、模型、来源或套餐可筛选对应明细。明细每页 40 条，可按模型或套餐搜索。
- 总量等于输入加输出。点击总用量查看缓存与推理统计。Cursor 提供当前账期的累计量，无法还原为每天的真实消耗。
- 点击窗口底部查看各来源同步结果。未配置的来源会跳过，接口失败时仍可查看历史记录。
- 从「记一笔」手动录入，或选择「导入 CSV」粘贴含表头的数据。格式错误会整批退回。日期、套餐、模型和数据行序号相同会更新之前导入的记录。示例为 `date,plan,model,input_tokens,output_tokens`，套餐 ID 可在导入页查看。
- 可选：打开齿轮设置，勾选「启用 Notion 用量记录」，粘贴你自己的 Notion Integration Token，并填写目标页面或数据库 ID。每次用量同步完成后，程序会把平台、时间、来源、模型、Token 合计和已有额度写入该目标。Token 与其他密钥一样保存在本机。请先把目标分享给你的 Integration。未配置时，同步行为与现在相同。

以下 CSV 为虚构示例。使用「查看套餐 ID」选择对应的套餐，避免重复导入客户端已记录的调用。

```csv
date,plan,model,input_tokens,output_tokens,requests
2026-01-15,manual,example-model,1200,350,1
```

「已跳过」通常表示客户端未安装、未登录或未配置密钥。「暂无记录」表示所选时段没有可读的 Token 明细。网页订阅仍可能显示有效额度。

## 套餐剩余额度

启动或点击「同步」时更新。点击卡片查看来源、观测时间和已知的重置时间。除标注 UTC 的日期外，时间按香港时间显示。切换用量日期不影响平台的限额窗口。已过重置时间的记录显示「待更新」，同步失败时会标记之前的记录。

- Codex 在启动和点击「同步」时，通过本机已登录的 Codex CLI 查询账号额度（`app-server` 的 `account/rateLimits/read`）。卡片显示读数来源、时间和下次重置时间。查询不可用时，选取上次保存的额度和会话日志中时间较新的记录，标注「上次」。已过重置时间的值显示「待更新」。Token 明细仍按本机日志统计。
- 智谱国内站 GLM Coding Plan 使用 OpenCode 已配置的 zhipuai-coding-plan 查询[官方额度接口](https://github.com/zai-org/ZCode/blob/main/docs/coding-plan-quota-remaining-api.md)。只向 open.bigmodel.cn 查询，不复制保存密钥。
- Gemini 额度调用本机 Antigravity CLI 的 agy usage --json，只取 Gemini 模型组。GLM 和 Gemini 的 Token 明细来自本地客户端的记录。
- X Super 在首页点「开启 X 自动刷新」，在独立的 Grok 窗口选择 Login with X，完成验证并等待 [Grok 控制台](https://grok.com/dashboard) 加载。首次读取成功后窗口自动关闭。Monitor 运行时每 15 分钟在后台加载一次概览，启动和点击「同步」也会刷新。无需在 Chrome 中保持页面打开。
- Windows 使用 WebView2，macOS 使用系统 WebKit 保存登录状态。Monitor 不复制浏览器 Cookie。点击 X Super 卡片可查看 Grok 页面或关闭自动刷新。关闭后保留登录状态，Windows 上仍可选择「浏览器单次更新」从 Chrome 或 Edge 的当前标签页读取额度。
- Grok 英文概览只标明 UTC 重置日期。进入重置日后，应用会隐藏前一天的旧值，并显示当天重新读取的周额度。看到「检查 X 同步」时，自动刷新仍会继续。点击可查看 Grok 页面，只有页面要求验证时才需要重新登录。
- DeepSeek 在首页点「DeepSeek 密钥」，粘贴开放平台 API Key，点「保存并查询余额」。只查询 [API 余额](https://api-docs.deepseek.com/api/get-user-balance/)。同一窗口可选择手动登记。Cursor 按接口返回的已用百分比计算剩余，OpenRouter 显示接口余额。
- 「全部套餐」左侧查看用量，右侧可以登记剩余百分比、金额或 Tokens。手动值不自动扣减。月度预算从每月 1 日起按本机记录估算，仅用于个人预算。自定义值和自动额度分开保存。

## 本地 Token 用量

「来源」按客户端统计，「模型」按模型及所属分类统计。卡片底部的 Tokens 随所选日期变化。分类依据本地记录的模型名称，无法确认具体由哪个付费账户结算。没有记录的时段标注「暂无记录」。网页订阅百分比和 API 余额不会换算成 Token。

| 客户端 | 本地记录 |
| --- | --- |
| ZCode | `~/.zcode/cli/db/db.sqlite`。优先统计 model_usage 请求，补入旧版 message 中的助手用量，按时间、模型、用量去掉分支副本。 |
| OpenCode | `~/.local/share/opencode/opencode.db` 中的助手用量。支持 XDG_DATA_HOME。 |
| Antigravity | `~/.gemini/antigravity*/conversations/*.db` 的 steps 使用量及 gen_metadata 模型名。桌面端与 CLI 按请求标识去重。字段参考 [TAP Runtime 的 AntigravityUsage](https://pkg.go.dev/github.com/Telara-Labs/TAP-Runtime/discover/history#AntigravityUsage)。 |
| DeepSeek 桌面端 | `~/.dsh/sessions` 下的 session.v4.jsonl.zstd，只取助手消息中的 usage。 |
| Grok Build | `~/.grok/sessions` 的 usage.json 按轮次和模型统计。没有该文件时使用 updates.jsonl 中的 turn_completed。每轮可能包含多次请求。 |

上述目录以当前用户主目录为起点。只读本地数据源，不在 Monitor 中保存对话正文。不同客户端的缓存口径不同，输入剔除已单列的缓存，推理仅在客户端记录的总量表明确实未包含时并入输出。已开启远程使用量接口或手动导入时，应避免从其他渠道重复登记相同调用。

## 会统计哪些来源

| 来源 | 怎么拿到数据 |
| --- | --- |
| X Super · Grok | 周额度来自 Grok 概览。Cursor 客户端提供独立的账期额度和 Token 明细，未登录 Cursor 不影响 Grok 周额度 |
| ChatGPT / Codex | 读取 `%USERPROFILE%\.codex` 下的 sessions 和 archived_sessions。只统计未压缩的 rollout JSONL，跳过 .jsonl.zst |
| Claude Code | 读取 `%USERPROFILE%\.claude\projects` |
| DeepSeek | API Key 可同步余额。网页、App 或订阅用量可手工登记。本地 Codex / Claude Code 记录里的 DeepSeek 模型会归到这个套餐 |
| OpenRouter | 保存 Management Key 后同步余额和近 30 天用量 |
| OpenAI API | 保存 Admin Key 后同步组织用量 |
| Claude API | 保存 Admin Key 后同步组织用量 |
| GLM Coding Plan、Gemini · Antigravity | 自动查询套餐额度，读取对应本地记录，也可手动登记 |
| ChatGPT 网页、Claude 网页等 | 在「记一笔」里手工登记 |

打开窗口后会自动同步一次。之后可再点「同步」。本地用量统计使用请求标识、Token、模型和时间等字段，不会上传对话内容。

## 数据位置

macOS 默认使用 `~/Library/Application Support/AIPlanMonitor`。Windows 默认使用 `%LOCALAPPDATA%\AIPlanMonitor`

- `monitor.db`：用量记录
- `view.json`：界面偏好
- `WebView`：Windows 上的 WebView2 本地运行数据
- `GrokWebView` 和 `grok-auto`：独立的 Grok 登录环境和自动刷新开关
- `secrets.json`：在设置中输入的密钥。Windows 使用用户级 DPAPI 加密。macOS 将新密钥保存在系统钥匙串，此文件只记录相应的引用。旧版明文密钥需重新输入并保存才会加密。
- `notion.json`：可选的 Notion 记录开关和目标 ID。Token 不写在这个文件里。

本地用量数据库可能包含请求标识、会话文件名、时间、金额和手工备注。请勿在 Issue 或提交中附上数据库、原始会话、密钥文件、登录环境或未经遮盖的账号截图。不同设备的本地记录不会自动合并。

需要独立的数据目录时，可在启动前设置 `AIPM_DATA_DIR`。这只改变 Monitor 自身的保存位置，仍会读取本机客户端数据。

## 测试

```bat
cargo test --locked
cargo test --release --locked hidden_dashboard_fixture -- --ignored
```

第二条命令需要 Windows 桌面和 WebView2，使用模拟页面。其他标记为忽略的测试可能访问本机客户端数据或已登录的页面，请按需单独运行。

## 许可证

本项目按 [MIT + NO CLAUDE License（MITNC-1.0）](LICENSE) 公开源码。该许可对 Anthropic 及条款中定义的相关方设有限制，不符合 OSI 的开源定义。具体范围以本仓库的许可全文为准。[上游版本](https://github.com/the-shop/mitnc/blob/v1.0/LICENSE)。

第三方依赖保留[各自的许可证](THIRD-PARTY-NOTICES.txt)。在程序中点击 **?** →「许可 / Licenses」也能离线查看。本项目独立开发，与所列平台无隶属关系。
