//! Visual tokens and the egui style built from them.
//!
//! One place decides how the app looks; pages only use tokens. Everything is
//! in logical pixels, so 125% / 150% / 200% scaling comes from egui's
//! `pixels_per_point` and nothing here has to know about it — except the
//! hairline, which is snapped to a whole physical pixel so it stays 1px.

pub mod glass;

use egui::{Color32, CornerRadius, FontDefinitions, FontFamily, FontId, Shadow, Stroke, TextStyle, Visuals};

/// The spacing ladder. `space.1/2/3/4/6` in the design notes.
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;

pub const RADIUS_WINDOW: u8 = 12;
pub const RADIUS_PANE: u8 = 14;
pub const RADIUS_CONTROL: u8 = 8;

pub const FONT_SMALL: f32 = 12.0;
pub const FONT_BODY: f32 = 13.0;
pub const FONT_TITLE: f32 = 15.0;
pub const FONT_BIG: f32 = 20.0;

/// Semantic status colours. Fixed: they mean the same thing in both themes.
pub const STATUS_OK: Color32 = Color32::from_rgb(0x3F, 0xB9, 0x50);
pub const STATUS_WARN: Color32 = Color32::from_rgb(0xD2, 0x99, 0x22);
pub const STATUS_ERR: Color32 = Color32::from_rgb(0xF8, 0x51, 0x49);
pub const STATUS_IDLE: Color32 = Color32::from_rgb(0x8B, 0x94, 0x9E);

#[derive(Debug, Clone)]
pub struct Tokens {
    pub dark: bool,
    /// False when the window is opaque (transparency effects off, high
    /// contrast, or Acrylic unavailable): panes then use a solid fill.
    pub vibrancy: bool,
    pub hairline: Stroke,
    pub pane_fill: Color32,
    /// Near-opaque fill for floating layers (modals, palette, toasts) sitting
    /// above page content: a translucent modal lets text bleed through.
    pub modal_fill: Color32,
    pub card_fill: Color32,
    pub control_fill: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub shadow: Shadow,
    pub backdrop: Color32,
}

impl Tokens {
    pub fn new(dark: bool, accent: Color32, vibrancy: bool) -> Self {
        let (text, text_weak) = if dark {
            (Color32::from_rgb(0xF0, 0xF3, 0xF6), Color32::from_rgb(0x9A, 0xA4, 0xAF))
        } else {
            (Color32::from_rgb(0x1C, 0x1F, 0x24), Color32::from_rgb(0x5C, 0x66, 0x72))
        };

        let hairline_color = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 36) // 0.14
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 20) // 0.08
        };

        let pane_fill = match (dark, vibrancy) {
            (true, true) => Color32::from_rgba_unmultiplied(255, 255, 255, 15), // 0.06
            (false, true) => Color32::from_rgba_unmultiplied(255, 255, 255, 140), // 0.55
            (true, false) => Color32::from_rgb(0x1B, 0x1E, 0x24),
            (false, false) => Color32::from_rgb(0xF7, 0xF8, 0xFA),
        };

        let card_fill = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 10)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 120)
        };

        let control_fill = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 14)
        };
        let control_hover = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 30)
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 24)
        };
        let control_active = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 44)
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 34)
        };

        // The window itself: fully transparent when the system blurs behind it,
        // otherwise a solid backdrop so text never sits on the desktop.
        let backdrop = if vibrancy {
            Color32::TRANSPARENT
        } else if dark {
            Color32::from_rgb(0x14, 0x16, 0x1A)
        } else {
            Color32::from_rgb(0xEC, 0xEE, 0xF1)
        };

        Self {
            dark,
            vibrancy,
            hairline: Stroke::new(1.0, hairline_color),
            pane_fill,
            modal_fill: if dark {
                Color32::from_rgba_unmultiplied(0x23, 0x26, 0x2D, 250)
            } else {
                Color32::from_rgba_unmultiplied(0xF9, 0xFA, 0xFC, 250)
            },
            card_fill,
            control_fill,
            control_hover,
            control_active,
            text,
            text_weak,
            accent,
            accent_text: readable_on(accent),
            shadow: Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 84 } else { 46 }),
            },
            backdrop,
        }
    }

    /// A hairline that is exactly one physical pixel at any scale factor.
    pub fn hairline_px(&self, ctx: &egui::Context) -> Stroke {
        let ppp = ctx.pixels_per_point().max(0.1);
        Stroke::new((1.0 / ppp).max(0.5), self.hairline.color)
    }
}

