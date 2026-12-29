//! Toasts: one-shot feedback in the bottom-right corner, with an optional
//! action. They never replace the inline reason on a device card — a toast is
//! for something that just happened, the card is for what is true now.

use egui::{Align, CornerRadius, Frame, Layout, Margin};

use crate::app::{App, Level, ToastAction};
use crate::theme::{FONT_SMALL, FONT_TITLE, RADIUS_PANE, SPACE_2, SPACE_3, SPACE_4};

const TOAST_WIDTH: f32 = 340.0;

pub fn draw(app: &mut App, ctx: &egui::Context) {
    if app.toasts.is_empty() {
        return;
    }
    // Expire first, so a toast that just timed out is not drawn for one frame.
    app.toasts.retain(|t| t.born.elapsed() < t.ttl);

    let mut actions: Vec<(u64, ToastAction)> = Vec::new();
    let mut dismiss: Vec<u64> = Vec::new();

    egui::Area::new(egui::Id::unique("toasts"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-SPACE_4, -44.0))
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                for toast in app.toasts.iter().rev() {
                    let t = app.tokens.clone();
                    let accent = match toast.level {
                        Level::Good => crate::theme::STATUS_OK,
                        Level::Warn => crate::theme::STATUS_WARN,
                        Level::Error => crate::theme::STATUS_ERR,
                        Level::Info => t.accent,
                    };
                    Frame::new()
                        .fill(if t.vibrancy { t.pane_fill } else { t.card_fill })
                        .stroke(t.hairline_px(ctx))
                        .corner_radius(CornerRadius::same(RADIUS_PANE))
                        .inner_margin(Margin::same(SPACE_3 as i8))
                        .shadow(t.shadow)
                        .show(ui, |ui| {
                            ui.set_width(TOAST_WIDTH);
                            ui.horizontal(|ui| {
                                // A 3px accent bar instead of an icon: it
                                // carries the level without adding a glyph.
                                let bar = egui::Rect::from_min_size(
                                    ui.cursor().min,
                                    egui::vec2(3.0, 34.0),
                                );
                                ui.painter().rect_filled(bar, CornerRadius::same(2), accent);
                                ui.add_space(SPACE_3);
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        let title = if toast.count > 1 {
                                            format!("{} ×{}", toast.title, toast.count)
                                        } else {
                                            toast.title.clone()
                                        };
                                        ui.label(
                                            egui::RichText::new(title)
                                                .size(FONT_TITLE)
                                                .color(t.text),
                                        );
                                    });
                                    if !toast.detail.is_empty() {
                                        ui.label(
                                            egui::RichText::new(&toast.detail)
                                                .size(FONT_SMALL)
                                                .color(t.text_weak),
                                        );
                                    }
                                });
                            });
                            if toast.action.is_some() {
                                ui.add_space(SPACE_2);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("立即重启").clicked() {
                                        actions.push((toast.id, ToastAction::RestartSender));
                                    }
                                    if ui.button("关闭").clicked() {
                                        dismiss.push(toast.id);
                                    }
                                });
                            }
                        });
                    ui.add_space(SPACE_2);
                }
            });
        });

    for (id, action) in actions {
        app.dismiss_toast(id);
        match action {
            ToastAction::RestartSender => app.request_restart(),
            ToastAction::OpenLogs => app.nav = crate::app::Nav::Logs,
            ToastAction::OpenDiagnostics => app.nav = crate::app::Nav::Diagnostics,
            ToastAction::Copy(text) => {
                ctx.copy_text(text);
            }
            ToastAction::SwitchBackend(backend) => {
                app.cfg.display_backend = backend;
                app.mark_dirty();
                app.save_config();
            }
            ToastAction::Dismiss => {}
        }
    }
    for id in dismiss {
        app.dismiss_toast(id);
    }
}
