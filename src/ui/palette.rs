//! The command palette (Ctrl+K): every action in the app, searchable.
//!
//! Keyboard-first means the palette is the fastest path to anything, so it
//! lists navigation, connection actions and the diagnostics alike.

use egui::{CornerRadius, Frame, Key, Margin};

use crate::app::{App, Nav};
use crate::theme::{FONT_BODY, FONT_SMALL, RADIUS_PANE, SPACE_2, SPACE_4};

struct Entry {
    label: String,
    hint: &'static str,
    action: Action,
}

enum Action {
    Nav(Nav),
    Restart,
    Save,
    OpenLogs,
    OpenConfigDir,
    Diagnostic(&'static str),
    ToggleVibrancy,
}

fn entries(app: &App) -> Vec<Entry> {
    let mut list: Vec<Entry> = Vec::new();
    for nav in Nav::ALL {
        list.push(Entry {
            label: format!("前往：{}", nav.title()),
            hint: nav.key_hint(),
            action: Action::Nav(nav),
        });
    }
    list.push(Entry {
        label: "重启发送端（应用配置）".into(),
        hint: "Ctrl+R",
        action: Action::Restart,
    });
    list.push(Entry {
        label: "保存配置".into(),
        hint: "",
        action: Action::Save,
    });
    list.push(Entry {
        label: "打开日志目录".into(),
        hint: "Ctrl+L",
        action: Action::OpenLogs,
    });
    list.push(Entry {
        label: "打开配置目录".into(),
        hint: "",
        action: Action::OpenConfigDir,
    });
    list.push(Entry {
        label: if app.settings.vibrancy {
            "关闭窗口毛玻璃".into()
        } else {
            "打开窗口毛玻璃".into()
        },
        hint: "",
        action: Action::ToggleVibrancy,
    });
    for diag in crate::core::commands::diagnostics() {
        list.push(Entry {
            label: format!("诊断：{}", diag.title),
            hint: diag.key,
            action: Action::Diagnostic(diag.key),
        });
    }
    list
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    if !app.palette_open {
        return;
    }
    let t = app.tokens.clone();
    let mut chosen: Option<Action> = None;

    egui::Area::new(egui::Id::unique("palette"))
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0))
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            Frame::new()
                .fill(if t.vibrancy { t.pane_fill } else { t.card_fill })
                .stroke(t.hairline_px(ctx))
                .corner_radius(CornerRadius::same(RADIUS_PANE))
                .inner_margin(Margin::same(SPACE_4 as i8))
                .shadow(t.shadow)
                .show(ui, |ui| {
                    ui.set_width(520.0);
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut app.palette_query)
                            .hint_text("输入要做什么…")
                            .desired_width(480.0),
                    );
                    response.request_focus();

                    ui.add_space(SPACE_2);
                    let query = app.palette_query.to_lowercase();
                    let all = entries(app);
                    let matches: Vec<&Entry> = all
                        .iter()
                        .filter(|e| query.is_empty() || e.label.to_lowercase().contains(&query))
                        .collect();

                    if matches.is_empty() {
                        ui.label(
                            egui::RichText::new("没有匹配的命令")
                                .size(FONT_BODY)
                                .color(t.text_weak),
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .show(ui, |ui| {
                                for (i, entry) in matches.iter().enumerate() {
                                    let selected = i == 0;
                                    let row = ui.horizontal(|ui| {
                                        let text = egui::RichText::new(&entry.label)
                                            .size(FONT_BODY)
                                            .color(if selected { t.text } else { t.text_weak });
                                        let response = ui.selectable_label(selected, text);
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if !entry.hint.is_empty() {
                                                    crate::ui::widgets::key_hint(ui, &t, entry.hint);
                                                }
                                            },
                                        );
                                        response
                                    });
                                    if row.inner.clicked() {
                                        chosen = Some(match &entry.action {
                                            Action::Nav(n) => Action::Nav(*n),
                                            Action::Diagnostic(k) => Action::Diagnostic(k),
                                            Action::Restart => Action::Restart,
                                            Action::Save => Action::Save,
                                            Action::OpenLogs => Action::OpenLogs,
                                            Action::OpenConfigDir => Action::OpenConfigDir,
                                            Action::ToggleVibrancy => Action::ToggleVibrancy,
                                        });
                                    }
                                    ui.add_space(SPACE_2 / 2.0);
                                }
                            });
                    }

                    ui.add_space(SPACE_2);
                    ui.label(
                        egui::RichText::new("回车执行第一项 · Esc 关闭")
                            .size(FONT_SMALL)
                            .color(t.text_weak),
                    );

                    if ctx.input(|i| i.key_pressed(Key::Enter)) {
                        if let Some(first) = matches.first() {
                            chosen = Some(match &first.action {
                                Action::Nav(n) => Action::Nav(*n),
                                Action::Diagnostic(k) => Action::Diagnostic(k),
                                Action::Restart => Action::Restart,
                                Action::Save => Action::Save,
                                Action::OpenLogs => Action::OpenLogs,
                                Action::OpenConfigDir => Action::OpenConfigDir,
                                Action::ToggleVibrancy => Action::ToggleVibrancy,
                            });
                        }
                    }
                });
        });

    if let Some(action) = chosen {
        app.palette_open = false;
        app.palette_query.clear();
        match action {
            Action::Nav(nav) => {
                app.nav = nav;
                app.settings.last_nav = nav;
            }
            Action::Restart => app.request_restart(),
            Action::Save => app.save_config(),
            Action::OpenLogs => app.open_path(crate::core::paths::sender_dir()),
            Action::OpenConfigDir => app.open_path(crate::core::paths::sender_dir()),
            Action::ToggleVibrancy => app.set_vibrancy(!app.settings.vibrancy),
            Action::Diagnostic(key) => {
                if let Some(diag) = crate::ui::diagnostics::find(key) {
                    app.run_diagnostic(&diag);
                }
            }
        }
    }
}
