//! Pages and the shell that holds them.
//!
//! `draw` is the whole UI: a custom title bar, a sidebar (or a top tab row on
//! a narrow window), the page, a status bar, and the overlays (toasts, a
//! confirmation, the command palette, the first-run wizard). Pages never touch
//! the filesystem or spawn anything — they call methods on `App`.

pub mod chrome;
pub mod devices;
pub mod diagnostics;
pub mod logs;
pub mod nearby;
pub mod palette;
pub mod settings;
pub mod toast;
pub mod widgets;
pub mod wizard;

use egui::{Align, CornerRadius, Frame, Layout, Margin, Ui};

use crate::app::{App, Nav};
use crate::theme::glass;
use crate::theme::{SPACE_2, SPACE_3, SPACE_4};

/// The content width at which the sidebar collapses into tabs.
const NARROW: f32 = 720.0;
/// The width at which the second column appears next to the first.
const WIDE: f32 = 1100.0;
/// Content never stretches past this, so an ultrawide window does not turn
/// every row into a 3000px line.
const MAX_CONTENT: f32 = 1200.0;

pub fn draw(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let width = ctx.input(|i| i.viewport_rect().width());
    let narrow = width < NARROW;

    chrome::resize_handles(&ctx);
    chrome::title_bar(app, ui);

    // Panels must all be added before the CentralPanel, which fills whatever
    // space they leave. Otherwise the bottom bar is squeezed out and the page
    // is painted over the sidebar.
    chrome::status_bar(app, ui);
    if narrow {
        chrome::tab_row(app, ui);
    } else {
        chrome::sidebar(app, ui);
    }

    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(app.tokens.backdrop)
                .inner_margin(Margin::same(if narrow { SPACE_3 } else { SPACE_4 } as i8)),
        )
        .show(ui, |ui| {
            page_area(app, ui);
        });

    toast::draw(app, &ctx);
    palette::draw(app, &ctx);
    wizard::draw(app, &ctx);
    chrome::confirm_modal(app, &ctx);
}

/// Draws the current page, capped to `MAX_CONTENT` and centred.
fn page_area(app: &mut App, ui: &mut Ui) -> egui::Rect {
    let available = ui.available_width();
    let width = available.min(MAX_CONTENT);
    let mut rect = egui::Rect::NOTHING;
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.set_width(width);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(width);
                rect = match app.nav {
                    Nav::Devices => devices::draw(app, ui),
                    Nav::Nearby => nearby::draw(app, ui),
                    Nav::Settings => settings::draw(app, ui),
                    Nav::Logs => logs::draw(app, ui),
                    Nav::Diagnostics => diagnostics::draw(app, ui),
                };
            });
    });
    rect
}

/// The window-level hints row: which page, and what the app is doing.
pub fn page_header(app: &App, ui: &mut Ui, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).size(crate::theme::FONT_BIG).color(app.tokens.text));
        ui.add_space(SPACE_3);
        ui.label(
            egui::RichText::new(subtitle)
                .size(crate::theme::FONT_BODY)
                .color(app.tokens.text_weak),
        );
    });
    ui.add_space(SPACE_2);
}

/// A row of quiet buttons under a pane, right aligned.
pub fn footer_actions(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(SPACE_2);
    ui.with_layout(Layout::right_to_left(Align::Center), add);
}

/// The "needs restart" banner: shown whenever the config on disk is not what
/// the running sender loaded.
pub fn restart_banner(app: &mut App, ui: &mut Ui) {
    if !app.cfg_needs_restart {
        return;
    }
    let t = app.tokens.clone();
    glass::card(ui, &t, |ui| {
        ui.horizontal(|ui| {
            crate::ui::widgets::status_dot(ui, crate::ui::widgets::DotKind::Busy);
            ui.add_space(SPACE_2);
            ui.label(
                egui::RichText::new("配置已保存，但发送端还在用旧配置。")
                    .size(crate::theme::FONT_BODY)
                    .color(t.text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if glass::primary_button(ui, &t, "立即重启").clicked() {
                    app.request_restart();
                }
            });
        });
    });
    ui.add_space(SPACE_3);
}

/// A thin progress hint while a worker job runs.
pub fn busy_row(app: &App, ui: &mut Ui) {
    if let Some(text) = &app.busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(egui::RichText::new(text).size(crate::theme::FONT_BODY).color(app.tokens.text_weak));
        });
        ui.add_space(SPACE_2);
    }
}

/// A rounded rect that marks a selected row without adding a second glass
/// layer.
pub fn selection_plate(ui: &Ui, rect: egui::Rect, color: egui::Color32) {
    ui.painter().rect_filled(rect, CornerRadius::same(8), color);
}
