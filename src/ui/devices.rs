//! The device page: one card per iPad, with what it is doing and why.

use egui::{Align, Layout, Ui};

use crate::app::{App, Confirm, ConfirmAction, Level};
use crate::core::state::{DeviceState, Metrics};
use crate::theme::glass;
use crate::theme::{FONT_BODY, FONT_SMALL, FONT_TITLE, SPACE_2, SPACE_3};
use crate::ui::chrome::dot_for;
use crate::ui::widgets::{self, DotKind};

pub fn draw(app: &mut App, ui: &mut Ui) -> egui::Rect {
    let t = app.tokens.clone();
    let mut rect = egui::Rect::NOTHING;

    super::page_header(
        app,
        ui,
        "我的 iPad",
        "每台一张卡片：状态、传输、分辨率与码率，以及此刻为什么没在串流。",
    );
    super::restart_banner(app, ui);

    if let Some(error) = app.cfg_error.clone() {
        glass::card(ui, &t, |ui| {
            ui.horizontal(|ui| {
                widgets::status_dot(ui, DotKind::Bad);
                ui.add_space(SPACE_2);
                ui.label(egui::RichText::new(error).size(FONT_BODY).color(t.text));
            });
        });
        ui.add_space(SPACE_3);
    }

    let addresses = app.devices_sorted();
    if addresses.is_empty() {
        glass::pane(ui, &t, |ui| {
            if glass::empty_state(
                ui,
                &t,
                "还没有配置 iPad",
                "到「附近」扫描网络上的 iPad，或者手动输入它的地址。",
                Some("去扫描"),
            ) {
                app.nav = crate::app::Nav::Nearby;
            }
        });
        return rect;
    }

    for address in addresses {
        let Some(device) = app.book.get(&address).cloned() else {
            continue;
        };
        let index = app.cfg.index_of_address(&address);
        glass::pane(ui, &t, |ui| {
            rect = device_card(app, ui, &device, index);
        });
        ui.add_space(SPACE_3);
    }

    rect
}

