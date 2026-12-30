//! macOS menu bar status item for AI Plan Monitor.
use super::Message;
use tao::window::Window;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

const SHOW_ID: &str = "show-monitor";
const HIDE_ID: &str = "hide-monitor";
const QUIT_ID: &str = "quit-monitor";

pub struct MenuBar {
    _icon: TrayIcon,
}

impl MenuBar {
    pub fn install(proxy: tao::event_loop::EventLoopProxy<Message>) -> Result<Self, String> {
        hide_dock_icon()?;
        let tray_proxy = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = tray_proxy.send_event(Message::Tray(event));
        }));
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
            let _ = proxy.send_event(Message::Menu(event));
        })));

        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id(SHOW_ID, "打开 AI Plan Monitor", true, None),
            &MenuItem::with_id(HIDE_ID, "隐藏窗口", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(QUIT_ID, "退出", true, None),
        ])
        .map_err(|e| format!("无法创建菜单栏菜单 · {e}"))?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("AI Plan Monitor")
            .with_icon_templated(status_icon()?)
            .build()
            .map_err(|e| format!("无法创建菜单栏图标 · {e}"))?;
        wake_run_loop();
        Ok(Self { _icon: icon })
    }
}

pub fn is_toggle_click(event: &TrayIconEvent) -> bool {
    matches!(
        event,
        TrayIconEvent::Click {
            button: tray_icon::MouseButton::Left,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        }
    )
}

pub fn menu_action(event: &MenuEvent) -> Option<MenuAction> {
    match event.id.as_ref() {
        SHOW_ID => Some(MenuAction::Show),
        HIDE_ID => Some(MenuAction::Hide),
        QUIT_ID => Some(MenuAction::Quit),
        _ => None,
    }
}

pub enum MenuAction {
    Show,
    Hide,
    Quit,
}

pub fn toggle_window(window: &Window) {
    if window.is_visible() {
        window.set_visible(false);
    } else {
        show_window(window);
    }
}

pub fn show_window(window: &Window) {
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
}

fn hide_dock_icon() -> Result<(), String> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    let mtm = MainThreadMarker::new().ok_or("菜单栏模式需要在主线程启动")?;
    let app = NSApplication::sharedApplication(mtm);
    if app.setActivationPolicy(NSApplicationActivationPolicy::Accessory) {
        Ok(())
    } else {
        Err("无法隐藏 Dock 图标".into())
    }
}

fn wake_run_loop() {
    if let Some(run_loop) = objc2_core_foundation::CFRunLoop::main() {
        run_loop.wake_up();
    }
}

fn status_icon() -> Result<Icon, String> {
    const SIZE: u32 = 36;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    // Template image: three quota bars, matching the app mark at menu-bar size.
    fill_round_bar(&mut rgba, SIZE, 6, 16, 7, 14);
    fill_round_bar(&mut rgba, SIZE, 15, 8, 7, 22);
    fill_round_bar(&mut rgba, SIZE, 24, 13, 7, 17);
    Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| format!("无法绘制菜单栏图标 · {e}"))
}

fn fill_round_bar(rgba: &mut [u8], size: u32, x: u32, y: u32, w: u32, h: u32) {
    let radius = (w / 2).max(1);
    for py in y..y.saturating_add(h).min(size) {
        for px in x..x.saturating_add(w).min(size) {
            if in_round_rect(px, py, x, y, w, h, radius) {
                let i = ((py * size + px) * 4) as usize;
                rgba[i] = 0;
                rgba[i + 1] = 0;
                rgba[i + 2] = 0;
                rgba[i + 3] = 255;
            }
        }
    }
}

fn in_round_rect(px: u32, py: u32, x: u32, y: u32, w: u32, h: u32, radius: u32) -> bool {
    let dx = if px < x + radius {
        x + radius - px
    } else if px + 1 > x + w - radius {
        px + 1 - (x + w - radius)
    } else {
        0
    };
    let dy = if py < y + radius {
        y + radius - py
    } else if py + 1 > y + h - radius {
        py + 1 - (y + h - radius)
    } else {
        0
    };
    dx == 0 || dy == 0 || dx * dx + dy * dy <= radius * radius
}