/// Black or white, whichever reads better on `bg`.
pub fn readable_on(bg: Color32) -> Color32 {
    let luma = 0.2126 * bg.r() as f32 + 0.7152 * bg.g() as f32 + 0.0722 * bg.b() as f32;
    if luma > 140.0 {
        Color32::from_rgb(0x10, 0x12, 0x16)
    } else {
        Color32::from_rgb(0xFF, 0xFF, 0xFF)
    }
}

/// The user's Windows accent colour, or a calm blue when it cannot be read.
///
/// `HKCU\Software\Microsoft\Windows\DWM\AccentColor` is stored as ABGR.
pub fn system_accent() -> Color32 {
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\DWM") {
            if let Ok(abgr) = key.get_value::<u32, _>("AccentColor") {
                let r = (abgr & 0xFF) as u8;
                let g = ((abgr >> 8) & 0xFF) as u8;
                let b = ((abgr >> 16) & 0xFF) as u8;
                // A near-black or near-white accent is unusable as a highlight.
                let luma = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
                if luma > 24.0 && luma < 235.0 {
                    return Color32::from_rgb(r, g, b);
                }
            }
        }
    }
    Color32::from_rgb(0x3B, 0x82, 0xF6)
}

/// Whether the system asks for dark mode. Falls back to dark, which is what
/// this app is designed around.
pub fn system_is_dark() -> bool {
    match dark_light::detect() {
        Ok(dark_light::Mode::Light) => false,
        _ => true,
    }
}

