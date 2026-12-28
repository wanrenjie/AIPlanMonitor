use super::Message;
use crate::{
    collectors::grok::{is_overview, parse_dashboard, DASHBOARD},
    paths::data_dir,
};
use std::time::{Duration, Instant};
use tao::{
    dpi::LogicalSize,
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Window, WindowBuilder},
};
#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use wry::{WebContext, WebView, WebViewBuilder};

const INTERVAL: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_secs(2);
const READING: &str = include_str!("../ui/grok-meter.js");

fn trusted(url: &str) -> bool {
    let Ok(uri) = url::Url::parse(url) else {
        return false;
    };
    uri.scheme() == "https"
        && uri.port().is_none()
        && uri.username().is_empty()
        && uri.password().is_none()
        && uri.host_str().is_some_and(|host| {
            // Grok's first-party sign-in completes via two additional origins.
            // Allow only the sign-in handoff path, never log the query string.
            if matches!(host, "auth.grokusercontent.com" | "auth.cursor.com") {
                return uri.path() == "/set-cookie";
            }
            ["grok.com", "x.ai", "x.com", "twitter.com"]
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")))
        })
}

pub(super) struct Portal {
    view: WebView,
    pub window: Window,
    pub visible: bool,
    deadline: Instant,
    redirected: bool,
}

pub(super) struct Background {
    pub enabled: bool,
    pub portal: Option<Portal>,
    pub next: Option<Instant>,
    pub retry: bool,
}

