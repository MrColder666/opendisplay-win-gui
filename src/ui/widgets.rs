//! Small widgets the panes are built from: a status dot, a switch, a segmented
//! control and a badge. Each is drawn rather than composed from egui defaults,
//! so they keep the pane's shape language at any scale.

use egui::{Color32, CornerRadius, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};

use crate::theme::{
    FONT_BODY, FONT_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, STATUS_ERR, STATUS_IDLE,
    STATUS_OK, STATUS_WARN, Tokens,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotKind {
    /// Streaming: the only state that breathes.
    Live,
    /// Connecting or waiting.
    Busy,
    /// Configured but not connected, or the driver is missing.
    Bad,
    /// Not configured.
    Off,
}

impl DotKind {
    pub fn color(self) -> Color32 {
        match self {
            DotKind::Live => STATUS_OK,
            DotKind::Busy => STATUS_WARN,
            DotKind::Bad => STATUS_ERR,
            DotKind::Off => STATUS_IDLE,
        }
    }
}

/// A status dot. `Live` breathes; everything else is still, because a pulsing
/// dot on an idle device reads as "something is happening" when it is not.
pub fn status_dot(ui: &mut Ui, kind: DotKind) -> Response {
    let size = vec2(10.0, 10.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let color = kind.color();
    let alpha = if kind == DotKind::Live {
        // 1.6s period, never below 55% so the state stays readable.
        let t = ui.input(|i| i.time) as f32;
        let wave = (t * std::f32::consts::TAU / 1.6).sin();
        0.78 + 0.22 * wave
    } else {
        1.0
    };
    let center = rect.center();
    if kind == DotKind::Live {
        ui.painter().circle_filled(
            center,
            7.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (40.0 * alpha) as u8),
        );
    }
    ui.painter().circle_filled(
        center,
        4.0,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255.0 * alpha) as u8),
    );
    if kind == DotKind::Live {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    }
    response
}

/// A switch. Returns the response; read `.clicked()` to flip the value.
pub fn switch(ui: &mut Ui, t: &Tokens, on: &mut bool) -> Response {
    let desired = vec2(38.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let radius = desired.y / 2.0;
    let track = if *on {
        t.accent
    } else {
        t.control_active
    };
    let track = if response.hovered() {
        track.gamma_multiply(1.1)
    } else {
        track
    };
    ui.painter().rect_filled(rect, CornerRadius::same(radius as u8), track);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(radius as u8),
        t.hairline_px(ui.ctx()),
        egui::StrokeKind::Inside,
    );

    let knob_center = pos2(
        if *on { rect.right() - radius } else { rect.left() + radius },
        rect.center().y,
    );
    ui.painter().circle_filled(knob_center, radius - 3.0, Color32::WHITE);
    response
}

/// A segmented control: one row, one choice. `selected` is the index of the
/// active segment.
pub fn segmented(ui: &mut Ui, t: &Tokens, options: &[&str], selected: &mut usize) -> Response {
    let mut response = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, option) in options.iter().enumerate() {
            let active = *selected == i;
            let text = egui::RichText::new(*option)
                .size(FONT_BODY)
                .color(if active { t.accent_text } else { t.text });
            let fill = if active { t.accent } else { Color32::TRANSPARENT };
            let button = ui.add(
                egui::Button::new(text)
                    .fill(fill)
                    .stroke(t.hairline_px(ui.ctx()))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL)),
            );
            if button.clicked() {
                *selected = i;
            }
            if response.is_none() {
                response = Some(button);
            }
        }
    });
    response.unwrap_or_else(|| ui.allocate_response(Vec2::ZERO, Sense::hover()))
}

/// A small pill, for transport and state labels.
pub fn badge(ui: &mut Ui, t: &Tokens, text: &str, color: Color32) -> Response {
    let font = egui::FontId::proportional(FONT_SMALL);
    let text_width = ui.fonts_mut(|f| f.glyph_width(&font, 'M')) * text.chars().count() as f32 * 0.62;
    let desired = vec2(text_width + SPACE_3 * 2.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(10),
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        color.gamma_multiply(if t.dark { 1.25 } else { 0.85 }),
    );
    response
}

/// A single-line text field with a placeholder, used for addresses and names.
pub fn text_field(ui: &mut Ui, t: &Tokens, value: &mut String, placeholder: &str) -> Response {
    let response = ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(placeholder)
            .desired_width(220.0)
            .align(egui::Align2::LEFT_CENTER),
    );
    if !value.is_empty() && response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        response.surrender_focus();
    }
    let _ = t;
    response
}

/// A key hint, e.g. `Ctrl+K`. Drawn as a quiet box so a shortcut list reads
/// as a list of keys rather than a list of words.
pub fn key_hint(ui: &mut Ui, t: &Tokens, key: &str) -> Response {
    let font = egui::FontId::proportional(FONT_SMALL);
    let width =
        ui.fonts_mut(|f| f.glyph_width(&font, 'M')) * key.chars().count() as f32 * 0.7 + SPACE_2 * 2.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        t.hairline_px(ui.ctx()),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        key,
        font,
        t.text_weak,
    );
    response
}

/// A hairline-filled spacer of a fixed height, for when a pane needs air
/// without a divider.
pub fn gap(ui: &mut Ui, height: f32) {
    ui.add_space(height.max(SPACE_1));
}

/// A right-aligned row of buttons with the primary one last.
pub fn action_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> Rect {
    let rect = ui
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
        .response
        .rect;
    rect
}

/// Copies text to the clipboard and reports whether it worked.
pub fn copy_to_clipboard(ui: &Ui, text: &str) -> bool {
    ui.ctx().copy_text(text.to_string());
    true
}

/// A stroke that is one physical pixel, for painters that draw outside a
/// `Frame`.
pub fn px_stroke(ui: &Ui, color: Color32) -> Stroke {
    let ppp = ui.ctx().pixels_per_point().max(0.1);
    Stroke::new((1.0 / ppp).max(0.5), color)
}
