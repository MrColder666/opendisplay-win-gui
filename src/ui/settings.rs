//! Settings: general, advanced, and the GUI's own preferences.
//!
//! Every control writes into `app.cfg` and marks it dirty; nothing is written
//! to disk until the user saves, because the sender may be reading the file.

use egui::{Align, Layout, Ui};

use crate::app::{App, Level, Nav};
use crate::core::supervisor::RunMode;
use crate::theme::glass;
use crate::theme::{FONT_BODY, FONT_SMALL, FONT_TITLE, SPACE_2, SPACE_3};
use crate::ui::widgets;

pub fn draw(app: &mut App, ui: &mut Ui) -> egui::Rect {
    let t = app.tokens.clone();
    let mut rect = egui::Rect::NOTHING;

    super::page_header(app, ui, "设置", "改动会先留在这里，点保存才写盘；写盘后需要重启发送端。");
    super::restart_banner(app, ui);

    general(app, ui);
    ui.add_space(SPACE_3);
    advanced(app, ui);
    ui.add_space(SPACE_3);
    dual_screen(app, ui);
    ui.add_space(SPACE_3);
    bluetooth(app, ui);
    ui.add_space(SPACE_3);
    appearance(app, ui);

    ui.add_space(SPACE_3);
    glass::pane(ui, &t, |ui| {
        ui.horizontal(|ui| {
            if app.cfg_dirty {
                widgets::status_dot(ui, widgets::DotKind::Busy);
                ui.add_space(SPACE_2);
                ui.label(
                    egui::RichText::new("有未保存的改动")
                        .size(FONT_BODY)
                        .color(crate::theme::STATUS_WARN),
                );
            } else {
                widgets::status_dot(ui, widgets::DotKind::Live);
                ui.add_space(SPACE_2);
                ui.label(egui::RichText::new("配置与磁盘一致").size(FONT_BODY).color(t.text_weak));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if glass::primary_button(ui, &t, "保存").clicked() {
                    app.save_config();
                }
                if ui.button("放弃改动").clicked() {
                    let (cfg, error) = crate::core::config::OdConfig::load(&crate::core::paths::config_file());
                    app.cfg = cfg;
                    app.cfg_error = error;
                    app.cfg_dirty = false;
                }
            });
        });
        rect = ui.min_rect();
    });

    rect
}

fn bluetooth(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "蓝牙补充通道", Some("可选 · 只做发现与信令，不传视频"));
        ui.label(
            egui::RichText::new(
                "开启后，mDNS 找不到 iPad（例如 AP 隔离、访客网络）时会尝试用蓝牙低功耗找回它的地址。\
                 画面始终走 Wi-Fi / USB。需要 iPad 端运行配套的 BLE 服务才能被找到。",
            )
            .size(FONT_BODY)
            .color(t.text_weak),
        );
        ui.add_space(SPACE_2);
        glass::setting_row(
            ui,
            &t,
            "mDNS 失败时用蓝牙找回 iPad",
            Some("对应配置项 bleDiscovery；默认关闭"),
            |ui| {
                if widgets::switch(ui, &t, &mut app.cfg.ble_discovery).changed() {
                    app.mark_dirty();
                }
            },
        );
        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            if ui.button("扫一次附近的蓝牙设备（8 秒）").clicked() {
                if let Some(diag) = crate::core::commands::diagnostics()
                    .into_iter()
                    .find(|d| d.key == "ble-scan")
                {
                    app.nav = crate::app::Nav::Diagnostics;
                    app.run_diagnostic(&diag);
                }
            }
            ui.label(
                egui::RichText::new("在「诊断」页查看结果（含信号强度与距离分级）")
                    .size(FONT_SMALL)
                    .color(t.text_weak),
            );
        });
    });
}

