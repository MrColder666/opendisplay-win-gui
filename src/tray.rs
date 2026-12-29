//! The tray icon: the window can be hidden, so something has to bring it back.
//!
//! Uses the same rendered app logo as the executable and taskbar icon; the RGBA
//! buffer is baked in at compile time so the binary stays self-contained.

use std::sync::mpsc::{Receiver, channel};

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Show,
    Restart,
    Quit,
}

pub struct Tray {
    _icon: Option<tray_icon::TrayIcon>,
    rx: Receiver<TrayEvent>,
}

impl Tray {
    /// Builds the tray icon. A failure here is not fatal: the window simply
    /// has no tray entry, and closing it really closes it.
    pub fn new() -> Self {
        let (tx, rx) = channel();
        let menu = Menu::new();
        let show = MenuItem::with_id("show", "显示窗口", true, None);
        let restart = MenuItem::with_id("restart", "重启发送端", true, None);
        let quit = MenuItem::with_id("quit", "退出", true, None);
        let _ = menu.append_items(&[
            &show,
            &PredefinedMenuItem::separator(),
            &restart,
            &PredefinedMenuItem::separator(),
            &quit,
        ]);

        // The handler runs on the tray's own thread, so it only forwards.
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            let id = event.id().as_ref().to_string();
            let _ = match id.as_str() {
                "show" => tx.send(TrayEvent::Show),
                "restart" => tx.send(TrayEvent::Restart),
                "quit" => tx.send(TrayEvent::Quit),
                _ => Ok(()),
            };
        })));

        let icon = match icon_image() {
            Ok(icon) => icon,
            Err(_) => {
                return Self { _icon: None, rx };
            }
        };

        let built = TrayIconBuilder::new()
            .with_tooltip("opendisplay-win")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build();

        Self {
            _icon: built.ok(),
            rx,
        }
    }

    pub fn has_icon(&self) -> bool {
        self._icon.is_some()
    }
}

/// The 32x32 tray icon decoded from the baked-in RGBA buffer.
fn icon_image() -> Result<Icon, tray_icon::BadIcon> {
    const SIZE: u32 = 32;
    Icon::from_rgba(include_bytes!("../assets/icon-32.rgba").to_vec(), SIZE, SIZE)
}

/// Reads one pending tray event, if any.
pub fn poll(app: &mut crate::app::App) -> Option<TrayEvent> {
    app.tray.rx.try_recv().ok()
}
