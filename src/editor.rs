use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use egui::{self, CornerRadius, Margin, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use nice_plug::context::gui::{GuiContext, ParamSetter};
use nice_plug::prelude::{EnumParam, Param};
use nice_plug_egui::{
    create_egui_editor, widgets, EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp,
    RepaintNotifier,
};

use crate::presets::{Preset, PRESETS};
use crate::theme;
use crate::{HarmonicType, SilkParams};

pub const PANEL_W: u32 = 960;
pub const PANEL_H: u32 = 600;
/// Space the slider value box takes beside a bar.
const VALUE_BOX_W: f32 = 64.0;

pub struct SilkEditor {
    params: Arc<SilkParams>,
    peak: Arc<[AtomicU32; 2]>,
    gui_ctx: Option<GuiContext>,
}

pub fn create(
    params: Arc<SilkParams>,
    state: Arc<EguiEditorState>,
    peak: Arc<[AtomicU32; 2]>,
    repaint: RepaintNotifier,
) -> Option<EguiEditor<SilkEditor>> {
    create_egui_editor(
        state,
        repaint,
        EguiNiceSettings::new(),
        SilkEditor {
            params,
            peak,
            gui_ctx: None,
        },
    )
}

impl NiceEguiApp for SilkEditor {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        theme::apply(&egui_ctx);
        self.gui_ctx = Some(gui_ctx);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui_ctx = None;
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        let Some(gui_ctx) = self.gui_ctx.as_ref() else {
            return;
        };
        let setter = gui_ctx.param_setter();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(Margin::same(14)),
            )
            .show(ui, |ui| draw(ui, &self.params, &setter, &self.peak));
    }
}

fn draw(ui: &mut Ui, p: &SilkParams, setter: &ParamSetter, peak: &Arc<[AtomicU32; 2]>) {
    header(ui, p, setter);
    ui.add_space(8.0);
    presets(ui, p, setter);
    ui.add_space(10.0);
    ui.columns(3, |cols| {
        band_card(&mut cols[0], "LOW", "below 200 Hz", p, 0, setter);
        band_card(&mut cols[1], "MID", "200 Hz to 4 kHz", p, 1, setter);
        band_card(&mut cols[2], "HIGH", "above 4 kHz", p, 2, setter);
    });
    ui.add_space(10.0);
    footer(ui, p, setter, peak);
}

fn header(ui: &mut Ui, p: &SilkParams, setter: &ParamSetter) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("SILK")
                .font(theme::font_silk_bold(30.0))
                .color(theme::TEXT),
        );
        ui.label(
            RichText::new("HARMONIC EXCITER")
                .font(theme::font_silk(theme::FS_CAPTION))
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut bypass = p.bypass.value();
            if ui.checkbox(&mut bypass, "Bypass").changed() {
                set(&p.bypass, bypass, setter);
            }
        });
    });
}

fn presets(ui: &mut Ui, p: &SilkParams, setter: &ParamSetter) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("PRESET")
                .font(theme::font_silk(theme::FS_CAPTION))
                .color(theme::TEXT_MUTED),
        );
        for preset in &PRESETS {
            if ui.button(preset.name).clicked() {
                apply_preset(p, setter, preset);
            }
        }
    });
}

fn panel(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(theme::SUBPANEL_BG)
        .stroke(Stroke::new(1.0, theme::PANEL_BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(10))
        .show(ui, add);
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::font_silk(theme::FS_CAPTION))
            .color(theme::TEXT_DIM),
    );
}

