//! The first-run wizard: four steps, skippable at any point.
//!
//! It exists because the sender needs three things to be true before anything
//! works (the executable, a virtual display driver, an encoder), and each of
//! them fails in a way that is invisible from the outside.

use egui::{Align, CornerRadius, Frame, Layout, Margin, Modal};

use crate::app::{App, Level, Nav};
use crate::core::commands;
use crate::theme::glass;
use crate::theme::{FONT_BODY, FONT_SMALL, FONT_TITLE, RADIUS_PANE, SPACE_2, SPACE_3, SPACE_4};
use crate::ui::widgets::{self, DotKind};

const STEPS: [&str; 4] = ["定位发送端", "环境自检", "添加设备", "连接"];

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(step) = app.wizard_step else {
        return;
    };
    let t = app.tokens.clone();
    let mut next: Option<usize> = None;
    let mut close = false;

    Modal::new(egui::Id::unique("wizard"))
        .frame(
            Frame::new()
                .fill(if t.vibrancy { t.pane_fill } else { t.card_fill })
                .stroke(t.hairline_px(ctx))
                .corner_radius(CornerRadius::same(RADIUS_PANE))
                .inner_margin(Margin::same(SPACE_4 as i8))
                .shadow(t.shadow),
        )
        .show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("第 {} / {} 步 · {}", step + 1, STEPS.len(), STEPS[step]))
                        .size(FONT_TITLE)
                        .color(t.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("跳过向导").clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(SPACE_2);

            // Progress: four dots, the current one filled.
            ui.horizontal(|ui| {
                for i in 0..STEPS.len() {
                    let color = if i <= step { t.accent } else { t.control_active };
                    ui.painter().circle_filled(ui.cursor().center(), 4.0, color);
                    ui.add_space(SPACE_3);
                }
            });
            ui.add_space(SPACE_3);

            match step {
                0 => step_locate(app, ui),
                1 => step_environment(app, ui),
                2 => step_devices(app, ui),
                _ => step_connect(app, ui),
            }

            ui.add_space(SPACE_4);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if step + 1 < STEPS.len() {
                    if glass::primary_button(ui, &t, "下一步").clicked() {
                        next = Some(step + 1);
                    }
                } else if glass::primary_button(ui, &t, "完成").clicked() {
                    close = true;
                }
                if step > 0 && ui.button("上一步").clicked() {
                    next = Some(step - 1);
                }
            });
        });

    if close {
        app.wizard_step = None;
        app.settings.onboarding_done = true;
        app.settings.save();
    } else if let Some(step) = next {
        app.wizard_step = Some(step);
    }
}

fn step_locate(app: &mut App, ui: &mut egui::Ui) {
    let t = app.tokens.clone();
    ui.label(
        egui::RichText::new("这个界面是 opendisplay-win 发送端的外壳：它读它的日志、改它的配置、调用它的命令。")
            .size(FONT_BODY)
            .color(t.text_weak),
    );
    ui.add_space(SPACE_3);
    match &app.settings.exe {
        Some(path) => {
            glass::card(ui, &t, |ui| {
                ui.horizontal(|ui| {
                    widgets::status_dot(ui, DotKind::Live);
                    ui.add_space(SPACE_2);
                    ui.label(
                        egui::RichText::new(path.display().to_string())
                            .size(FONT_BODY)
                            .color(t.text),
                    );
                });
            });
        }
        None => {
            glass::card(ui, &t, |ui| {
                ui.horizontal(|ui| {
                    widgets::status_dot(ui, DotKind::Bad);
                    ui.add_space(SPACE_2);
                    ui.label(
                        egui::RichText::new("没有找到 opendisplay-win.exe")
                            .size(FONT_BODY)
                            .color(t.text),
                    );
                });
                ui.add_space(SPACE_2);
                ui.label(
                    egui::RichText::new("在常见位置（%LOCALAPPDATA%\\Programs、Program Files）都没找到，手动选一个。")
                        .size(FONT_SMALL)
                        .color(t.text_weak),
                );
            });
        }
    }
    ui.add_space(SPACE_3);
    if ui.button("选择文件…").clicked() {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("opendisplay-win", &["exe"])
            .set_title("选择 opendisplay-win.exe")
            .pick_file()
        {
            app.settings.exe = Some(path);
            app.settings.save();
        }
    }
}

