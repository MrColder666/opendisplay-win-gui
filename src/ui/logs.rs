//! The log page: a live tail with a search box and a per-device filter.

use egui::{Align, Layout, Ui};

use crate::app::{App, Level, Nav};
use crate::theme::glass;
use crate::theme::{FONT_BODY, FONT_SMALL, SPACE_2};

pub fn draw(app: &mut App, ui: &mut Ui) -> egui::Rect {
    let t = app.tokens.clone();
    let mut rect = egui::Rect::NOTHING;

    super::page_header(app, ui, "日志", "实时跟随发送端的日志文件；可以按设备过滤、搜索、暂停。");

    glass::pane(ui, &t, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("搜索").size(FONT_BODY).color(t.text_weak));
            crate::ui::widgets::text_field(ui, &t, &mut app.log_search, "关键字，例如 pipeline");
            ui.add_space(SPACE_2);

            // Device filter: the addresses the log has actually mentioned.
            let mut tags: Vec<String> = Vec::new();
            for line in app.log_lines.iter().rev().take(400) {
                if let Some(parsed) = crate::core::log_parse::split_line(line) {
                    if parsed.is_device_tag() && !tags.contains(&parsed.tag) {
                        tags.push(parsed.tag);
                    }
                }
                if tags.len() >= 8 {
                    break;
                }
            }
            let current = app.log_device_filter.clone().unwrap_or_else(|| "全部".into());
            egui::ComboBox::from_id_salt("log-device")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(app.log_device_filter.is_none(), "全部").clicked() {
                        app.log_device_filter = None;
                    }
                    for tag in &tags {
                        let selected = app.log_device_filter.as_deref() == Some(tag.as_str());
                        if ui.selectable_label(selected, tag).clicked() {
                            app.log_device_filter = Some(tag.clone());
                        }
                    }
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(if app.log_paused { "继续" } else { "暂停" })
                    .clicked()
                {
                    app.log_paused = !app.log_paused;
                }
                if ui.button("复制全部").clicked() {
                    let text = app.log_lines.join("\n");
                    crate::ui::widgets::copy_to_clipboard(ui, &text);
                    app.toast(Level::Good, "已复制", format!("{} 行", app.log_lines.len()));
                }
                if ui.button("打开文件").clicked() {
                    app.open_path(crate::core::paths::tray_log());
                }
                if ui.button("清空视图").clicked() {
                    app.log_lines.clear();
                }
            });
        });
        ui.add_space(SPACE_2);

        let search = app.log_search.to_lowercase();
        let filter = app.log_device_filter.clone();
        let visible: Vec<&String> = app
            .log_lines
            .iter()
            .filter(|line| {
                if let Some(tag) = &filter {
                    let matches = crate::core::log_parse::split_line(line)
                        .map(|l| &l.tag == tag)
                        .unwrap_or(false);
                    if !matches {
                        return false;
                    }
                }
                if search.is_empty() {
                    true
                } else {
                    line.to_lowercase().contains(&search)
                }
            })
            .collect();

        ui.label(
            egui::RichText::new(format!("{} / {} 行", visible.len(), app.log_lines.len()))
                .size(FONT_SMALL)
                .color(t.text_weak),
        );
        ui.add_space(SPACE_2);

        if visible.is_empty() {
            glass::empty_state(
                ui,
                &t,
                "没有匹配的日志行",
                "发送端没在运行，或者过滤条件太窄。",
                Some("去诊断页看看"),
            );
            if app.nav == Nav::Logs && ui.button("去诊断页").clicked() {
                app.nav = Nav::Diagnostics;
            }
        } else {
            egui::ScrollArea::vertical()
                .id_salt("log-scroll")
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in visible {
                        let color = color_for(line, &t);
                        ui.label(
                            egui::RichText::new(line)
                                .monospace()
                                .size(FONT_SMALL)
                                .color(color),
                        );
                    }
                });
        }
        rect = ui.min_rect();
    });

    rect
}

/// Colour by what the line says, not by level: the sender has no levels, so
/// the wording is the only signal there is.
fn color_for(line: &str, t: &crate::theme::Tokens) -> egui::Color32 {
    let lower = line.to_lowercase();
    if lower.contains("failed") || lower.contains("error") || lower.contains("not connecting until") {
        crate::theme::STATUS_ERR
    } else if lower.contains("waiting") || lower.contains("retrying") || lower.contains("paused") {
        crate::theme::STATUS_WARN
    } else if lower.contains("pipeline ready") || lower.contains("connected via") {
        crate::theme::STATUS_OK
    } else {
        t.text_weak
    }
}