impl Background {
    pub fn new() -> Self {
        Self {
            enabled: data_dir().join("grok-auto").exists(),
            portal: None,
            next: None,
            retry: false,
        }
    }
    pub fn set_enabled(&mut self, on: bool) -> Result<(), String> {
        let path = data_dir().join("grok-auto");
        if on {
            std::fs::write(path, b"enabled").map_err(|_| "无法保存自动刷新设置")?;
        } else if path.exists() {
            std::fs::remove_file(path).map_err(|_| "无法关闭自动刷新")?;
        }
        self.enabled = on;
        self.retry = false;
        self.finish();
        Ok(())
    }
    pub fn finish(&mut self) {
        self.portal = None;
        self.next = self.enabled.then(|| Instant::now() + INTERVAL);
    }
    pub fn start(
        &mut self,
        target: &EventLoopWindowTarget<Message>,
        owner: &Window,
        visible: bool,
    ) -> Result<(), String> {
        if let Some(p) = self.portal.as_mut() {
            if visible {
                p.visible = true;
                p.deadline = Instant::now() + Duration::from_secs(600);
                p.window.set_visible(true);
                p.window.set_minimized(false);
                p.window.set_focus();
            }
            return Ok(());
        }
        self.finish();
        let builder = WindowBuilder::new();
        // An owned login window stays above a pinned monitor. A background
        // refresh has no owner and never changes focus or taskbar order.
        #[cfg(windows)]
        let builder = if visible {
            builder.with_owner_window(owner.hwnd())
        } else {
            builder
        };
        #[cfg(not(windows))]
        let _ = owner;
        let window = builder
            .with_title("Grok · 登录后自动同步 | AI Plan Monitor")
            .with_inner_size(LogicalSize::new(970, 760))
            .with_visible(visible)
            .with_focused(visible)
            .build(target)
            .map_err(|_| "无法创建 Grok 窗口")?;
        // Isolated persistent browser profile. No IPC, cookies or input fields exposed to the app.
        let mut context = WebContext::new(Some(data_dir().join("GrokWebView")));
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(DASHBOARD)
            .with_focused(visible)
            .with_devtools(false)
            .with_general_autofill_enabled(false)
            .with_navigation_handler(|url| trusted(&url))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .build(&window)
            .map_err(|_| "无法加载 Grok，请检查系统网页组件")?;
        self.portal = Some(Portal {
            view,
            window,
            visible,
            redirected: false,
            deadline: Instant::now() + Duration::from_secs(if visible { 600 } else { 60 }),
        });
        self.next = Some(Instant::now() + POLL);
        Ok(())
    }
    pub fn poll(&mut self, proxy: &EventLoopProxy<Message>) -> bool {
        let Some(p) = self.portal.as_mut() else {
            return false;
        };
        if Instant::now() >= p.deadline {
            return false;
        }
        self.next = Some(Instant::now() + POLL);
        let Ok(url) = p.view.url() else { return true };
        if is_overview(&url) {
            let sender = proxy.clone();
            let id = p.window.id();
            let _ = p.view.evaluate_script_with_callback(READING, move |raw| {
                if let Some(value) = parse_dashboard(&raw) {
                    let _ = sender.send_event(Message::Meter(id, value));
                }
            });
        } else if !p.redirected
            && (url == "https://grok.com/" || url.starts_with("https://grok.com/?"))
        {
            p.redirected = true;
            let _ = p.view.load_url(DASHBOARD);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a desktop webview"]
    fn hidden_dashboard_fixture() {
        use tao::{
            event::Event,
            event_loop::{ControlFlow, EventLoopBuilder},
            platform::run_return::EventLoopExtRunReturn,
        };
        #[cfg(windows)]
        use tao::platform::windows::EventLoopBuilderExtWindows;
        let mut builder = EventLoopBuilder::<String>::with_user_event();
        #[cfg(windows)]
        let builder = builder.with_any_thread(true);
        let mut events = builder.build();
        let sender = events.create_proxy();
        let window = WindowBuilder::new()
            .with_visible(false)
            .with_focused(false)
            .build(&events)
            .unwrap();
        let tomorrow = chrono::Utc::now().date_naive().succ_opt().unwrap();
        let html = format!(
            r#"<p>Resets {} (UTC)</p>
          <div role="meter" aria-label="Credits" aria-valuenow="80"></div>
          <div role="meter" aria-label="Weekly included usage" aria-valuenow="12.75"></div>"#,
            tomorrow.format("%e %b %Y")
        );
        let mut context = WebContext::new(Some(std::env::temp_dir().join("aipm-webview-fixture")));
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_focused(false)
            .with_html(html)
            .build(&window)
            .unwrap();
        // Supply the expected location only inside the local fixture.
        let script = format!(
            "((location) => {})({{origin:'https://grok.com',pathname:'/dashboard'}})",
            READING.trim()
        );
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut reading = None;
        let mut next = Instant::now();
        events.run_return(|event, _, flow| {
            if let Event::UserEvent(raw) = event {
                reading = parse_dashboard(&raw);
            }
            if reading.is_some() || Instant::now() >= deadline {
                *flow = ControlFlow::Exit;
                return;
            }
            if Instant::now() >= next {
                next = Instant::now() + Duration::from_millis(300);
                let proxy = sender.clone();
                view.evaluate_script_with_callback(&script, move |s| {
                    let _ = proxy.send_event(s);
                })
                .unwrap();
            }
            *flow = ControlFlow::WaitUntil(next);
        });
        assert_eq!(reading.unwrap()["remaining"], 87.25);
        let mut state = Background {
            enabled: true,
            portal: None,
            next: None,
            retry: false,
        };
        let start = Instant::now();
        state.finish();
        assert!(state.next.unwrap() >= start + Duration::from_secs(900));
        state.enabled = false;
        state.finish();
        assert!(state.next.is_none());
    }

    #[test]
    fn login_navigation_is_restricted() {
        assert!(trusted(DASHBOARD));
        assert!(trusted("https://accounts.x.ai/sign-in"));
        assert!(trusted("https://x.com/i/flow/login"));
        assert!(trusted("https://auth.grokusercontent.com/set-cookie"));
        assert!(trusted("https://auth.cursor.com/set-cookie"));
        for url in [
            "https://auth.cursor.com/",
            "https://auth.grokusercontent.com/unrelated",
            "https://other.grokusercontent.com/set-cookie",
            "https://auth.cursor.com.example.org/set-cookie",
            "https://user@auth.cursor.com/set-cookie",
            "http://grok.com",
            "https://grok.com.example/",
            "https://badx.com",
            "https://x.com@other.org/",
            "file:///test",
        ] {
            assert!(!trusted(url));
        }
    }
}
