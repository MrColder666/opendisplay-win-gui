//! The window chrome: title bar, sidebar, tab row, status bar, shortcuts and
//! the confirmation modal.

use egui::{Align, CornerRadius, Frame, Key, Layout, Margin, Modal, Sense, Ui, ViewportCommand};

use crate::app::{App, ConfirmAction, Nav};
use crate::core::state::DeviceState;
use crate::theme::glass;
use crate::theme::{FONT_BODY, FONT_SMALL, SPACE_2, SPACE_3, SPACE_4};
use crate::ui::widgets::{self, DotKind};

const TITLE_BAR_HEIGHT: f32 = 38.0;
/// Width of the left navigation rail (kept narrow so portrait iPad preview
/// text and cards get the room).
const SIDEBAR_WIDTH: f32 = 176.0;
/// How close to the window edge a press starts a resize. Narrower than the
/// pane margins, so no control sits inside it.
const RESIZE_EDGE: f32 = 5.0;

/// The custom title bar. The window has no decorations, so this is the only
/// drag surface and the only place the window buttons live.
pub fn title_bar(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    let ctx = ui.ctx().clone();
    egui::Panel::top("title-bar")
        .resizable(false)
        .exact_size(TITLE_BAR_HEIGHT)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(t.backdrop)
                .inner_margin(Margin::symmetric(SPACE_3 as i8, 0)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                // Left: identity. Drawn first so it sits on the left edge.
                widgets::status_dot(
                    ui,
                    if app.book.streaming_count() > 0 {
                        DotKind::Live
                    } else if app.book.tray_conflict.is_some() {
                        DotKind::Bad
                    } else {
                        DotKind::Off
                    },
                );
                ui.add_space(SPACE_2);
                ui.label(
                    egui::RichText::new("opendisplay-win")
                        .size(FONT_BODY)
                        .strong()
                        .color(t.text),
                );
                ui.label(
                    egui::RichText::new(app.settings.mode.label())
                        .size(FONT_SMALL)
                        .color(t.text_weak),
                );
                ui.add_space(SPACE_3);

                // Middle: whatever is left between the label and the three
                // window buttons is a drag surface.
                let drag_width = (ui.available_width() - 3.0 * 40.0 - SPACE_2).max(24.0);
                let drag = ui.allocate_response(
                    egui::vec2(drag_width, TITLE_BAR_HEIGHT),
                    Sense::click_and_drag(),
                );
                if drag.double_clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                } else if drag.drag_started() {
                    // The top few px belong to the resize handle.
                    let near_top = ctx
                        .input(|i| i.pointer.hover_pos())
                        .map(|p| p.y - ctx.input(|i| i.viewport_rect().top()) <= RESIZE_EDGE)
                        .unwrap_or(false);
                    if !near_top {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }

                // Right: minimize, maximize/restore, close.
                if window_button(ui, &t, WinIcon::Minimize, "最小化").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                if window_button(ui, &t, WinIcon::Maximize, "最大化 / 还原").clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if window_button(ui, &t, WinIcon::Close, "关闭").clicked() {
                    // Closing hides to the tray: the sender keeps running.
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                    app.hidden_to_tray = true;
                }
            });
        });
}

#[derive(Clone, Copy)]
enum WinIcon {
    Minimize,
    Maximize,
    Close,
}

