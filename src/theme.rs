use std::sync::Arc;

use egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};

/// Rack frame and the black gaps around the faceplate.
pub const BG: Color32 = Color32::from_rgb(9, 10, 11);
/// Charcoal textured faceplate, the base colour of the bx_console family.
pub const PANEL_BG: Color32 = Color32::from_rgb(44, 46, 50);
pub const SUBPANEL_BG: Color32 = Color32::from_rgb(34, 36, 40);
pub const PANEL_BORDER: Color32 = Color32::from_rgb(12, 13, 15);
/// Interactive control outlines: at least 3:1 against the panels and the track.
pub const CONTROL_BORDER: Color32 = Color32::from_rgb(120, 124, 132);
pub const TRACK_BG: Color32 = Color32::from_rgb(12, 13, 15);
pub const CONTROL_BG: Color32 = Color32::from_rgb(40, 41, 46);

pub const VU_FACE: Color32 = Color32::from_rgb(30, 31, 35);
pub const VU_FACE_EDGE: Color32 = Color32::from_rgb(66, 69, 76);
pub const VU_INK: Color32 = Color32::from_rgb(232, 232, 228);
pub const VU_RED: Color32 = Color32::from_rgb(255, 84, 70);

/// Red LED: the one saturated colour, used for lit and selected states.
pub const ACCENT: Color32 = Color32::from_rgb(232, 64, 52);

/// Silkscreen ink.
pub const TEXT: Color32 = Color32::from_rgb(236, 236, 232);
pub const TEXT_DIM: Color32 = Color32::from_rgb(190, 191, 190);
/// Secondary text: at least 4.5:1 against PANEL_BG, SUBPANEL_BG and TRACK_BG.
pub const TEXT_MUTED: Color32 = Color32::from_rgb(156, 158, 160);

/// Type scale. Nothing smaller than FS_CAPTION for interactive labels/values.
pub const FS_CAPTION: f32 = 10.5;
pub const FS_LABEL: f32 = 11.5;
pub const FS_VALUE: f32 = 16.0;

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
    v.window_fill = BG;
    v.extreme_bg_color = TRACK_BG;
    v.override_text_color = Some(TEXT);
    v.widgets.noninteractive.bg_fill = PANEL_BG;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, PANEL_BORDER);
    v.widgets.inactive.bg_fill = CONTROL_BG;
    v.widgets.inactive.weak_bg_fill = CONTROL_BG;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, CONTROL_BORDER);
    v.widgets.inactive.corner_radius = CornerRadius::same(4);
    v.widgets.hovered.bg_fill = Color32::from_rgb(54, 56, 62);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(54, 56, 62);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
    v.widgets.hovered.corner_radius = CornerRadius::same(4);
    v.widgets.active.bg_fill = Color32::from_rgb(64, 66, 72);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(64, 66, 72);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.active.corner_radius = CornerRadius::same(4);
    v.selection.stroke = Stroke::new(2.0_f32, TEXT);
    style.visuals = v;
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(FS_CAPTION)),
        (TextStyle::Body, FontId::proportional(FS_LABEL)),
        (TextStyle::Button, font_silk(FS_LABEL + 0.5)),
        (TextStyle::Monospace, FontId::monospace(FS_LABEL)),
        (TextStyle::Heading, font_silk_bold(FS_VALUE)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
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
        for text in [TEXT, TEXT_DIM, TEXT_MUTED] {
            assert!(contrast(text, PANEL_BG) >= 4.5, "{text:?} on panel");
            assert!(contrast(text, SUBPANEL_BG) >= 4.5, "{text:?} on subpanel");
            assert!(contrast(text, TRACK_BG) >= 4.5, "{text:?} on track");
        }
        assert!(
            contrast(CONTROL_BORDER, PANEL_BG) >= 3.0,
            "control border on panel"
        );
        assert!(
            contrast(CONTROL_BORDER, SUBPANEL_BG) >= 3.0,
            "control border on subpanel"
        );
        assert!(
            contrast(CONTROL_BORDER, TRACK_BG) >= 3.0,
            "control border on track"
        );
        assert!(contrast(VU_INK, VU_FACE) >= 4.5, "vu ink on face");
        assert!(contrast(VU_RED, VU_FACE) >= 4.5, "vu red on face");
    }
}