fn general(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "常规", None);

        glass::setting_row(ui, &t, "启动后自动连接", Some("打开发送端就连接列表里的 iPad"), |ui| {
            if widgets::switch(ui, &t, &mut app.cfg.auto_reconnect).changed() {
                app.mark_dirty();
            }
        });
        ui.add_space(SPACE_2);
        glass::setting_row(
            ui,
            &t,
            "USB 掉线时回退到 Wi-Fi",
            Some("线松了先保住画面，线回来再切回去"),
            |ui| {
                if widgets::switch(ui, &t, &mut app.cfg.usb_wifi_failover).changed() {
                    app.mark_dirty();
                }
            },
        );
        ui.add_space(SPACE_2);
        glass::setting_row(ui, &t, "画质", Some("两档传输共用；动态码率始终开启"), |ui| {
            let mut selected = match app.cfg.picture_preset.as_str() {
                "balanced" => 1,
                "quality" => 2,
                _ => 0,
            };
            let before = selected;
            widgets::segmented(ui, &t, &["流畅", "均衡", "清晰"], &mut selected);
            if selected != before {
                app.cfg.picture_preset = ["speed", "balanced", "quality"][selected].to_string();
                app.mark_dirty();
            }
        });
        ui.add_space(SPACE_2);
        glass::setting_row(ui, &t, "开机自启", Some("登录 Windows 时启动本界面"), |ui| {
            let mut on = app.settings.autostart;
            if widgets::switch(ui, &t, &mut on).changed() {
                app.set_autostart(on);
            }
        });
    });
}

fn advanced(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "高级", Some("改错了可以在这里恢复"));

        glass::setting_row(
            ui,
            &t,
            "显示驱动",
            Some("自动：优先 MTT VDD，没有就用 Parsec VDD"),
            |ui| {
                let mut selected = match app.cfg.display_backend.as_str() {
                    "mtt" => 1,
                    "parsec" => 2,
                    _ => 0,
                };
                let before = selected;
                widgets::segmented(ui, &t, &["自动", "MTT", "Parsec"], &mut selected);
                if selected != before {
                    app.cfg.display_backend = ["auto", "mtt", "parsec"][selected].to_string();
                    app.mark_dirty();
                }
            },
        );
        ui.add_space(SPACE_2);
        glass::setting_row(
            ui,
            &t,
            "USB 与 Wi-Fi 分别设置画质",
            Some("打开后下面两行才生效"),
            |ui| {
                if widgets::switch(ui, &t, &mut app.cfg.separate_usb_wifi_picture).changed() {
                    app.mark_dirty();
                }
            },
        );

        if app.cfg.separate_usb_wifi_picture {
            ui.add_space(SPACE_2);
            glass::setting_row(ui, &t, "USB 画质", None, |ui| {
                let mut selected = preset_index(&app.cfg.usb_encode_preset);
                let before = selected;
                widgets::segmented(ui, &t, &["流畅", "均衡", "清晰"], &mut selected);
                if selected != before {
                    app.cfg.usb_encode_preset = preset_name(selected).to_string();
                    app.mark_dirty();
                }
            });
            ui.add_space(SPACE_2);
            glass::setting_row(ui, &t, "Wi-Fi 画质", None, |ui| {
                let mut selected = preset_index(&app.cfg.wifi_encode_preset);
                let before = selected;
                widgets::segmented(ui, &t, &["流畅", "均衡", "清晰"], &mut selected);
                if selected != before {
                    app.cfg.wifi_encode_preset = preset_name(selected).to_string();
                    app.mark_dirty();
                }
            });
            ui.add_space(SPACE_2);
            glass::setting_row(ui, &t, "USB 码率模式", None, |ui| {
                let mut selected = if app.cfg.usb_encode_mode == "fixed" { 1 } else { 0 };
                let before = selected;
                widgets::segmented(ui, &t, &["动态", "固定"], &mut selected);
                if selected != before {
                    app.cfg.usb_encode_mode = if selected == 1 { "fixed" } else { "dynamic" }.to_string();
                    app.mark_dirty();
                }
            });
            ui.add_space(SPACE_2);
            glass::setting_row(ui, &t, "Wi-Fi 码率模式", None, |ui| {
                let mut selected = if app.cfg.wifi_encode_mode == "fixed" { 1 } else { 0 };
                let before = selected;
                widgets::segmented(ui, &t, &["动态", "固定"], &mut selected);
                if selected != before {
                    app.cfg.wifi_encode_mode = if selected == 1 { "fixed" } else { "dynamic" }.to_string();
                    app.mark_dirty();
                }
            });
        }

        ui.add_space(SPACE_2);
        glass::setting_row(
            ui,
            &t,
            "忽略接收端解码预算",
            Some("老设备（Air 2 / mini 4）声明的 H.264 级别偏低，打开后按面板刷新率跑"),
            |ui| {
                if widgets::switch(ui, &t, &mut app.cfg.ignore_decode_budget).changed() {
                    app.mark_dirty();
                }
            },
        );

        ui.add_space(SPACE_3);
        glass::divider(ui, &t);
        ui.add_space(SPACE_2);
        ui.label(egui::RichText::new("运行形态").size(FONT_TITLE).color(t.text));
        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            let mut selected = match app.settings.mode {
                RunMode::Companion => 0,
                RunMode::Managed => 1,
            };
            let before = selected;
            widgets::segmented(ui, &t, &["伴随（推荐）", "托管"], &mut selected);
            if selected != before {
                app.settings.mode = if selected == 1 { RunMode::Managed } else { RunMode::Companion };
                app.settings.save();
                app.toast(
                    Level::Info,
                    "运行形态已切换",
                    "重启发送端后生效。托管模式下由本界面启动无界面发送端。",
                );
            }
        });
        ui.add_space(SPACE_2);
        let limitation = match app.settings.mode {
            RunMode::Companion => "官方托盘照常运行，负责连接、USB 与多设备；本界面只展示、配置和诊断。退出本界面不会结束托盘。",
            RunMode::Managed => "本界面为每台 iPad 启动一个无界面发送端。无界面模式只认 IP，没有 mDNS id 学习，USB 场景不如伴随模式；退出本界面会结束这些进程。",
        };
        ui.label(egui::RichText::new(limitation).size(FONT_SMALL).color(t.text_weak));

        ui.add_space(SPACE_3);
        glass::divider(ui, &t);
        ui.add_space(SPACE_2);
        glass::field_row(
            ui,
            &t,
            "发送端路径",
            &app
                .settings
                .exe
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "未设置".into()),
        );
        ui.add_space(SPACE_2);
        super::footer_actions(ui, |ui| {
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
            if ui.button("打开配置目录").clicked() {
                app.open_path(crate::core::paths::sender_dir());
            }
        });
    });
}