/// A window caption button drawn with strokes rather than font glyphs: some
/// of the Segoe/Win32 geometric symbols are missing from system fonts and
/// used to render as tofu boxes.
fn window_button(ui: &mut Ui, t: &crate::theme::Tokens, icon: WinIcon, tip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(40.0, 26.0), Sense::click());
    let close_hovered = matches!(icon, WinIcon::Close) && response.hovered();
    if response.hovered() {
        let fill = if close_hovered {
            egui::Color32::from_rgb(0xC4, 0x2B, 0x1C)
        } else {
            t.control_hover
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    let c = rect.center();
    let ink = if close_hovered { egui::Color32::WHITE } else { t.text };
    let stroke = egui::Stroke::new(1.3, ink);
    match icon {
        WinIcon::Minimize => {
            ui.painter().line_segment([egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x + 5.0, c.y)], stroke);
        }
        WinIcon::Maximize => {
            ui.painter().rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(10.0, 10.0)),
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        WinIcon::Close => {
            ui.painter().line_segment([egui::pos2(c.x - 4.5, c.y - 4.5), egui::pos2(c.x + 4.5, c.y + 4.5)], stroke);
            ui.painter().line_segment([egui::pos2(c.x - 4.5, c.y + 4.5), egui::pos2(c.x + 4.5, c.y - 4.5)], stroke);
        }
    }
    response.on_hover_text(tip)
}

/// The sidebar: five destinations, each with its number key. Lives in its
/// own `Panel::left` so it occupies real space beside the central pane
/// instead of being painted under it.
pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    egui::Panel::left("sidebar")
        .resizable(false)
        .exact_size(SIDEBAR_WIDTH)
        .show_separator_line(true)
        .frame(Frame::new().fill(t.backdrop).inner_margin(Margin::symmetric(SPACE_2 as i8, SPACE_2 as i8)))
        .show(ui, |ui| {
            sidebar_body(app, ui);
        });
}

fn sidebar_body(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    ui.add_space(SPACE_2);
    for nav in Nav::ALL {
        let selected = app.nav == nav;
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), Sense::click());
        if selected {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), t.control_active);
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), t.control_hover);
        }
        let text_color = if selected { t.text } else { t.text_weak };
        ui.painter().text(
            egui::pos2(rect.left() + SPACE_3, rect.center().y),
            egui::Align2::LEFT_CENTER,
            nav.title(),
            egui::FontId::proportional(FONT_BODY),
            text_color,
        );
        ui.painter().text(
            egui::pos2(rect.right() - SPACE_3, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            nav.key_hint(),
            egui::FontId::proportional(FONT_SMALL),
            t.text_weak,
        );
        if response.clicked() {
            app.nav = nav;
            app.settings.last_nav = nav;
        }
    }

    ui.add_space(SPACE_4);
    glass::divider(ui, &t);
    ui.add_space(SPACE_2);

    // The one thing worth seeing without navigating: how many iPads stream.
    let streaming = app.book.streaming_count();
    let total = app.book.devices.len();
    ui.label(
        egui::RichText::new(format!("{streaming} / {total} 台串流中"))
            .size(FONT_SMALL)
            .color(t.text_weak),
    );
    if let Some(dual) = &app.book.dual_screen {
        let (applied, detail) = dual;
        ui.add_space(SPACE_2);
        ui.label(
            egui::RichText::new(if *applied { "双屏布局已重排" } else { "双屏布局未应用" })
                .size(FONT_SMALL)
                .color(if *applied { crate::theme::STATUS_OK } else { crate::theme::STATUS_WARN }),
        )
        .on_hover_text(detail.clone());
    }
    if let Some(conflict) = &app.book.tray_conflict {
        ui.add_space(SPACE_2);
        ui.label(
            egui::RichText::new("已有另一个托盘在运行")
                .size(FONT_SMALL)
                .color(crate::theme::STATUS_ERR),
        )
        .on_hover_text(conflict.clone());
    }
}

/// The narrow-window navigation: the same five destinations as tabs.
pub fn tab_row(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    egui::Panel::top("tabs")
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(t.backdrop).inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for nav in Nav::ALL {
                    let selected = app.nav == nav;
                    let text = egui::RichText::new(nav.title())
                        .size(FONT_BODY)
                        .color(if selected { t.accent_text } else { t.text });
                    let button = ui.add(
                        egui::Button::new(text)
                            .fill(if selected { t.accent } else { egui::Color32::TRANSPARENT })
                            .corner_radius(CornerRadius::same(8)),
                    );
                    if button.clicked() {
                        app.nav = nav;
                        app.settings.last_nav = nav;
                    }
                }
            });
        });
}