fn band_card(
    ui: &mut Ui,
    title: &str,
    range: &str,
    p: &SilkParams,
    band: usize,
    setter: &ParamSetter,
) {
    let (ty, drive, mix) = match band {
        0 => (&p.lo_type, &p.lo_drive, &p.lo_mix),
        1 => (&p.mid_type, &p.mid_drive, &p.mid_mix),
        _ => (&p.hi_type, &p.hi_drive, &p.hi_mix),
    };
    panel(ui, |ui| {
        ui.label(
            RichText::new(title)
                .font(theme::font_silk_bold(20.0))
                .color(theme::TEXT),
        );
        ui.label(
            RichText::new(range)
                .font(theme::font_silk(theme::FS_CAPTION))
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(8.0);
        caption(ui, "CHARACTER");
        type_combo(ui, title, ty, setter);
        ui.add_space(8.0);
        caption(ui, "DRIVE");
        ui.add(
            widgets::ParamSlider::for_param(drive, setter)
                .with_width(ui.available_width() - VALUE_BOX_W),
        );
        ui.add_space(4.0);
        caption(ui, "MIX");
        ui.add(
            widgets::ParamSlider::for_param(mix, setter)
                .with_width(ui.available_width() - VALUE_BOX_W),
        );
    });
}

fn type_combo(ui: &mut Ui, id: &str, param: &EnumParam<HarmonicType>, setter: &ParamSetter) {
    let current = param.value();
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(type_name(current))
        .show_ui(ui, |ui| {
            for v in HarmonicType::ALL {
                if ui.selectable_label(current == v, type_name(v)).clicked() {
                    set(param, v, setter);
                }
            }
        });
}

fn footer(ui: &mut Ui, p: &SilkParams, setter: &ParamSetter, peak: &Arc<[AtomicU32; 2]>) {
    ui.horizontal(|ui| {
        panel(ui, |ui| {
            ui.vertical(|ui| {
                caption(ui, "SMILE");
                ui.add(widgets::ParamSlider::for_param(&p.smile, setter).with_width(200.0));
                caption(ui, "AIR");
                ui.add(widgets::ParamSlider::for_param(&p.air, setter).with_width(200.0));
                caption(ui, "OUTPUT");
                ui.add(widgets::ParamSlider::for_param(&p.output, setter).with_width(200.0));
            });
        });
        ui.add_space(10.0);
        panel(ui, |ui| {
            ui.vertical(|ui| {
                caption(ui, "MIX");
                ui.add(widgets::ParamSlider::for_param(&p.mix, setter).with_width(200.0));
            });
        });
        ui.add_space(10.0);
        meter(ui, peak);
    });
}

fn meter(ui: &mut Ui, peak: &Arc<[AtomicU32; 2]>) {
    let l = f32::from_bits(peak[0].load(Ordering::Relaxed)).clamp(0.0, 2.0);
    let r = f32::from_bits(peak[1].load(Ordering::Relaxed)).clamp(0.0, 2.0);
    let db = 20.0 * l.max(r).max(1e-9).log10();
    let norm = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let text = if db > -60.0 {
        format!("{db:.1} dBFS")
    } else {
        "-inf dBFS".to_string()
    };
    panel(ui, |ui| {
        ui.vertical(|ui| {
            caption(ui, "OUTPUT LEVEL");
            let (rect, _) = ui.allocate_exact_size(Vec2::new(300.0, 28.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(3), theme::VU_FACE);
            painter.rect_stroke(
                rect,
                CornerRadius::same(3),
                Stroke::new(1.0, theme::VU_FACE_EDGE),
                StrokeKind::Inside,
            );
            let bar = egui::Rect::from_min_size(
                rect.min + Vec2::splat(4.0),
                Vec2::new((rect.width() - 8.0) * norm, rect.height() - 8.0),
            );
            let color = if db > -6.0 {
                theme::VU_RED
            } else {
                theme::ACCENT
            };
            painter.rect_filled(bar, CornerRadius::same(2), color);
            ui.label(
                RichText::new(text)
                    .font(theme::font_silk_bold(theme::FS_LABEL))
                    .color(theme::VU_INK),
            );
        });
    });
}

fn apply_preset(p: &SilkParams, setter: &ParamSetter, preset: &Preset) {
    set(&p.lo_type, preset.lo.0, setter);
    set(&p.lo_drive, preset.lo.1, setter);
    set(&p.lo_mix, preset.lo.2, setter);
    set(&p.mid_type, preset.mid.0, setter);
    set(&p.mid_drive, preset.mid.1, setter);
    set(&p.mid_mix, preset.mid.2, setter);
    set(&p.hi_type, preset.hi.0, setter);
    set(&p.hi_drive, preset.hi.1, setter);
    set(&p.hi_mix, preset.hi.2, setter);
    set(&p.smile, preset.smile, setter);
    set(&p.air, preset.air, setter);
}

fn set<P: Param>(param: &P, value: P::Plain, setter: &ParamSetter) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn type_name(t: HarmonicType) -> &'static str {
    match t {
        HarmonicType::Tape => "Tape",
        HarmonicType::Triode => "Triode",
        HarmonicType::DualTriode => "Dual Triode",
        HarmonicType::Tube => "Tube",
        HarmonicType::ClassA => "Class A",
        HarmonicType::Transformer => "Transformer",
        HarmonicType::Diode => "Diode",
        HarmonicType::Transistor => "Transistor",
        HarmonicType::Germanium => "Germanium",
        HarmonicType::Odd => "Odd",
        HarmonicType::SineFold => "Sine Fold",
        HarmonicType::Rail => "Rail",
        HarmonicType::Pentode => "Pentode",
        HarmonicType::Power => "Power",
        HarmonicType::HardClip => "Hard Clip",
        HarmonicType::Fuzz => "Fuzz",
        HarmonicType::Arctan => "Arctan",
        HarmonicType::Varistor => "Varistor",
        HarmonicType::SineAsym => "Sine Asym",
        HarmonicType::Cubic => "Cubic",
        HarmonicType::Quad => "Quad",
        HarmonicType::Log => "Log",
        HarmonicType::Half => "Half",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::prelude::{ParamPtr, PluginApi, PluginState};

    /// Host stand-in: accepts every gesture and does nothing else.
    #[derive(Default)]
    struct StubGui;

    impl GuiContextInner for StubGui {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }
        fn request_restart(&self) {}
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {}
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {
            unimplemented!()
        }
    }

    #[test]
    fn layout_fits_the_window() {
        let p = SilkParams::default();
        let (w, h) = (PANEL_W as f32, PANEL_H as f32);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let gui = StubGui;
        let setter = ParamSetter::new(&gui);
        let peak = Arc::new([AtomicU32::new(0), AtomicU32::new(0)]);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(w, h),
            )),
            ..Default::default()
        };
        let mut content = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(input, |ui| {
            content = egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(theme::BG)
                        .inner_margin(Margin::same(14)),
                )
                .show(ui, |ui| {
                    draw(ui, &p, &setter, &peak);
                    ui.min_rect()
                })
                .inner;
        });
        out.textures_delta.clear();
        assert!(
            content.right() <= w - 14.0 + 0.5 && content.bottom() <= h - 14.0 + 0.5,
            "content {content:?} overflows {w}x{h}"
        );
    }
}
