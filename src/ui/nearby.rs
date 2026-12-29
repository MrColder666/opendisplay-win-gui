//! The Nearby page: what is advertising itself on the network, plus a manual
//! address box for an iPad that is on another subnet or has mDNS off.

use egui::{Align, Layout, Ui};

use crate::app::{App, Level};
use crate::theme::glass;
use crate::theme::{FONT_BODY, FONT_SMALL, SPACE_2, SPACE_3};
use crate::ui::widgets::{self, DotKind};

pub fn draw(app: &mut App, ui: &mut Ui) -> egui::Rect {
    let t = app.tokens.clone();
    let mut rect = egui::Rect::NOTHING;

    super::page_header(
        app,
        ui,
        "附近",
        "正在监听 _opensidecar._tcp。发现的 iPad 可以一键加入设备列表。",
    );

    if let Some(error) = app.discovery_error.clone() {
        glass::card(ui, &t, |ui| {
            ui.horizontal(|ui| {
                widgets::status_dot(ui, DotKind::Bad);
                ui.add_space(SPACE_2);
                ui.label(egui::RichText::new(format!("mDNS 不可用：{error}")).size(FONT_BODY).color(t.text));
            });
            ui.add_space(SPACE_2);
            ui.label(
                egui::RichText::new("仍然可以手动输入地址添加设备。")
                    .size(FONT_SMALL)
                    .color(t.text_weak),
            );
        });
        ui.add_space(SPACE_3);
    }

    let configured: Vec<String> = app.cfg.entries().iter().map(|e| e.address.clone()).collect();
    let rows = app
        .discovery
        .as_ref()
        .map(|d| d.rows())
        .unwrap_or_default();

    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "发现的 iPad", Some(&format!("{} 台", rows.len())));
        if rows.is_empty() {
            ui.add_space(SPACE_3);
            ui.label(
                egui::RichText::new("还没有听到任何广播。")
                    .size(FONT_BODY)
                    .color(t.text_weak),
            );
            ui.label(
                egui::RichText::new("确认 iPad 上的 OpenDisplay App 已打开，并且和电脑在同一个网络。")
                    .size(FONT_SMALL)
                    .color(t.text_weak),
            );
            ui.add_space(SPACE_3);
        } else {
            for row in rows {
                let Some(address) = row.primary_address().map(|a| a.to_string()) else {
                    continue;
                };
                let already = configured.contains(&address);
                glass::card(ui, &t, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(row.label()).size(FONT_BODY).color(t.text));
                            ui.label(
                                egui::RichText::new(format!(
                                    "{address}:{} · {}",
                                    row.port,
                                    row.host.trim_end_matches('.')
                                ))
                                .size(FONT_SMALL)
                                .color(t.text_weak),
                            );
                            if !row.id.is_empty() {
                                ui.label(
                                    egui::RichText::new(format!("id {}", row.id))
                                        .size(FONT_SMALL)
                                        .color(t.text_weak),
                                );
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if already {
                                widgets::badge(ui, &t, "已在列表", crate::theme::STATUS_OK);
                            } else if glass::primary_button(ui, &t, "添加").clicked() {
                                app.add_discovered(&address, &row.label(), &row.id);
                            }
                        });
                    });
                });
                ui.add_space(SPACE_2);
            }
        }
    });
    ui.add_space(SPACE_3);

    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "手动添加", Some("地址必填，名称可选"));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("地址").size(FONT_BODY).color(t.text_weak));
            widgets::text_field(ui, &t, &mut app.manual_address, "192.168.31.197");
        });
        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("名称").size(FONT_BODY).color(t.text_weak));
            widgets::text_field(ui, &t, &mut app.manual_nickname, "客厅 iPad");
        });
        ui.add_space(SPACE_2);
        ui.label(
            egui::RichText::new("手动添加的地址没有 mDNS id，发送端会跟随它 hello 里的 id。")
                .size(FONT_SMALL)
                .color(t.text_weak),
        );
        super::footer_actions(ui, |ui| {
            if glass::primary_button(ui, &t, "添加到设备列表").clicked() {
                app.add_manual_device();
            }
            if ui.button("清空").clicked() {
                app.manual_address.clear();
                app.manual_nickname.clear();
            }
        });
        rect = ui.min_rect();
    });

    rect
}

/// Refreshes the list by dropping what was found; the browse keeps running, so
/// the entries come back within a moment.
pub fn rescan(app: &mut App) {
    if let Some(discovery) = app.discovery.as_mut() {
        discovery.clear();
        app.toast(Level::Info, "已清空列表", "正在重新监听广播。");
    }
}