fn dual_screen(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "双屏布局", Some("主屏 + 竖屏 iPad"));
        ui.label(
            egui::RichText::new(
                "把 iPad 虚拟头放到主屏的左侧或右侧，成为真正的扩展屏；\
                 断开重连或主副屏切换后会自动重排。",
            )
            .size(FONT_BODY)
            .color(t.text_weak),
        );
        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            let mut selected = match app.cfg.ipad_side.as_str() {
                "left" => 1,
                "right" => 2,
                _ => 0,
            };
            let before = selected;
            widgets::segmented(ui, &t, &["不改动", "在左侧", "在右侧"], &mut selected);
            if selected != before {
                app.cfg.ipad_side = ["off", "left", "right"][selected].to_string();
                app.mark_dirty();
            }
        });
        ui.add_space(SPACE_2);
        glass::setting_row(
            ui,
            &t,
            "隐藏 iPad 上的任务栏",
            Some("竖屏被任务栏吃掉太多高度"),
            |ui| {
                if widgets::switch(ui, &t, &mut app.cfg.hide_taskbar_on_ipad).changed() {
                    app.mark_dirty();
                }
            },
        );
        ui.add_space(SPACE_2);
        glass::setting_row(
            ui,
            &t,
            "重连后把窗口放回原位",
            Some("只还原 iPad 上的窗口；主屏上你手动摆好的不动"),
            |ui| {
                if widgets::switch(ui, &t, &mut app.cfg.restore_windows).changed() {
                    app.mark_dirty();
                }
            },
        );
        ui.add_space(SPACE_2);
        super::footer_actions(ui, |ui| {
            if ui.button("恢复保存的拓扑").clicked() {
                app.nav = Nav::Diagnostics;
                app.toast(Level::Info, "在诊断页执行", "「恢复显示拓扑」会回到应用布局之前的桌面。");
            }
        });
    });
}

fn appearance(app: &mut App, ui: &mut Ui) {
    let t = app.tokens.clone();
    glass::pane(ui, &t, |ui| {
        glass::section_header(ui, &t, "外观", None);
        glass::setting_row(
            ui,
            &t,
            "窗口毛玻璃",
            Some("关闭后改用不透明底色；系统关闭透明效果时也会自动降级"),
            |ui| {
                let mut on = app.settings.vibrancy;
                if widgets::switch(ui, &t, &mut on).changed() {
                    app.set_vibrancy(on);
                }
            },
        );
        ui.add_space(SPACE_2);
        glass::field_row(ui, &t, "主题", if app.tokens.dark { "深色（跟随系统）" } else { "浅色（跟随系统）" });
    });
}

fn preset_index(name: &str) -> usize {
    match name {
        "balanced" => 1,
        "quality" => 2,
        _ => 0,
    }
}

fn preset_name(index: usize) -> &'static str {
    ["speed", "balanced", "quality"][index.min(2)]
}
