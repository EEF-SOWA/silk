use egui::{Color32, RichText, Ui};
use nice_plug::context::gui::{GuiContext, ParamSetter};
use nice_plug::prelude::Param;
use nice_plug_egui::{
    create_egui_editor, widgets, EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp,
    RepaintNotifier,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::presets::{Preset, PRESETS};
use crate::{HarmonicType, SilkParams};

pub const PANEL_W: u32 = 860;
pub const PANEL_H: u32 = 500;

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
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(18, 20, 24);
        visuals.window_fill = Color32::from_rgb(24, 27, 32);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(38, 42, 50);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 58, 68);
        visuals.widgets.active.bg_fill = Color32::from_rgb(66, 74, 86);
        egui_ctx.set_visuals(visuals);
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
        let p = self.params.clone();

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(18, 20, 24))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SILK")
                            .size(30.0)
                            .strong()
                            .color(Color32::from_rgb(236, 226, 206)),
                    );
                    ui.label(
                        RichText::new("HARMONIC EXCITER")
                            .size(11.0)
                            .color(Color32::from_rgb(150, 156, 166)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut bypass = p.bypass.value();
                        if ui.checkbox(&mut bypass, "Bypass").changed() {
                            setter.begin_set_parameter(&p.bypass);
                            setter.set_parameter(&p.bypass, bypass);
                            setter.end_set_parameter(&p.bypass);
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("PRESETS")
                            .size(10.0)
                            .color(Color32::from_rgb(140, 146, 156)),
                    );
                    for preset in &PRESETS {
                        if ui.button(preset.name).clicked() {
                            apply_preset(&p, &setter, preset);
                        }
                    }
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(10.0);

                ui.columns(3, |cols| {
                    band_card(
                        &mut cols[0],
                        "LOW",
                        "200 Hz and below",
                        "warm weight",
                        &p,
                        0,
                        &setter,
                    );
                    band_card(
                        &mut cols[1],
                        "MID",
                        "200 Hz to 4 kHz",
                        "presence and body",
                        &p,
                        1,
                        &setter,
                    );
                    band_card(
                        &mut cols[2],
                        "HIGH",
                        "4 kHz and above",
                        "silky air",
                        &p,
                        2,
                        &setter,
                    );
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("TONE")
                                .size(11.0)
                                .color(Color32::from_rgb(150, 156, 166)),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            widgets::ParamSlider::for_param(&p.smile, &setter).with_width(150.0),
                        );
                        ui.add(widgets::ParamSlider::for_param(&p.air, &setter).with_width(150.0));
                        ui.add(
                            widgets::ParamSlider::for_param(&p.output, &setter).with_width(150.0),
                        );
                    });
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("MIX")
                                .size(11.0)
                                .color(Color32::from_rgb(150, 156, 166)),
                        );
                        ui.add_space(4.0);
                        ui.add(widgets::ParamSlider::for_param(&p.mix, &setter).with_width(150.0));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                        meter(ui, &self.peak);
                    });
                });
            });
    }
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

fn band_card(
    ui: &mut Ui,
    title: &str,
    range: &str,
    purpose: &str,
    p: &SilkParams,
    band: usize,
    setter: &ParamSetter,
) {
    egui::Frame::new()
        .fill(Color32::from_rgb(26, 29, 35))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(52, 58, 68)))
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.label(
                RichText::new(title)
                    .size(18.0)
                    .strong()
                    .color(Color32::from_rgb(236, 226, 206)),
            );
            ui.label(
                RichText::new(range)
                    .size(10.0)
                    .color(Color32::from_rgb(140, 146, 156)),
            );
            ui.label(
                RichText::new(purpose)
                    .size(10.0)
                    .color(Color32::from_rgb(200, 150, 96)),
            );
            ui.add_space(8.0);
            match band {
                0 => {
                    type_combo(ui, "Character", &p.lo_type, setter);
                    ui.add(widgets::ParamSlider::for_param(&p.lo_drive, setter));
                    ui.add(widgets::ParamSlider::for_param(&p.lo_mix, setter));
                }
                1 => {
                    type_combo(ui, "Character", &p.mid_type, setter);
                    ui.add(widgets::ParamSlider::for_param(&p.mid_drive, setter));
                    ui.add(widgets::ParamSlider::for_param(&p.mid_mix, setter));
                }
                _ => {
                    type_combo(ui, "Character", &p.hi_type, setter);
                    ui.add(widgets::ParamSlider::for_param(&p.hi_drive, setter));
                    ui.add(widgets::ParamSlider::for_param(&p.hi_mix, setter));
                }
            }
        });
}

fn type_combo(
    ui: &mut Ui,
    label: &str,
    param: &nice_plug::prelude::EnumParam<HarmonicType>,
    setter: &ParamSetter,
) {
    let current = param.value();
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(label)
            .selected_text(type_name(current))
            .show_ui(ui, |ui| {
                for v in HarmonicType::ALL {
                    if ui.selectable_label(current == v, type_name(v)).clicked() {
                        setter.begin_set_parameter(param);
                        setter.set_parameter(param, v);
                        setter.end_set_parameter(param);
                    }
                }
            });
    });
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
    ui.vertical(|ui| {
        ui.label(
            RichText::new("OUTPUT")
                .size(11.0)
                .color(Color32::from_rgb(150, 156, 166)),
        );
        ui.add(egui::ProgressBar::new(norm).desired_width(180.0).text(text));
    });
}