/// Installs the fonts: Segoe UI for Latin, Microsoft YaHei as the CJK
/// fallback. egui's built-in fonts have no CJK glyphs, so without this every
/// Chinese label would render as tofu.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    // A variable Segoe UI would need axis tweaks; the static face is enough
    // and is present on every Windows 10/11 install.
    if let Some(bytes) = read_font(&["segoeui.ttf"]) {
        fonts
            .font_data
            .insert("segoe".to_owned(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        proportional.insert(0, "segoe".to_owned());
    }
    for (name, file) in [("msyh", "msyh.ttc"), ("msyh", "msyh.ttf")] {
        if fonts.font_data.contains_key(name) {
            break;
        }
        if let Some(bytes) = read_font(&[file]) {
            fonts
                .font_data
                .insert(name.to_owned(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            proportional.push(name.to_owned());
            monospace.push(name.to_owned());
            break;
        }
    }

    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts.families.insert(FontFamily::Monospace, monospace);
    ctx.set_fonts(fonts);
}

fn read_font(names: &[&str]) -> Option<Vec<u8>> {
    let dir = std::path::PathBuf::from(r"C:\Windows\Fonts");
    for name in names {
        let path = dir.join(name);
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

/// Applies the tokens to egui's own style so built-in widgets match the panes.
///
/// `all_styles_mut` writes both the dark and the light style, so a system
/// theme switch mid-session does not snap back to egui's defaults.
pub fn apply_style(ctx: &egui::Context, t: &Tokens) {
    ctx.set_theme(if t.dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });

    ctx.all_styles_mut(|style| {
        style.visuals = if t.dark { Visuals::dark() } else { Visuals::light() };
        let v = &mut style.visuals;
        v.override_text_color = Some(t.text);
        v.weak_text_color = Some(t.text_weak);
        v.hyperlink_color = t.accent;
        v.selection.bg_fill = t.accent.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, t.accent);
        v.window_fill = t.backdrop;
        v.panel_fill = t.backdrop;
        v.extreme_bg_color = if t.dark {
            Color32::from_rgb(0x0E, 0x10, 0x13)
        } else {
            Color32::from_rgb(0xFF, 0xFF, 0xFF)
        };
        v.faint_bg_color = t.card_fill;
        v.window_corner_radius = CornerRadius::same(RADIUS_WINDOW);
        v.window_stroke = t.hairline;
        v.window_shadow = t.shadow;
        v.button_frame = true;

        // The five widget states, in the order egui exposes them.
        for (visuals, fill) in [
            (&mut v.widgets.inactive, t.control_fill),
            (&mut v.widgets.hovered, t.control_hover),
            (&mut v.widgets.active, t.control_active),
            (&mut v.widgets.open, t.control_hover),
        ] {
            visuals.bg_fill = fill;
            visuals.weak_bg_fill = fill;
            visuals.bg_stroke = t.hairline;
            visuals.corner_radius = CornerRadius::same(RADIUS_CONTROL);
            visuals.fg_stroke = Stroke::new(1.0, t.text);
            visuals.expansion = 0.0;
        }
        v.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
        v.widgets.noninteractive.bg_stroke = t.hairline;
        v.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, t.text);

        style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_2);
        style.spacing.button_padding = egui::vec2(SPACE_3, SPACE_2 - 2.0);
        style.spacing.window_margin = egui::Margin::same(SPACE_4 as i8);
        style.spacing.menu_margin = egui::Margin::same(SPACE_2 as i8);
        style.spacing.interact_size = egui::vec2(0.0, 26.0);
        style.spacing.indent = SPACE_4;

        style.text_styles = [
            (TextStyle::Small, FontId::proportional(FONT_SMALL)),
            (TextStyle::Body, FontId::proportional(FONT_BODY)),
            (TextStyle::Button, FontId::proportional(FONT_BODY)),
            (TextStyle::Heading, FontId::proportional(FONT_TITLE)),
            (TextStyle::Monospace, FontId::monospace(FONT_SMALL)),
        ]
        .into_iter()
        .collect();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_text_is_readable_on_both_ends() {
        assert_eq!(readable_on(Color32::WHITE), Color32::from_rgb(0x10, 0x12, 0x16));
        assert_eq!(readable_on(Color32::BLACK), Color32::from_rgb(0xFF, 0xFF, 0xFF));
    }

    #[test]
    fn tokens_differ_between_themes() {
        let dark = Tokens::new(true, Color32::BLUE, true);
        let light = Tokens::new(false, Color32::BLUE, true);
        assert_ne!(dark.pane_fill, light.pane_fill);
        assert_ne!(dark.text, light.text);
        assert_ne!(dark.hairline.color, light.hairline.color);
    }

    #[test]
    fn opaque_mode_has_a_solid_backdrop() {
        let glass = Tokens::new(true, Color32::BLUE, true);
        let solid = Tokens::new(true, Color32::BLUE, false);
        assert_eq!(glass.backdrop, Color32::TRANSPARENT);
        assert_ne!(solid.backdrop, Color32::TRANSPARENT);
        assert_eq!(solid.backdrop.a(), 255, "an opaque window must not show the desktop through");
    }

    #[test]
    fn hairline_is_one_physical_pixel() {
        let t = Tokens::new(true, Color32::BLUE, true);
        let ctx = egui::Context::default();
        // 100% -> 1.0 logical; 200% -> 0.5 logical, which is still 1 physical px.
        assert!((t.hairline_px(&ctx).width - 1.0).abs() < 1e-6);
    }

    #[test]
    fn status_colours_are_the_documented_ones() {
        assert_eq!(STATUS_OK, Color32::from_rgb(0x3F, 0xB9, 0x50));
        assert_eq!(STATUS_WARN, Color32::from_rgb(0xD2, 0x99, 0x22));
        assert_eq!(STATUS_ERR, Color32::from_rgb(0xF8, 0x51, 0x49));
        assert_eq!(STATUS_IDLE, Color32::from_rgb(0x8B, 0x94, 0x9E));
    }
}