fn device_card(app: &mut App, ui: &mut Ui, device: &crate::core::state::Device, index: Option<usize>) -> egui::Rect {
    let t = app.tokens.clone();
    let mut card_rect = egui::Rect::NOTHING;
    let stopped = app.sender_known_stopped();

    ui.horizontal(|ui| {
        widgets::status_dot(ui, if stopped { DotKind::Off } else { dot_for(device.state, device.paused) });
        ui.add_space(SPACE_2);
        ui.label(egui::RichText::new(device.label()).size(FONT_TITLE).color(t.text));
        ui.add_space(SPACE_2);
        ui.label(egui::RichText::new(&device.addr).size(FONT_SMALL).color(t.text_weak));

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if stopped {
                widgets::badge(ui, &t, "发送端未运行", crate::theme::STATUS_IDLE);
            } else {
                let color = match device.state {
                    DeviceState::Streaming if !device.paused => crate::theme::STATUS_OK,
                    DeviceState::Streaming | DeviceState::Connecting | DeviceState::Blocked => {
                        crate::theme::STATUS_WARN
                    }
                    DeviceState::DriverMissing => crate::theme::STATUS_ERR,
                    DeviceState::Idle => crate::theme::STATUS_IDLE,
                };
                widgets::badge(ui, &t, device.state.label(), color);
            }
            if !stopped && device.transport != crate::core::log_parse::Transport::None {
                widgets::badge(ui, &t, device.transport.label(), t.accent);
            }
        });
    });

    ui.add_space(SPACE_2);

    if stopped {
        glass::card(ui, &t, |ui| {
            ui.label(
                egui::RichText::new(
                    "发送端（opendisplay-win.exe）当前没有在运行，不会自动发起连接。下面若显示「连接中/正在串流」只是历史日志。点右下角「启动并连接」开始投屏。",
                )
                .size(FONT_BODY)
                .color(t.text_weak),
            );
        });
        ui.add_space(SPACE_2);
    }

    // The numbers, only when they mean something.
    if !stopped && device.state == DeviceState::Streaming {
        glass::card(ui, &t, |ui| {
            ui.horizontal(|ui| {
                metric(ui, &t, "画面", &device.metrics.summary());
                ui.add_space(SPACE_3);
                metric(ui, &t, "编码器", non_empty(&device.metrics.encoder));
                ui.add_space(SPACE_3);
                metric(
                    ui,
                    &t,
                    "动态码率",
                    if device.metrics.kbps == 0 {
                        "—".to_string()
                    } else if device.last_bitrate_healthy {
                        format!("{} kbps · 健康", device.metrics.kbps)
                    } else {
                        format!("{} kbps · 背压", device.metrics.kbps)
                    },
                );
            });
            if let Some(rung) = device.metrics.rung {
                ui.add_space(SPACE_2);
                ui.label(
                    egui::RichText::new(format!("画质阶梯第 {rung} 档：网络吃紧，已降低分辨率"))
                        .size(FONT_SMALL)
                        .color(crate::theme::STATUS_WARN),
                );
            }
            if device.dropped_queues > 0 {
                ui.add_space(SPACE_2);
                ui.label(
                    egui::RichText::new(format!("已丢弃 {} 次待发队列（保新帧）", device.dropped_queues))
                        .size(FONT_SMALL)
                        .color(t.text_weak),
                );
            }
        });
        ui.add_space(SPACE_2);
    }

    // The reason, when there is one. This is the line that turns "not
    // connected" into something the user can act on.
    if !stopped {
    if let Some(reason) = &device.reason {
        glass::card(ui, &t, |ui| {
            ui.horizontal(|ui| {
                let color = match device.state {
                    DeviceState::DriverMissing => crate::theme::STATUS_ERR,
                    DeviceState::Blocked | DeviceState::Connecting => crate::theme::STATUS_WARN,
                    _ => t.text_weak,
                };
                ui.label(egui::RichText::new(reason).size(FONT_BODY).color(color));
            });
            if device.state == DeviceState::DriverMissing {
                ui.add_space(SPACE_2);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("打开诊断").clicked() {
                        app.nav = crate::app::Nav::Diagnostics;
                    }
                    if ui.button("改用 Parsec").clicked() {
                        app.cfg.display_backend = "parsec".into();
                        app.mark_dirty();
                        app.save_config();
                    }
                });
            }
        });
        ui.add_space(SPACE_2);
    }
    }

    if device.head_cloned {
        glass::card(ui, &t, |ui| {
            ui.label(
                egui::RichText::new(
                    "iPad 屏幕正与真实屏幕克隆。发送端不会改克隆屏的模式——解克隆后它会自动按 iPad 方向转成竖屏。",
                )
                .size(FONT_BODY)
                .color(t.text_weak),
            );
            ui.horizontal(|ui| {
                if ui.button("解克隆放右侧").clicked() {
                    app.set_dual_side("right");
                }
                if ui.button("解克隆放左侧").clicked() {
                    app.set_dual_side("left");
                }
            });
        });
        ui.add_space(SPACE_2);
    }

    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if stopped {
            if ui.button("启动并连接").clicked() {
                app.connect_now();
            }
        } else {
            if let Some(index) = index {
                if ui.button("移除").clicked() {
                    app.confirm = Some(Confirm {
                        title: format!("从列表中移除 {}？", device.label()),
                        body: "只会改配置并重启发送端；iPad 上的 App 不受影响。".into(),
                        accept: "移除".into(),
                        action: ConfirmAction::RemoveDevice(index),
                    });
                }
            }
            if ui.button("看它的日志").clicked() {
                app.log_device_filter = Some(device.addr.clone());
                app.nav = crate::app::Nav::Logs;
            }
            if ui.button("复制地址").clicked() {
                widgets::copy_to_clipboard(ui, &device.addr);
                app.toast(Level::Good, "已复制地址", device.addr.clone());
            }
            if device.state == DeviceState::Streaming && ui.button("断开").clicked() {
                app.toast(
                    Level::Info,
                    "断开需要重启发送端",
                    "把设备从列表里移除并重启就是断开；单独断开一台要通过官方托盘。",
                );
            }
            if matches!(device.state, DeviceState::Idle | DeviceState::Connecting) && ui.button("重连").clicked() {
                app.request_restart();
            }
            if ui.button("双屏排版到右侧").clicked() {
                app.set_dual_side("right");
            }
        }
    });

    card_rect = ui.min_rect();
    card_rect
}

fn metric(ui: &mut Ui, t: &crate::theme::Tokens, label: &str, value: impl AsRef<str>) {
    let value = value.as_ref();
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(label).size(FONT_SMALL).color(t.text_weak));
        ui.label(egui::RichText::new(value).size(FONT_BODY).color(t.text));
    });
}

fn non_empty(text: &str) -> &str {
    if text.is_empty() {
        "—"
    } else {
        text
    }
}

/// The summary line the status bar uses, kept next to the page that owns it.
pub fn summary(app: &App) -> String {
    if app.sender_known_stopped() {
        return "发送端未运行".into();
    }
    let streaming = app.book.streaming_count();
    let total = app.book.devices.len();
    if total == 0 {
        "还没有配置 iPad".into()
    } else {
        format!("{streaming} / {total} 台串流中")
    }
}

/// Exposed so the palette can offer the same view without duplicating logic.
pub fn first_device_metrics(app: &App) -> Option<Metrics> {
    app.book
        .devices
        .values()
        .find(|d| d.state == DeviceState::Streaming)
        .map(|d| d.metrics.clone())
}
