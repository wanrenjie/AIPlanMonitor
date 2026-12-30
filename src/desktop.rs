mod grok;
#[cfg(target_os = "macos")]
mod menubar;
use crate::{actions, db, paths::data_dir, queries, sync::run_sync};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::{fs, thread};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Theme, WindowBuilder},
};
#[cfg(windows)]
use tao::{
    dpi::PhysicalSize,
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::Icon,
};
use wry::{WebContext, WebViewBuilder};
#[cfg(windows)]
use wry::WebViewBuilderExtWindows;

fn default_show_overview() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Copy)]
struct Preferences {
    days: i64,
    dark: bool,
    pinned: bool,
    #[serde(default = "default_show_overview", rename = "showOverview")]
    show_overview: bool,
}

impl Preferences {
    fn load() -> Self {
        fs::read(data_dir().join("view.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|p| matches!(p.days, 0 | 1 | 7 | 30))
            .unwrap_or(Self {
                days: 7,
                dark: false,
                pinned: true,
                show_overview: true,
            })
    }
    fn theme(self) -> Theme {
        if self.dark {
            Theme::Dark
        } else {
            Theme::Light
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Request {
    Ready,
    Licenses,
    Sync,
    ConnectGrok,
    LinkGrok,
    DisableGrok,
    OpenFull,
    Preferences {
        prefs: Preferences,
    },
    Events {
        filter: queries::Filter,
        serial: u64,
    },
    Manual {
        plan: String,
        model: String,
        input: i64,
        output: i64,
        note: String,
    },
    Quota {
        plan: String,
        quota: Option<crate::quota::Quota>,
    },
    Import {
        csv: String,
    },
    Keys {
        keys: HashMap<String, String>,
    },
}

// The view cannot supply its own destination.
fn open_grok() -> bool {
    #[cfg(windows)]
    {
        use std::ptr::null;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let url: Vec<u16> = crate::collectors::grok::DASHBOARD
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: the URL is NUL-terminated and alive through the synchronous call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                windows_sys::w!("open"),
                url.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(crate::collectors::grok::DASHBOARD)
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

enum Message {
    Request(Request),
    Done(bool),
    GrokDone(String),
    Tick,
    CancelPortal,
    Meter(tao::window::WindowId, Value),
    DeepSeekDone(String),
    #[cfg(target_os = "macos")]
    Tray(tray_icon::TrayIconEvent),
    #[cfg(target_os = "macos")]
    Menu(tray_icon::menu::MenuEvent),
}

pub fn run() {
    if let Err(e) = start() {
        let _ = fs::write(data_dir().join("startup-error.txt"), e.to_string());
    }
}

fn start() -> Result<(), Box<dyn std::error::Error>> {
    let prefs = Preferences::load();
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let sender = proxy.clone();
    let window = WindowBuilder::new()
        .with_title("AI Plan Monitor")
        .with_inner_size(LogicalSize::new(696, 740))
        .with_min_inner_size(LogicalSize::new(380, 420));
    #[cfg(windows)]
    let window = window
        .with_window_icon(Some(Icon::from_resource(
            1,
            Some(PhysicalSize::new(32, 32)),
        )?))
        .with_taskbar_icon(Some(Icon::from_resource(
            1,
            Some(PhysicalSize::new(64, 64)),
        )?));
    let window = window
        .with_always_on_top(prefs.pinned)
        .with_theme(Some(prefs.theme()));
    #[cfg(target_os = "macos")]
    let window = window.with_visible(false);
    let window = window.build(&event_loop)?;
    let mut context = WebContext::new(Some(data_dir().join("WebView")));
    let html = include_str!("ui/index.html")
        .replace("<!--VERSION-->", env!("CARGO_PKG_VERSION"))
        .replace("<!--BRAND-->", include_str!("../assets/monitor.svg"))
        .replace("/*STYLE*/", include_str!("ui/style.css"))
        .replace(
            "/*SCRIPT*/",
            concat!(include_str!("ui/quota.js"), "\n", include_str!("ui/app.js")),
        );
    #[cfg(target_os = "macos")]
    let html = html
        .replace(
            "%LOCALAPPDATA%\\AIPlanMonitor",
            "~/Library/Application Support/AIPlanMonitor",
        )
        .replace("密钥由 Windows 加密保存在本机", "密钥由 macOS 钥匙串保存在本机")
        .replace(
            "新密钥由 Windows 加密保存在本机",
            "新密钥由 macOS 钥匙串保存在本机",
        )
        .replace(
            "<!--VERSION-->",
            "<script>window.AIPM_MACOS=true</script><!--VERSION-->",
        );
    let first_load = std::cell::Cell::new(true);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(html)
        .with_devtools(false);
    #[cfg(windows)]
    let view = view
        .with_general_autofill_enabled(false)
        .with_browser_accelerator_keys(false);
    // WebView2 can report NavigateToString as a data URI.
    let view = view
        .with_navigation_handler(move |url| {
            first_load.replace(false) && (url == "about:blank" || url.starts_with("data:text/html"))
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if let Ok(command) = serde_json::from_str(req.body()) {
                let _ = sender.send_event(Message::Request(command));
            }
        })
        .build(&window)?;

    #[cfg(target_os = "macos")]
    let popover_window = WindowBuilder::new()
        .with_title("AI Plan Monitor")
        .with_inner_size(LogicalSize::new(320, 500))
        .with_resizable(false)
        .with_decorations(false)
        .with_always_on_top(true)
        .with_visible(false)
        .with_theme(Some(prefs.theme()))
        .build(&event_loop)?;
    #[cfg(target_os = "macos")]
    let mut popover_context = WebContext::new(Some(data_dir().join("PopoverWebView")));
    #[cfg(target_os = "macos")]
    let popover_html = include_str!("ui/popover.html")
        .replace("/*STYLE*/", include_str!("ui/popover.css"))
        .replace("/*SCRIPT*/", include_str!("ui/popover.js"));
    #[cfg(target_os = "macos")]
    let popover_sender = proxy.clone();
    #[cfg(target_os = "macos")]
    let popover_view = WebViewBuilder::new_with_web_context(&mut popover_context)
        .with_html(popover_html)
        .with_devtools(false)
        .with_ipc_handler(move |req| {
            if let Ok(command) = serde_json::from_str(req.body()) {
                let _ = popover_sender.send_event(Message::Request(command));
            }
        })
        .build(&popover_window)?;

    let mut app = App {
        prefs,
        window,
        proxy,
        syncing: false,
        reading_grok: false,
        grok: grok::Background::new(),
    };
    #[cfg(target_os = "macos")]
    let mut menu_bar = None;
    #[cfg(target_os = "macos")]
    let mut popover_hidden_at = None::<std::time::Instant>;
    #[cfg(target_os = "macos")]
    let mut last_tray_rect = None;
    event_loop.run(move |event, target, flow| {
        *flow = app
            .grok
            .next
            .map(ControlFlow::WaitUntil)
            .unwrap_or(ControlFlow::Wait);
        match event {
            #[cfg(target_os = "macos")]
            Event::NewEvents(tao::event::StartCause::Init) => {
                match menubar::MenuBar::install(app.proxy.clone()) {
                    Ok(bar) => menu_bar = Some(bar),
                    Err(error) => {
                        let _ = fs::write(data_dir().join("startup-error.txt"), error);
                    }
                }
            }
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => {
                menubar::show_popover(&popover_window, last_tray_rect);
                let _ = app.proxy.send_event(Message::Request(Request::Ready));
            }
            #[cfg(target_os = "macos")]
            Event::WindowEvent {
                event: WindowEvent::Focused(false),
                window_id,
                ..
            } if window_id == popover_window.id() => {
                popover_window.set_visible(false);
                popover_hidden_at = Some(std::time::Instant::now());
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                window_id,
                ..
            } => {
                #[cfg(target_os = "macos")]
                if window_id == popover_window.id() {
                    popover_window.set_visible(false);
                    popover_hidden_at = Some(std::time::Instant::now());
                    return;
                }
                if window_id == app.window.id() {
                    #[cfg(target_os = "macos")]
                    {
                        app.window.set_visible(false);
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        *flow = ControlFlow::Exit;
                    }
                } else if app
                    .grok
                    .portal
                    .as_ref()
                    .is_some_and(|p| p.window.id() == window_id)
                {
                    let _ = app.proxy.send_event(Message::CancelPortal);
                }
            }
            Event::MainEventsCleared
                if app
                    .grok
                    .next
                    .is_some_and(|at| at <= std::time::Instant::now()) =>
            {
                app.grok.next = None;
                let _ = app.proxy.send_event(Message::Tick);
            }
            Event::UserEvent(msg) => {
                #[cfg(target_os = "macos")]
                match &msg {
                    Message::Tray(event) => {
                        if menubar::is_toggle_click(event) {
                            last_tray_rect = menubar::tray_rect(event);
                            let recently_hidden = popover_hidden_at.is_some_and(|at| {
                                at.elapsed() < std::time::Duration::from_millis(250)
                            });
                            if popover_window.is_visible() {
                                popover_window.set_visible(false);
                                popover_hidden_at = Some(std::time::Instant::now());
                            } else if !recently_hidden {
                                app.window.set_visible(false);
                                menubar::show_popover(&popover_window, last_tray_rect);
                                let _ = app.proxy.send_event(Message::Request(Request::Ready));
                            }
                        }
                        return;
                    }
                    Message::Menu(event) => {
                        match menubar::menu_action(event) {
                            Some(menubar::MenuAction::Show) => {
                                app.window.set_visible(false);
                                menubar::show_popover(&popover_window, last_tray_rect);
                                let _ = app.proxy.send_event(Message::Request(Request::Ready));
                            }
                            Some(menubar::MenuAction::OpenFull) => {
                                popover_window.set_visible(false);
                                menubar::show_window(&app.window);
                            }
                            Some(menubar::MenuAction::Hide) => {
                                popover_window.set_visible(false);
                                app.window.set_visible(false);
                            }
                            Some(menubar::MenuAction::Quit) => {
                                menu_bar.take();
                                *flow = ControlFlow::Exit;
                            }
                            None => {}
                        }
                        return;
                    }
                    _ => {}
                }
                let send = |data: Value| {
                    let script = format!("window.receive({data})");
                    let _ = view.evaluate_script(&script);
                    #[cfg(target_os = "macos")]
                    let _ = popover_view.evaluate_script(&script);
                };
                if let Err(error) = app.dispatch(msg, send, target) {
                    send(json!({"error":error,"syncing":app.syncing}));
                }
            }
            _ => {}
        }
    })
}

struct App {
    prefs: Preferences,
    window: tao::window::Window,
    proxy: tao::event_loop::EventLoopProxy<Message>,
    syncing: bool,
    reading_grok: bool,
    grok: grok::Background,
}

impl App {
    fn dispatch(
        &mut self,
        msg: Message,
        send: impl Fn(Value),
        target: &tao::event_loop::EventLoopWindowTarget<Message>,
    ) -> Result<(), String> {
        let mut feedback = String::new();
        let mut saved = "";
        let mut refresh = true;
        match msg {
            Message::Request(Request::OpenFull) => {
                #[cfg(target_os = "macos")]
                menubar::show_window(&self.window);
                return Ok(());
            }
            Message::Request(Request::Licenses) => {
                send(json!({"licenses": concat!(
                    include_str!("../LICENSE"), "\n", include_str!("../THIRD-PARTY-NOTICES.txt")
                )}));
                return Ok(());
            }
            Message::Tick => {
                if self.grok.portal.is_none() {
                    if self.grok.enabled {
                        self.grok.start(target, &self.window, false)?;
                    }
                    return Ok(());
                }
                if self.grok.poll(&self.proxy) {
                    return Ok(());
                }
                let visible = self.grok.portal.as_ref().is_some_and(|p| p.visible);
                self.grok.finish();
                self.grok.retry = true;
                crate::sync::save_grok(None).map_err(|e| e.to_string())?;
                if visible {
                    feedback = "读取 Grok 周额度超时，可稍后重试".into()
                }
            }
            Message::CancelPortal => {
                self.grok.finish();
                feedback = "已关闭 X 登录窗口".into();
            }
            Message::Meter(id, value) => {
                let Some(portal) = self.grok.portal.as_ref().filter(|p| p.window.id() == id) else {
                    return Ok(());
                };
                let visible = portal.visible;
                crate::sync::save_grok(Some(value)).map_err(|e| e.to_string())?;
                if visible {
                    self.grok.set_enabled(true)?;
                    feedback = "已连接 X，每 15 分钟自动刷新".into();
                } else {
                    self.grok.retry = false;
                    self.grok.finish();
                }
            }
            Message::Request(Request::LinkGrok) => {
                self.grok.start(target, &self.window, true)?;
                if let Some(portal) = &self.grok.portal {
                    portal.window.set_focus();
                }
                feedback = "正在读取周额度。如果 Grok 提示登录，请在窗口中完成验证。".into();
            }
            Message::Request(Request::DisableGrok) => {
                self.grok.set_enabled(false)?;
                feedback = "已关闭 X 自动刷新".into();
            }
            Message::DeepSeekDone(result) => feedback = result,
            Message::Done(failed) => {
                self.syncing = false;
                if failed {
                    feedback = "部分来源同步失败，请查看同步详情".into();
                }
            }
            Message::Request(Request::ConnectGrok) => {
                if !self.reading_grok {
                    if !open_grok() {
                        send(
                            json!({"browserError":"无法启动浏览器，请在 Chrome 或 Edge 打开 https://grok.com/dashboard 后点同步。"}),
                        );
                        return Ok(());
                    }
                    self.reading_grok = true;
                    let sender = self.proxy.clone();
                    thread::spawn(move || {
                        let result = crate::sync::connect_grok();
                        let _ = sender.send_event(Message::GrokDone(result));
                    });
                }
                send(json!({"waitingForGrok":true}));
                return Ok(());
            }
            Message::GrokDone(result) => {
                self.reading_grok = false;
                feedback = result;
            }
            Message::Request(Request::Ready | Request::Sync) => {
                db::init_db().map_err(|e| format!("数据库初始化失败 · {e}"))?;
                let read_browser = cfg!(windows) && !self.grok.enabled && self.grok.portal.is_none();
                if self.grok.enabled {
                    self.grok.start(target, &self.window, false)?;
                }
                if !self.syncing {
                    self.syncing = true;
                    let sender = self.proxy.clone();
                    thread::spawn(move || {
                        let failed = std::panic::catch_unwind(|| run_sync(read_browser))
                            .map(|r| r.iter().any(|s| s.status == "error"))
                            .unwrap_or(true);
                        let _ = sender.send_event(Message::Done(failed));
                    });
                }
            }
            Message::Request(Request::Preferences { prefs: p }) => {
                if !matches!(p.days, 0 | 1 | 7 | 30) {
                    return Err("不支持的时间范围".into());
                }
                refresh = p.days != self.prefs.days;
                self.window.set_always_on_top(p.pinned);
                self.window.set_theme(Some(p.theme()));
                self.prefs = p;
                fs::write(data_dir().join("view.json"), json!(p).to_string())
                    .map_err(|_| "无法保存窗口偏好")?;
            }
            Message::Request(Request::Events { filter, serial }) => {
                let events =
                    queries::events(self.prefs.days, &filter).map_err(|e| e.to_string())?;
                send(json!({"events":events,"serial":serial}));
                return Ok(());
            }
            Message::Request(Request::Manual {
                plan,
                model,
                input,
                output,
                note,
            }) => {
                if input < 0
                    || output < 0
                    || !(1..=9_007_199_254_740_991).contains(&input.saturating_add(output))
                {
                    return Err("请填写有效的 Token 数量，合计需大于 0".into());
                }
                actions::add_manual(&plan, model.trim(), input, output, None, note.trim())?;
                saved = "manual";
                feedback = "已保存用量记录".into();
            }
            Message::Request(Request::Keys { keys }) => {
                let updates = keys
                    .into_iter()
                    .filter(|(k, v)| {
                        matches!(
                            k.as_str(),
                            "openrouter" | "openai_admin" | "anthropic_admin" | "deepseek"
                        ) && !v.trim().is_empty()
                    })
                    .map(|(k, v)| (k, Some(v)))
                    .collect::<HashMap<_, _>>();
                if updates.is_empty() {
                    return Err("请先填写要更新的密钥".into());
                }
                db::save_secrets(&updates).map_err(|e| e.to_string())?;
                if updates.contains_key("deepseek") {
                    feedback = "密钥已保存，正在查询 DeepSeek 余额…".into();
                    let sender = self.proxy.clone();
                    thread::spawn(move || {
                        let _ = sender
                            .send_event(Message::DeepSeekDone(crate::sync::refresh_deepseek()));
                    });
                } else {
                    feedback = "密钥已保存到本机，下次同步时生效".into();
                }
                saved = "keys";
            }
            Message::Request(Request::Quota { plan, quota }) => {
                let conn = db::connect().map_err(|e| e.to_string())?;
                feedback = if quota.is_some() {
                    "额度已保存"
                } else {
                    "已清除自定义额度"
                }
                .into();
                crate::quota::save(&conn, &plan, quota)?;
                saved = "quota";
            }
            Message::Request(Request::Import { csv }) => {
                let n = actions::import_csv(&csv)?;
                feedback = format!("已导入 {n} 条记录");
                saved = "import";
            }
            #[cfg(target_os = "macos")]
            Message::Tray(_) | Message::Menu(_) => return Ok(()),
        }
        if refresh {
            let data =
                queries::summary(self.prefs.days).map_err(|e| format!("读取用量失败 · {e}"))?;
            send(json!({
                "data":data, "prefs":self.prefs, "syncing":self.syncing,
                "message":feedback, "saved":saved,
                "grokAuto":self.grok.enabled, "grokRetry":self.grok.retry,
                "grokBrowser":cfg!(windows),
                "grokLinking":self.grok.portal.as_ref().is_some_and(|p|p.visible),
                "waitingForGrok":self.reading_grok
            }));
        }
        Ok(())
    }
}
