//! Diagnostics: the one-off commands, and the output of the ones already run.

use egui::{Align, Layout, Ui};

use crate::app::{App, Level};
use crate::core::commands::{self, Diagnostic};
use crate::theme::glass;
use crate::theme::{FONT_BODY, FONT_SMALL, FONT_TITLE, SPACE_2, SPACE_3};
use crate::ui::widgets::{self, DotKind};

pub fn draw(app: &mut App, ui: &mut Ui) -> egui::Rect {
    let t = app.tokens.clone();
    let mut rect = egui::Rect::NOTHING;

    super::page_header(app, ui, "诊断", "每一条都是发送端自带的一次性命令；输出从它写的日志文件读取。");
    super::busy_row(app, ui);

    let list = commands::diagnostics();
    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "命令", Some(&format!("{} 条", list.len())));
        for diag in &list {
            glass::card(ui, &t, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(diag.title).size(FONT_BODY).color(t.text));
                            if diag.needs_admin {
                                ui.add_space(SPACE_2);
                                widgets::badge(ui, &t, "需要管理员", crate::theme::STATUS_WARN);
                            }
                        });
                        ui.label(egui::RichText::new(diag.detail).size(FONT_SMALL).color(t.text_weak));
                        ui.label(
                            egui::RichText::new(diag.args.join(" "))
                                .monospace()
                                .size(FONT_SMALL)
                                .color(t.text_weak),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if glass::primary_button(ui, &t, "运行").clicked() {
                            app.run_diagnostic(diag);
                        }
                    });
                });
            });
            ui.add_space(SPACE_2);
        }
        rect = ui.min_rect();
    });

    ui.add_space(SPACE_3);

    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "运行过的命令", None);
        if app.command_results.is_empty() {
            ui.label(
                egui::RichText::new("还没有运行过。上面挑一条试试。")
                    .size(FONT_BODY)
                    .color(t.text_weak),
            );
        } else {
            for (title, result) in app.command_results.clone() {
                glass::card(ui, &t, |ui| {
                    ui.horizontal(|ui| {
                        widgets::status_dot(ui, if result.ok() { DotKind::Live } else { DotKind::Bad });
                        ui.add_space(SPACE_2);
                        ui.label(egui::RichText::new(&title).size(FONT_TITLE).color(t.text));
                        ui.label(
                            egui::RichText::new(result.summary()).size(FONT_SMALL).color(t.text_weak),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("复制输出").clicked() {
                                widgets::copy_to_clipboard(ui, &result.output);
                                app.toast(Level::Good, "已复制输出", title.clone());
                            }
                        });
                    });
                    ui.add_space(SPACE_2);
                    if result.output_missing {
                        ui.label(
                            egui::RichText::new(
                                "这条命令没有留下日志文件——它把输出写进了别的控制台，或者还没写完。",
                            )
                            .size(FONT_SMALL)
                            .color(crate::theme::STATUS_WARN),
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt(format!("out-{title}"))
                            .max_height(180.0)
                            .show(ui, |ui| {
                                for line in result.output.lines().take(200) {
                                    ui.label(
                                        egui::RichText::new(line)
                                            .monospace()
                                            .size(FONT_SMALL)
                                            .color(t.text_weak),
                                    );
                                }
                            });
                    }
                });
                ui.add_space(SPACE_2);
            }
        }
    });

    ui.add_space(SPACE_3);

    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "正在运行的发送端", None);
        if app.processes.is_empty() {
            ui.label(egui::RichText::new("没有发现 opendisplay-win 进程。").size(FONT_BODY).color(t.text_weak));
        } else {
            for process in app.processes.clone() {
                glass::field_row(ui, &t, &process.label(), &format!("PID {}", process.pid));
            }
        }
        ui.add_space(SPACE_2);
        super::footer_actions(ui, |ui| {
            if ui.button("刷新").clicked() {
                app.last_slow_poll = std::time::Instant::now()
                    - std::time::Duration::from_millis(1500);
            }
        });
    });

    rect
}

/// Exposed so the palette can run one by key without duplicating the table.
pub fn find(key: &str) -> Option<Diagnostic> {
    commands::diagnostics().into_iter().find(|d| d.key == key)
}