/// The status bar: what the app knows, and the two shortcuts that matter.
pub fn status_bar(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    egui::Panel::bottom("status-bar")
        .resizable(false)
        .exact_size(30.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(t.backdrop).inner_margin(Margin::symmetric(SPACE_3 as i8, 0)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let streaming = app.book.streaming_count();
                let text = if let Some(conflict) = &app.book.tray_conflict {
                    format!("另一个托盘占用了互斥体：{}", first_line(conflict))
                } else if streaming > 0 {
                    format!("已连接 {streaming} 台")
                } else if app.book.devices.is_empty() {
                    "还没有配置 iPad".to_string()
                } else {
                    "没有设备在串流".to_string()
                };
                ui.label(egui::RichText::new(text).size(FONT_SMALL).color(t.text_weak));

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(egui::RichText::new("打开日志目录").size(FONT_SMALL))
                        .clicked()
                    {
                        app.open_path(crate::core::paths::sender_dir());
                    }
                    ui.add_space(SPACE_2);
                    let age = app.last_refresh.elapsed().as_secs();
                    ui.label(
                        egui::RichText::new(format!("上次刷新 {}s 前", age))
                            .size(FONT_SMALL)
                            .color(t.text_weak),
                    );
                    ui.add_space(SPACE_2);
                    widgets::key_hint(ui, &t, "Ctrl+K");
                });
            });
        });
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().to_string()
}

/// Keyboard shortcuts. Runs before the pages so a palette toggle is not eaten
/// by a text field.
pub fn handle_shortcuts(app: &mut App, ctx: &egui::Context) {
    let (ctrl_k, ctrl_r, ctrl_l, esc, digits) = ctx.input_mut(|i| {
        (
            i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::CTRL, Key::K)),
            i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::CTRL, Key::R)),
            i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::CTRL, Key::L)),
            i.key_pressed(Key::Escape),
            [
                i.key_pressed(Key::Num1),
                i.key_pressed(Key::Num2),
                i.key_pressed(Key::Num3),
                i.key_pressed(Key::Num4),
                i.key_pressed(Key::Num5),
            ],
        )
    });

    if ctrl_k {
        app.palette_open = !app.palette_open;
        app.palette_query.clear();
    }
    if ctrl_r {
        app.request_restart();
    }
    if ctrl_l {
        app.open_path(crate::core::paths::sender_dir());
    }
    if esc {
        if app.palette_open {
            app.palette_open = false;
        } else if app.confirm.is_some() {
            app.confirm = None;
        }
    }
    // Number keys switch pages only when no text field has focus, otherwise
    // typing an address containing digits would jump around.
    let typing = ctx.memory(|m| m.focused().is_some());
    if !typing && !app.palette_open {
        for (i, pressed) in digits.iter().enumerate() {
            if *pressed {
                app.nav = Nav::ALL[i];
                app.settings.last_nav = Nav::ALL[i];
            }
        }
    }

    // The tray can ask for the window back.
    if let Some(event) = crate::tray::poll(app) {
        match event {
            crate::tray::TrayEvent::Show => {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                app.hidden_to_tray = false;
            }
            crate::tray::TrayEvent::Restart => app.request_restart(),
            crate::tray::TrayEvent::Quit => app.quit = true,
        }
    }

    if app.quit {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

/// The confirmation modal. Nothing destructive happens without it.
pub fn confirm_modal(app: &mut App, ctx: &egui::Context) {
    let Some(confirm) = app.confirm.clone() else {
        return;
    };
    let t = app.tokens.clone();
    let mut answer: Option<bool> = None;
    Modal::new(egui::Id::unique("confirm-modal"))
        .frame(
            Frame::new()
                .fill(t.modal_fill)
                .stroke(t.hairline_px(ctx))
                .corner_radius(CornerRadius::same(crate::theme::RADIUS_PANE))
                .inner_margin(Margin::same(SPACE_4 as i8))
                .shadow(t.shadow),
        )
        .show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(egui::RichText::new(&confirm.title).size(crate::theme::FONT_TITLE).color(t.text));
            ui.add_space(SPACE_2);
            ui.label(egui::RichText::new(&confirm.body).size(FONT_BODY).color(t.text_weak));
            ui.add_space(SPACE_4);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if glass::primary_button(ui, &t, &confirm.accept).clicked() {
                    answer = Some(true);
                }
                if ui.button("取消").clicked() {
                    answer = Some(false);
                }
            });
        });

    match answer {
        Some(true) => {
            app.confirm = None;
            match confirm.action {
                ConfirmAction::RestartSender => app.restart_sender(),
                ConfirmAction::RemoveDevice(index) => {
                    if app.cfg.remove_device(index) {
                        app.mark_dirty();
                        app.save_config();
                    }
                }
                ConfirmAction::Quit => app.quit = true,
            }
        }
        Some(false) => app.confirm = None,
        None => {}
    }
}

