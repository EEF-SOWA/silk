use std::sync::Arc;

use egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};

/// Mulberry family, darkest to lightest: window, display wells, panels, controls.
pub const BG: Color32 = Color32::from_rgb(20, 14, 19);
pub const WELL: Color32 = Color32::from_rgb(13, 9, 13);
pub const PANEL: Color32 = Color32::from_rgb(44, 32, 42);
pub const CONTROL: Color32 = Color32::from_rgb(58, 43, 55);
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(74, 56, 70);
pub const CONTROL_ACTIVE: Color32 = Color32::from_rgb(88, 67, 83);
/// Interactive control outlines: at least 3:1 against the panels and the wells.
pub const CONTROL_BORDER: Color32 = Color32::from_rgb(146, 124, 140);

/// One light, top left at 45 degrees: raised edges use LIGHT there and SHADE opposite.
pub const LIGHT: Color32 = Color32::from_rgb(92, 72, 88);
pub const SHADE: Color32 = Color32::from_rgb(8, 5, 8);

/// Raw-silk gold: values in use, the lit preset, focus. Never decoration.
pub const ACCENT: Color32 = Color32::from_rgb(240, 180, 112);
pub const CLIP: Color32 = Color32::from_rgb(255, 92, 80);

pub const PEARL: Color32 = Color32::from_rgb(244, 234, 226);
pub const TEXT: Color32 = Color32::from_rgb(240, 232, 228);
/// Secondary text: at least 4.5:1 on every surface.
pub const TEXT_MUTED: Color32 = Color32::from_rgb(186, 168, 178);

/// Type scale. Nothing smaller than FS_CAPTION.
pub const FS_CAPTION: f32 = 11.5;
pub const FS_LABEL: f32 = 13.0;
pub const FS_VALUE: f32 = 16.0;
pub const FS_TITLE: f32 = 24.0;

pub const S4: f32 = 4.0;
pub const S8: f32 = 8.0;
pub const S12: f32 = 12.0;
pub const S16: f32 = 16.0;
pub const S24: f32 = 24.0;
/// Smallest click target.
pub const HIT: f32 = 32.0;

pub const R_CONTROL: u8 = 4;
pub const R_PANEL: u8 = 8;

pub fn font_silk(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("silk".into()))
}

pub fn font_silk_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("silk_bold".into()))
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        (
            "inter",
            &include_bytes!("../assets/fonts/Inter-Medium.ttf")[..],
        ),
        (
            "jbmono",
            &include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf")[..],
        ),
        (
            "silk",
            &include_bytes!("../assets/fonts/BarlowCondensed-SemiBold.ttf")[..],
        ),
        (
            "silk_bold",
            &include_bytes!("../assets/fonts/BarlowCondensed-Bold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jbmono".to_owned());
    fonts.families.insert(
        FontFamily::Name("silk".into()),
        vec!["silk".to_owned(), "inter".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("silk_bold".into()),
        vec!["silk_bold".to_owned(), "silk".to_owned()],
    );
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut style = (*ctx.global_style()).clone();
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0_f32, CONTROL_BORDER);
    v.extreme_bg_color = WELL;
    v.override_text_color = Some(TEXT);
    for (w, fill, edge) in [
        (&mut v.widgets.inactive, CONTROL, CONTROL_BORDER),
        (&mut v.widgets.hovered, CONTROL_HOVER, PEARL),
        (&mut v.widgets.active, CONTROL_ACTIVE, ACCENT),
        (&mut v.widgets.open, CONTROL_ACTIVE, ACCENT),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, edge);
        w.corner_radius = CornerRadius::same(R_CONTROL);
        w.expansion = 0.0;
    }
    v.selection.bg_fill = CONTROL_ACTIVE;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals = v;
    style.text_styles = [
        (TextStyle::Small, font_silk(FS_CAPTION)),
        (TextStyle::Body, font_silk(FS_LABEL)),
        (TextStyle::Button, font_silk(FS_LABEL)),
        (TextStyle::Monospace, FontId::monospace(FS_LABEL)),
        (TextStyle::Heading, font_silk_bold(FS_TITLE)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(S8, S4);
    style.spacing.button_padding = egui::vec2(S8, S4);
    style.spacing.interact_size.y = HIT;
    ctx.set_global_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lin(c: u8) -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }

    fn lum(c: Color32) -> f64 {
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// The rubric's hard gates: 4.5:1 text, 3:1 control edges.
    #[test]
    fn palette_meets_contrast_gates() {
        for surface in [BG, WELL, PANEL, CONTROL] {
            for text in [TEXT, TEXT_MUTED, ACCENT] {
                assert!(contrast(text, surface) >= 4.5, "{text:?} on {surface:?}");
            }
        }
        for surface in [BG, WELL, PANEL] {
            assert!(
                contrast(CONTROL_BORDER, surface) >= 3.0,
                "border on {surface:?}"
            );
        }
        assert!(contrast(WELL, ACCENT) >= 4.5, "ink on a lit button");
        assert!(contrast(CLIP, WELL) >= 4.5, "clip on well");
        assert!(contrast(WELL, CLIP) >= 4.5, "ink on a lit clip lamp");
    }
}
