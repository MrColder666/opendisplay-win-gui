//! The two structural units: a glass pane and a card inside it.
//!
//! Glass is only allowed at two levels — the window (system Acrylic) and the
//! pane. A card is a grouping inside a pane, not a third glass layer, so it
//! gets a lighter fill and no shadow. Nothing here blurs per control; egui
//! cannot, and pretending otherwise is what makes a UI look muddy.

use egui::{Color32, CornerRadius, Frame, Margin, Response, Shadow, Stroke, Ui};

use super::{RADIUS_CONTROL, RADIUS_PANE, SPACE_3, SPACE_4, Tokens};

/// A glass pane: translucent fill, one hairline, a soft shadow.
pub fn pane(ui: &mut Ui, t: &Tokens, add: impl FnOnce(&mut Ui)) -> Response {
    Frame::new()
        .fill(t.pane_fill)
        .stroke(t.hairline_px(ui.ctx()))
        .corner_radius(CornerRadius::same(RADIUS_PANE))
        .inner_margin(Margin::same(SPACE_4 as i8))
        .shadow(t.shadow)
        .show(ui, add)
        .response
}

/// A pane without the shadow, for full-width regions (the sidebar, the status
/// bar) where a drop shadow would only bleed into the content.
pub fn flat_pane(ui: &mut Ui, t: &Tokens, add: impl FnOnce(&mut Ui)) -> Response {
    Frame::new()
        .fill(t.pane_fill)
        .stroke(t.hairline_px(ui.ctx()))
        .inner_margin(Margin::same(SPACE_3 as i8))
        .show(ui, add)
        .response
}

/// A card inside a pane: lighter fill, hairline, no shadow.
pub fn card(ui: &mut Ui, t: &Tokens, add: impl FnOnce(&mut Ui)) -> Response {
    Frame::new()
        .fill(t.card_fill)
        .stroke(t.hairline_px(ui.ctx()))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL + 2))
        .inner_margin(Margin::same(SPACE_3 as i8))
        .show(ui, add)
        .response
}

/// A card that reacts to the pointer: the fill lifts on hover and the whole
/// card is one click target. Used for device rows and Nearby rows.
pub fn interactive_card(ui: &mut Ui, t: &Tokens, add: impl FnOnce(&mut Ui)) -> Response {
    let response = card(ui, t, add);
    if response.hovered() {
        ui.painter().rect_filled(
            response.rect,
            CornerRadius::same(RADIUS_CONTROL + 2),
            Color32::from_rgba_unmultiplied(255, 255, 255, if t.dark { 10 } else { 30 }),
        );
    }
    response
}

/// A section heading inside a pane: title on the left, optional hint on the
/// right, then a hairline under it.
pub fn section_header(ui: &mut Ui, t: &Tokens, title: &str, hint: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).size(super::FONT_TITLE).color(t.text));
        if let Some(hint) = hint {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(hint).size(super::FONT_SMALL).color(t.text_weak));
            });
        }
    });
    ui.add_space(super::SPACE_2);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.left()..=rect.right(),
        ui.cursor().top(),
        t.hairline_px(ui.ctx()),
    );
    ui.add_space(super::SPACE_2);
}

/// A label/value row: the label is weak, the value is strong, and the value
/// is right-aligned so a column of rows lines up.
pub fn field_row(ui: &mut Ui, t: &Tokens, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(super::FONT_BODY).color(t.text_weak));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).size(super::FONT_BODY).color(t.text));
        });
    });
}

/// A key/value row whose value is a control, with the label on the left.
pub fn setting_row(
    ui: &mut Ui,
    t: &Tokens,
    label: &str,
    hint: Option<&str>,
    add: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(label).size(super::FONT_BODY).color(t.text));
            if let Some(hint) = hint {
                ui.label(egui::RichText::new(hint).size(super::FONT_SMALL).color(t.text_weak));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

/// A thin separator that respects the pane's margins.
pub fn divider(ui: &mut Ui, t: &Tokens) {
    ui.add_space(super::SPACE_2);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.left()..=rect.right(),
        ui.cursor().top(),
        t.hairline_px(ui.ctx()),
    );
    ui.add_space(super::SPACE_2);
}

/// An empty-state block: a title, one line of explanation and at most one
/// action. Deliberately not an illustration — this app has no decorative art.
pub fn empty_state(ui: &mut Ui, t: &Tokens, title: &str, detail: &str, action: Option<&str>) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space(super::SPACE_6);
        ui.label(egui::RichText::new(title).size(super::FONT_TITLE).color(t.text));
        ui.add_space(super::SPACE_2);
        ui.label(egui::RichText::new(detail).size(super::FONT_BODY).color(t.text_weak));
        if let Some(action) = action {
            ui.add_space(super::SPACE_4);
            if ui.button(action).clicked() {
                clicked = true;
            }
        }
        ui.add_space(super::SPACE_6);
    });
    clicked
}

/// A primary button: the single main action of a pane, filled with the accent.
pub fn primary_button(ui: &mut Ui, t: &Tokens, text: &str) -> Response {
    let fill = t.accent;
    let text_color = t.accent_text;
    ui.scope(|ui| {
        let v = &mut ui.style_mut().visuals;
        v.widgets.inactive.bg_fill = fill;
        v.widgets.inactive.weak_bg_fill = fill;
        v.widgets.hovered.bg_fill = fill.gamma_multiply(1.15);
        v.widgets.hovered.weak_bg_fill = fill.gamma_multiply(1.15);
        v.widgets.active.bg_fill = fill.gamma_multiply(0.85);
        v.widgets.active.weak_bg_fill = fill.gamma_multiply(0.85);
        for state in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.0, text_color);
        }
        ui.button(egui::RichText::new(text).color(text_color))
    })
    .inner
}

/// A quiet button: the same shape as the primary one, no fill.
pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    ui.button(text)
}

/// The shadow a pane uses, exposed for callers that paint their own rect.
pub fn pane_shadow(t: &Tokens) -> Shadow {
    t.shadow
}