/// The dot a device card shows, derived from its state.
pub fn dot_for(state: DeviceState, paused: bool) -> DotKind {
    match state {
        DeviceState::Streaming if !paused => DotKind::Live,
        DeviceState::Streaming => DotKind::Busy,
        DeviceState::Connecting | DeviceState::Blocked => DotKind::Busy,
        DeviceState::DriverMissing => DotKind::Bad,
        DeviceState::Idle => DotKind::Off,
    }
}


/// Edge and corner handles for a window with no system frame.
///
/// Without decorations Windows gives no resize border, so the app has to start
/// the resize itself. The strips are invisible; the cursor and the resize
/// command are the whole effect. A widget under the pointer wins, so the title
/// bar's drag region is not stolen by the top strip.
pub fn resize_handles(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let rect = ctx.input(|i| i.viewport_rect());
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let edge = RESIZE_EDGE;
    let corner = 12.0;

    let near_left = pos.x - rect.left() <= edge;
    let near_right = rect.right() - pos.x <= edge;
    let near_top = pos.y - rect.top() <= edge;
    let near_bottom = rect.bottom() - pos.y <= edge;
    let in_corner = |horizontal: bool, vertical: bool| -> bool {
        let h = if horizontal { pos.x - rect.left() <= corner || rect.right() - pos.x <= corner } else { true };
        let v = if vertical { pos.y - rect.top() <= corner || rect.bottom() - pos.y <= corner } else { true };
        h && v
    };

    let direction = match (near_left, near_right, near_top, near_bottom) {
        (true, _, true, _) if in_corner(true, true) => Some(egui::ResizeDirection::NorthWest),
        (_, true, true, _) if in_corner(true, true) => Some(egui::ResizeDirection::NorthEast),
        (true, _, _, true) if in_corner(true, true) => Some(egui::ResizeDirection::SouthWest),
        (_, true, _, true) if in_corner(true, true) => Some(egui::ResizeDirection::SouthEast),
        (true, false, false, false) => Some(egui::ResizeDirection::West),
        (false, true, false, false) => Some(egui::ResizeDirection::East),
        (false, false, true, false) => Some(egui::ResizeDirection::North),
        (false, false, false, true) => Some(egui::ResizeDirection::South),
        _ => None,
    };
    let Some(direction) = direction else {
        return;
    };

    ctx.set_cursor_icon(match direction {
        egui::ResizeDirection::North | egui::ResizeDirection::South => egui::CursorIcon::ResizeVertical,
        egui::ResizeDirection::East | egui::ResizeDirection::West => egui::CursorIcon::ResizeHorizontal,
        egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => egui::CursorIcon::ResizeNorthWest,
        egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => egui::CursorIcon::ResizeNorthEast,
    });

    // Only on the frame the button went down. The strips are narrower than
    // any margin the panes use, and the title bar's own drag region skips the
    // top strip, so this cannot swallow a click meant for a control.
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}