fn step_environment(app: &mut App, ui: &mut egui::Ui) {
    let t = app.tokens.clone();
    ui.label(
        egui::RichText::new("跑一遍自检：编码器、虚拟显示器、目标尺寸。失败的项目可以在这里直接修。")
            .size(FONT_BODY)
            .color(t.text_weak),
    );
    ui.add_space(SPACE_3);

    for key in ["preflight", "probe-encoder", "ensure-vdd"] {
        if let Some(diag) = crate::ui::diagnostics::find(key) {
            glass::card(ui, &t, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(diag.title).size(FONT_BODY).color(t.text));
                        ui.label(egui::RichText::new(diag.detail).size(FONT_SMALL).color(t.text_weak));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("运行").clicked() {
                            app.run_diagnostic(&diag);
                        }
                    });
                });
            });
            ui.add_space(SPACE_2);
        }
    }

    if let Some((title, result)) = app.command_results.first() {
        ui.add_space(SPACE_2);
        glass::card(ui, &t, |ui| {
            ui.label(
                egui::RichText::new(format!("{title}：{}", result.summary()))
                    .size(FONT_BODY)
                    .color(if result.ok() { crate::theme::STATUS_OK } else { crate::theme::STATUS_ERR }),
            );
            for line in result.output.lines().take(6) {
                ui.label(
                    egui::RichText::new(line)
                        .monospace()
                        .size(FONT_SMALL)
                        .color(t.text_weak),
                );
            }
        });
    }
    super::busy_row(app, ui);
}

fn step_devices(app: &mut App, ui: &mut egui::Ui) {
    let t = app.tokens.clone();
    ui.label(
        egui::RichText::new("扫描网络上的 iPad，一键加入；也可以稍后在「附近」页面添加。")
            .size(FONT_BODY)
            .color(t.text_weak),
    );
    ui.add_space(SPACE_3);

    let configured: Vec<String> = app.cfg.entries().iter().map(|e| e.address.clone()).collect();
    let rows = app.discovery.as_ref().map(|d| d.rows()).unwrap_or_default();
    if rows.is_empty() {
        glass::card(ui, &t, |ui| {
            ui.label(
                egui::RichText::new("还没听到广播。确认 iPad 上的 App 已打开且在同一网络。")
                    .size(FONT_BODY)
                    .color(t.text_weak),
            );
        });
    } else {
        for row in rows {
            let Some(address) = row.primary_address().map(|a| a.to_string()) else {
                continue;
            };
            let already = configured.contains(&address);
            glass::card(ui, &t, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(row.label()).size(FONT_BODY).color(t.text));
                    ui.label(
                        egui::RichText::new(address.clone())
                            .size(FONT_SMALL)
                            .color(t.text_weak),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if already {
                            widgets::badge(ui, &t, "已添加", crate::theme::STATUS_OK);
                        } else if ui.button("添加").clicked() {
                            app.add_discovered(&address, &row.label(), &row.id);
                        }
                    });
                });
            });
            ui.add_space(SPACE_2);
        }
    }
    ui.add_space(SPACE_2);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("或者手动输入地址").size(FONT_BODY).color(t.text_weak));
        widgets::text_field(ui, &t, &mut app.manual_address, "192.168.31.197");
        if ui.button("添加").clicked() {
            app.add_manual_device();
        }
    });
}

fn step_connect(app: &mut App, ui: &mut egui::Ui) {
    let t = app.tokens.clone();
    ui.label(
        egui::RichText::new("配置会在重启发送端后生效。重启后回到「设备」页面看状态点变绿。")
            .size(FONT_BODY)
            .color(t.text_weak),
    );
    ui.add_space(SPACE_3);

    let entries = app.cfg.entries();
    if entries.is_empty() {
        glass::card(ui, &t, |ui| {
            ui.label(
                egui::RichText::new("设备列表是空的——上一步没有添加任何 iPad。")
                    .size(FONT_BODY)
                    .color(crate::theme::STATUS_WARN),
            );
        });
    } else {
        for entry in &entries {
            glass::card(ui, &t, |ui| {
                glass::field_row(ui, &t, &entry.label(), &entry.address);
            });
            ui.add_space(SPACE_2);
        }
    }

    ui.add_space(SPACE_3);
    ui.horizontal(|ui| {
        if glass::primary_button(ui, &t, "保存并重启发送端").clicked() {
            app.save_config();
            app.restart_sender();
            app.toast(Level::Info, "正在重启", "重启后向导会关闭。");
            app.wizard_step = None;
            app.settings.onboarding_done = true;
            app.settings.save();
            app.nav = Nav::Devices;
        }
        if ui.button("先不重启").clicked() {
            app.save_config();
        }
    });
}

/// Keeps the diagnostics table honest: the wizard's three keys must exist.
#[allow(dead_code)]
pub fn wizard_keys_exist() -> bool {
    let keys: Vec<&str> = commands::diagnostics().iter().map(|d| d.key).collect();
    ["preflight", "probe-encoder", "ensure-vdd"]
        .iter()
        .all(|k| keys.contains(k))
}
