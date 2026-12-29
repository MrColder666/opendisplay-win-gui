//! The tray icon: the window can be hidden, so something has to bring it back.
//!
//! The icon is drawn here rather than shipped as a file so the binary stays
//! self-contained, and it is generated at the sizes Windows asks for.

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

/// A rounded square with a screen-and-arrow glyph, drawn into an RGBA buffer.
fn icon_image() -> Result<Icon, tray_icon::BadIcon> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let center = SIZE as f32 / 2.0;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            // Rounded-square mask.
            let radius = 6.0;
            let half = center - 1.0;
            let qx = (dx.abs() - (half - radius)).max(0.0);
            let qy = (dy.abs() - (half - radius)).max(0.0);
            let outside = (qx * qx + qy * qy).sqrt() > radius;

            let i = ((y * SIZE + x) * 4) as usize;
            if outside {
                rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            // Background: the accent-ish blue, darker toward the bottom.
            let shade = 1.0 - (y as f32 / SIZE as f32) * 0.25;
            let mut r = (59.0 * shade) as u8;
            let mut g = (130.0 * shade) as u8;
            let mut b = (246.0 * shade) as u8;

            // A white "screen" rectangle with a notch, suggesting two displays.
            let in_screen = dx.abs() < 9.0 && dy.abs() < 6.5;
            let in_tablet = dx > 2.0 && dx < 11.0 && dy.abs() < 8.5 && !in_screen;
            if in_screen || in_tablet {
                r = 255;
                g = 255;
                b = 255;
            }
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = 255;
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE)
}

/// Reads one pending tray event, if any.
pub fn poll(app: &mut crate::app::App) -> Option<TrayEvent> {
    app.tray.rx.try_recv().ok()
}
