use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use egui::epaint::Mesh;
use egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, EventFilter, Key, Layout, Painter,
    Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
    WidgetInfo,
};
use nice_plug::context::gui::{GuiContext, ParamSetter};
use nice_plug::prelude::{EnumParam, FloatParam, Param};
use nice_plug_egui::{
    create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp,
    RepaintNotifier,
};

use crate::dsp::preview_cycle;
use crate::presets::{Preset, PRESETS};
use crate::theme::{self, HIT, R_CONTROL, R_PANEL, S12, S16, S24, S4, S8};
use crate::{HarmonicType, SilkParams};

pub const PANEL_W: u32 = 960;
pub const PANEL_H: u32 = 600;

const KNOB_HERO: f32 = 80.0;
const KNOB_STANDARD: f32 = 56.0;
const KNOB_UTILITY: f32 = 48.0;
const KNOB_LABEL_H: f32 = 16.0;
const KNOB_VALUE_H: f32 = 24.0;

/// Pointer travel for a full turn, in points.
const DRAG_RANGE: f32 = 200.0;
const KEY_STEP: f32 = 0.01;
const FINE: f32 = 0.1;

const BANDS: [(&str, &str); 3] = [
    ("LOW", "below 200 Hz"),
    ("MID", "200 Hz to 4 kHz"),
    ("HIGH", "above 4 kHz"),
];

pub struct SilkEditor {
    params: Arc<SilkParams>,
    peak: Arc<[AtomicU32; 2]>,
    meter: Meter,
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
            meter: Meter::default(),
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
        // Drop the peaks that piled up while the window was closed.
        take_peaks(&self.peak);
        self.meter = Meter::default();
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
        let dt = ui.input(|i| i.stable_dt);
        self.meter.update(take_peaks(&self.peak), dt);
        if self.meter.moving() {
            ui.ctx().request_repaint();
        }
        draw(ui, &self.params, &setter, &mut self.meter);
    }
}

fn take_peaks(peak: &[AtomicU32; 2]) -> [f32; 2] {
    [0, 1].map(|ch| f32::from_bits(peak[ch].swap(0, Ordering::Relaxed)))
}

/// Peak meter ballistics, in dBFS.
struct Meter {
    level: [f32; 2],
    hold: [f32; 2],
    hold_age: [f32; 2],
    clipped: bool,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            level: [Self::FLOOR; 2],
            hold: [Self::FLOOR; 2],
            hold_age: [0.0; 2],
            clipped: false,
        }
    }
}

impl Meter {
    const FLOOR: f32 = -60.0;
    const TOP: f32 = 6.0;
    const FALL_DB_PER_S: f32 = 24.0;
    const HOLD_S: f32 = 1.5;

    fn update(&mut self, peaks: [f32; 2], dt: f32) {
        let fall = Self::FALL_DB_PER_S * dt;
        for (ch, peak) in peaks.into_iter().enumerate() {
            let db = (20.0 * peak.max(1e-9).log10()).clamp(Self::FLOOR, Self::TOP);
            self.level[ch] = db.max(self.level[ch] - fall);
            if db >= self.hold[ch] {
                self.hold[ch] = db;
                self.hold_age[ch] = 0.0;
            } else {
                self.hold_age[ch] += dt;
                if self.hold_age[ch] > Self::HOLD_S {
                    self.hold[ch] = self.level[ch].max(self.hold[ch] - fall);
                }
            }
            self.clipped |= peak >= 1.0;
        }
    }

    fn moving(&self) -> bool {
        self.hold.iter().any(|&h| h > Self::FLOOR)
    }

    fn norm(db: f32) -> f32 {
        ((db - Self::FLOOR) / (Self::TOP - Self::FLOOR)).clamp(0.0, 1.0)
    }
}

/// Every region of the window, so the fit can be tested without drawing.
struct Regions {
    header: Rect,
    hero: Rect,
    display: Rect,
    bands: [Rect; 3],
    tone: Rect,
    output: Rect,
    meter: Rect,
}

impl Regions {
    fn new(window: Rect) -> Self {
        let body = window.shrink(S16);
        let (header, rest) = body.split_top_bottom_at_y(body.top() + HIT);
        let (hero, strip) = rest.split_top_bottom_at_y(rest.bottom() - 120.0);
        let hero = hero
            .with_min_y(hero.top() + S12)
            .with_max_y(hero.bottom() - S12);
        let inner = hero.shrink(S16);
        let controls_h = HIT + S12 + KNOB_LABEL_H + S4 + KNOB_HERO + S4 + KNOB_VALUE_H;
        let (display, controls) = inner.split_top_bottom_at_y(inner.bottom() - controls_h);
        let col = inner.width() / 3.0;
        let bands = [0.0, 1.0, 2.0].map(|i| {
            let left = controls.left() + col * i;
            Rect::from_x_y_ranges(left..=left + col, controls.y_range()).shrink2(vec2(S12, 0.0))
        });
        let (tone, rest) = strip.split_left_right_at_x(strip.left() + 224.0);
        let rest = rest.with_min_x(rest.left() + S12);
        let (output, rest) = rest.split_left_right_at_x(rest.left() + 224.0);
        Self {
            header,
            hero,
            display: display.with_max_y(display.bottom() - S12),
            bands,
            tone,
            output,
            meter: rest.with_min_x(rest.left() + S12),
        }
    }
}

fn draw(ui: &mut Ui, p: &SilkParams, setter: &ParamSetter, meter: &mut Meter) {
    let window = ui.ctx().content_rect();
    let r = Regions::new(window);
    let bypass = p.bypass.value();
    ui.painter().rect_filled(window, 0.0, theme::BG);
    for panel in [r.hero, r.tone, r.output, r.meter] {
        raised_panel(ui.painter(), panel);
    }

    header(ui, r.header, p, setter);
    threads(ui.painter(), r.display, p);
    ui.scope(|ui| {
        if bypass {
            ui.set_opacity(0.5);
        }
        for (band, rect) in r.bands.into_iter().enumerate() {
            band_controls(ui, rect, band, p, setter);
        }
        knob_pair(ui, r.tone, ("SMILE", &p.smile), ("AIR", &p.air), setter);
        knob_pair(
            ui,
            r.output,
            ("MASTER MIX", &p.mix),
            ("OUTPUT", &p.output),
            setter,
        );
    });
    output_meter(ui, r.meter.shrink2(vec2(S16, S12)), meter);
}

fn header(ui: &mut Ui, rect: Rect, p: &SilkParams, setter: &ParamSetter) {
    let title = ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        "SILK",
        theme::font_silk_bold(theme::FS_TITLE),
        theme::PEARL,
    );
    ui.painter().text(
        pos2(title.right() + S12, rect.center().y),
        Align2::LEFT_CENTER,
        "THREE-BAND EXCITER",
        theme::font_silk(theme::FS_LABEL),
        theme::TEXT_MUTED,
    );
    let row = UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::right_to_left(Align::Center));
    ui.scope_builder(row, |ui| {
        let on = p.bypass.value();
        if lit_button(ui, "BYPASS", on, 72.0)
            .on_hover_text("Pass the input through, delayed to match")
            .clicked()
        {
            set(&p.bypass, !on, setter);
        }
        ui.add_space(S16);
        for preset in PRESETS.iter().rev() {
            if lit_button(ui, preset.name, preset_matches(p, preset), 80.0).clicked() {
                apply_preset(p, setter, preset);
            }
        }
        ui.add_space(S4);
        ui.label(RichText::new("PRESET").color(theme::TEXT_MUTED));
    });
}

fn lit_button(ui: &mut Ui, text: &str, lit: bool, width: f32) -> Response {
    let text = RichText::new(text);
    let button = if lit {
        egui::Button::new(text.color(theme::WELL)).fill(theme::ACCENT)
    } else {
        egui::Button::new(text)
    };
    ui.add_sized([width, HIT], button.selected(false))
}

/// The signature display: a sine at eight levels, woven through each band's real curve.
fn threads(painter: &Painter, rect: Rect, p: &SilkParams) {
    const POINTS: usize = 96;
    const LEVELS: usize = 8;
    sunken_well(painter, rect);
    let painter = painter.with_clip_rect(rect.shrink(1.0));
    let col = rect.width() / 3.0;
    let half = rect.height() / 2.0 - S24 - S12;
    let mid = rect.center().y;
    let on = if p.bypass.value() { 0.0 } else { p.mix.value() };
    let bands = [
        (&p.lo_type, &p.lo_drive, &p.lo_mix),
        (&p.mid_type, &p.mid_drive, &p.mid_mix),
        (&p.hi_type, &p.hi_drive, &p.hi_mix),
    ];
    let mut cycle = [0.0f32; POINTS];
    for (band, (ty, drive, mix)) in bands.into_iter().enumerate() {
        let left = rect.left() + col * band as f32;
        // Shorter waves for higher bands: one, two and four cycles.
        let cycles = 1 << band;
        let n = POINTS * cycles;
        let line = |y: &[f32; POINTS]| -> Vec<Pos2> {
            (0..=n)
                .map(|i| {
                    let x = left + col * i as f32 / n as f32;
                    pos2(x, mid - half * y[i % POINTS].clamp(-1.3, 1.3))
                })
                .collect()
        };
        for level in 1..=LEVELS {
            let t = level as f32 / LEVELS as f32;
            preview_cycle(ty.value(), drive.value(), mix.value() * on, t, &mut cycle);
            let color = if p.bypass.value() {
                theme::TEXT_MUTED.gamma_multiply(0.25 + 0.35 * t)
            } else {
                theme::PEARL.gamma_multiply(0.2 + 0.8 * t * t)
            };
            painter.add(Shape::line(line(&cycle), Stroke::new(1.25_f32, color)));
        }
        // The loudest thread before the curve, so a gentle setting still shows what it changed.
        preview_cycle(ty.value(), 0.0, 0.0, 1.0, &mut cycle);
        painter.extend(Shape::dashed_line(
            &line(&cycle),
            Stroke::new(1.0_f32, theme::TEXT_MUTED.gamma_multiply(0.7)),
            2.0,
            4.0,
        ));
        if band > 0 {
            painter.vline(left, rect.y_range(), Stroke::new(1.0_f32, theme::PANEL));
        }
        painter.text(
            pos2(left + S12, rect.top() + S8),
            Align2::LEFT_TOP,
            BANDS[band].1,
            theme::font_silk(theme::FS_LABEL),
            theme::TEXT_MUTED,
        );
    }
    painter.text(
        rect.right_bottom() - vec2(S12, S8),
        Align2::RIGHT_BOTTOM,
        "Sine at 8 levels through each band. Dashed: dry",
        theme::font_silk(theme::FS_CAPTION),
        theme::TEXT_MUTED,
    );
}

fn band_controls(ui: &mut Ui, rect: Rect, band: usize, p: &SilkParams, setter: &ParamSetter) {
    let (ty, drive, mix) = match band {
        0 => (&p.lo_type, &p.lo_drive, &p.lo_mix),
        1 => (&p.mid_type, &p.mid_drive, &p.mid_mix),
        _ => (&p.hi_type, &p.hi_drive, &p.hi_mix),
    };
    let (row, knobs) = rect.split_top_bottom_at_y(rect.top() + HIT);
    ui.painter().text(
        row.left_center(),
        Align2::LEFT_CENTER,
        BANDS[band].0,
        theme::font_silk_bold(theme::FS_TITLE),
        theme::TEXT,
    );
    let combo = UiBuilder::new()
        .max_rect(row.with_min_x(row.right() - 176.0))
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(combo, |ui| type_combo(ui, BANDS[band].0, ty, setter));
    let y = knobs.bottom();
    let x = |t: f32| knobs.left() + knobs.width() * t;
    knob(ui, pos2(x(0.3), y), KNOB_HERO, "DRIVE", drive, setter);
    knob(ui, pos2(x(0.76), y), KNOB_STANDARD, "MIX", mix, setter);
}

fn type_combo(ui: &mut Ui, id: &str, param: &EnumParam<HarmonicType>, setter: &ParamSetter) {
    let current = param.value();
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .height(256.0)
        .selected_text(type_name(current))
        .show_ui(ui, |ui| {
            for v in HarmonicType::ALL {
                if ui.selectable_label(current == v, type_name(v)).clicked() {
                    set(param, v, setter);
                }
            }
        })
        .response
        .on_hover_text("Harmonic character");
}

fn knob_pair(
    ui: &mut Ui,
    rect: Rect,
    left: (&str, &FloatParam),
    right: (&str, &FloatParam),
    setter: &ParamSetter,
) {
    let y = rect.bottom() - S12;
    for ((label, param), t) in [(left, 0.27), (right, 0.73)] {
        let x = rect.left() + rect.width() * t;
        knob(ui, pos2(x, y), KNOB_UTILITY, label, param, setter);
    }
}

/// Knob with its label above and an editable value below. `bottom` is the bottom centre.
fn knob(
    ui: &mut Ui,
    bottom: Pos2,
    size: f32,
    label: &str,
    param: &FloatParam,
    setter: &ParamSetter,
) {
    let value_rect = Rect::from_min_max(bottom - vec2(HIT, KNOB_VALUE_H), bottom + vec2(HIT, 0.0));
    let center = pos2(bottom.x, value_rect.top() - S4 - size / 2.0);
    let rect = Rect::from_center_size(center, vec2(size, size));
    ui.painter().text(
        pos2(center.x, rect.top() - S4),
        Align2::CENTER_BOTTOM,
        label,
        theme::font_silk(theme::FS_LABEL),
        theme::TEXT_MUTED,
    );
    let id = ui.scope_id().with(param.name());
    let r = ui
        .interact(rect, id, Sense::click_and_drag())
        .on_hover_text("Drag up or down. Shift: fine. Double-click: reset");
    r.widget_info(|| WidgetInfo::slider(true, param.value().into(), param.name()));
    knob_input(ui, &r, param, setter);
    paint_knob(
        ui,
        &r,
        param.unmodulated_normalized_value(),
        param.modulated_normalized_value(),
        param.preview_normalized(0.0),
    );
    value_field(ui, value_rect, id.with("text"), param, setter);
}

fn knob_input(ui: &Ui, r: &Response, param: &FloatParam, setter: &ParamSetter) {
    let shift = ui.input(|i| i.modifiers.shift);
    if r.clicked() {
        r.request_focus();
    }
    if r.drag_started() {
        setter.begin_set_parameter(param);
        let start = param.unmodulated_normalized_value();
        ui.data_mut(|d| d.insert_temp(r.id, start));
    }
    if r.dragged() {
        // Keeps the unsnapped position, so slow drags still cross the parameter's steps.
        let at: f32 = ui
            .data(|d| d.get_temp(r.id))
            .unwrap_or_else(|| param.unmodulated_normalized_value());
        let at = drag_value(at, r.drag_delta().y, shift);
        ui.data_mut(|d| d.insert_temp(r.id, at));
        setter.set_parameter_normalized(param, at);
    }
    if r.drag_stopped() {
        setter.end_set_parameter(param);
    }
    if r.double_clicked() || (r.clicked() && ui.input(|i| i.modifiers.command)) {
        set(param, param.default_plain_value(), setter);
    }
    if r.gained_focus() {
        // The arrow-key lock below only takes hold one frame after focus arrives.
        ui.ctx().request_repaint();
    }
    if r.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                r.id,
                EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        let steps = ui.input(|i| {
            let n = |k| i.num_presses(k) as f32;
            n(Key::ArrowUp) + n(Key::ArrowRight) - n(Key::ArrowDown) - n(Key::ArrowLeft)
        });
        if steps != 0.0 {
            let now = param.unmodulated_normalized_value();
            // Half a step is the smallest move that still crosses a 0.1 dB step everywhere.
            let step = KEY_STEP * if shift { 0.5 } else { 1.0 };
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, (now + steps * step).clamp(0.0, 1.0));
            setter.end_set_parameter(param);
        }
    }
}

fn drag_value(from: f32, delta_y: f32, fine: bool) -> f32 {
    let scale = if fine { FINE } else { 1.0 };
    (from - delta_y * scale / DRAG_RANGE).clamp(0.0, 1.0)
}

/// Angle of a normalized value on the 270 degree sweep, clockwise from straight up.
fn knob_angle(norm: f32) -> f32 {
    (norm.clamp(0.0, 1.0) - 0.5) * 1.5 * std::f32::consts::PI
}

fn paint_knob(ui: &Ui, r: &Response, value: f32, modulated: f32, zero: f32) {
    let painter = ui.painter();
    let c = r.rect.center();
    let radius = r.rect.width() / 2.0;
    let on_circle = |a: f32, rad: f32| c + vec2(a.sin(), -a.cos()) * rad;
    let arc = |from: f32, to: f32, stroke: Stroke| {
        let (a, b) = (knob_angle(from), knob_angle(to));
        let pts = (0..=48).map(|i| on_circle(a + (b - a) * i as f32 / 48.0, radius - 1.5));
        painter.add(Shape::line(pts.collect(), stroke));
    };
    arc(0.0, 1.0, Stroke::new(3.0_f32, theme::WELL));
    if (modulated - zero).abs() > 1e-3 {
        arc(zero, modulated, Stroke::new(3.0_f32, theme::ACCENT));
    }

    let cap = if r.dragged() {
        theme::CONTROL_ACTIVE
    } else if r.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL
    };
    let skirt = radius - S8;
    painter.circle_filled(c + vec2(2.0, 2.0), skirt, theme::SHADE.gamma_multiply(0.6));
    lit_disc(painter, c, skirt, theme::LIGHT, theme::SHADE);
    lit_disc(
        painter,
        c,
        skirt - 2.0,
        cap.lerp_to_gamma(theme::LIGHT, 0.5),
        cap,
    );
    let edge = if r.has_focus() {
        theme::ACCENT
    } else if r.hovered() || r.dragged() {
        theme::PEARL
    } else {
        theme::CONTROL_BORDER
    };
    painter.circle_stroke(c, skirt, Stroke::new(1.0_f32, edge));
    let a = knob_angle(value);
    painter.line_segment(
        [on_circle(a, skirt * 0.45), on_circle(a, skirt - S4)],
        Stroke::new(2.5_f32, theme::PEARL),
    );
}

/// Disc shaded from the top left (`light`) to the bottom right (`dark`).
fn lit_disc(painter: &Painter, c: Pos2, radius: f32, light: Color32, dark: Color32) {
    const N: u32 = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, light.lerp_to_gamma(dark, 0.5));
    for i in 0..N {
        let a = std::f32::consts::TAU * i as f32 / N as f32;
        let dir = vec2(a.cos(), a.sin());
        let t = 0.5 + 0.5 * dir.dot(vec2(1.0, 1.0).normalized());
        mesh.colored_vertex(c + dir * radius, light.lerp_to_gamma(dark, t));
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    painter.add(mesh);
}

fn raised_panel(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same(R_PANEL);
    painter.rect_filled(rect.translate(vec2(2.0, 2.0)), radius, theme::SHADE);
    painter.rect_filled(rect, radius, theme::LIGHT);
    painter.rect_filled(
        Rect::from_min_max(rect.min + vec2(1.0, 1.0), rect.max),
        radius,
        theme::PANEL,
    );
}

fn sunken_well(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same(R_CONTROL);
    painter.rect_filled(rect, radius, theme::LIGHT);
    painter.rect_filled(
        Rect::from_min_max(rect.min, rect.max - vec2(1.0, 1.0)),
        radius,
        theme::WELL,
    );
}

/// Value readout. A click turns it into a text field: Enter applies, Escape cancels.
fn value_field(ui: &mut Ui, rect: Rect, id: egui::Id, param: &FloatParam, setter: &ParamSetter) {
    let font = theme::font_silk_bold(theme::FS_VALUE);
    let Some(mut text) = ui.data(|d| d.get_temp::<String>(id)) else {
        let r = ui
            .interact(rect, id.with("label"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::Text)
            .on_hover_text("Click to type a value");
        if r.hovered() || r.has_focus() {
            sunken_well(ui.painter(), rect);
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            param.to_string(),
            font,
            theme::TEXT,
        );
        if r.clicked() {
            ui.data_mut(|d| d.insert_temp(id, param.to_string()));
            ui.memory_mut(|m| m.request_focus(id));
        }
        return;
    };
    let r = ui.put(
        rect,
        TextEdit::singleline(&mut text)
            .id(id)
            .font(font)
            .margin(vec2(S4, 0.0))
            .align(Align2::CENTER_CENTER),
    );
    if !r.lost_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
        return;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    if ui.input(|i| i.key_pressed(Key::Enter)) {
        if let Some(v) = typed_value(param, &text) {
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, v);
            setter.end_set_parameter(param);
        }
    }
}

fn typed_value(param: &FloatParam, text: &str) -> Option<f32> {
    param
        .string_to_normalized_value(text)
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 1.0))
}

fn output_meter(ui: &mut Ui, rect: Rect, meter: &mut Meter) {
    let painter = ui.painter().clone();
    let caption = theme::font_silk(theme::FS_LABEL);
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), HIT));
    painter.text(
        top.left_center(),
        Align2::LEFT_CENTER,
        "OUTPUT PEAK",
        caption.clone(),
        theme::TEXT_MUTED,
    );
    let hold = meter.hold[0].max(meter.hold[1]);
    let text = if hold > Meter::FLOOR {
        format!("{hold:.1} dBFS")
    } else {
        "-inf dBFS".to_string()
    };
    let lamp = Rect::from_min_max(pos2(top.right() - 56.0, top.top()), top.max);
    painter.text(
        pos2(lamp.left() - S12, top.center().y),
        Align2::RIGHT_CENTER,
        text,
        theme::font_silk_bold(theme::FS_VALUE),
        theme::TEXT,
    );

    let r = ui
        .interact(lamp, ui.scope_id().with("clip"), Sense::click())
        .on_hover_text("Lights at 0 dBFS. Click to clear");
    if r.clicked() {
        meter.clipped = false;
    }
    let (fill, ink) = if meter.clipped {
        (theme::CLIP, theme::WELL)
    } else {
        (theme::WELL, theme::TEXT_MUTED)
    };
    let edge = if r.hovered() || r.has_focus() {
        theme::PEARL
    } else {
        theme::CONTROL_BORDER
    };
    painter.rect(
        lamp,
        CornerRadius::same(R_CONTROL),
        fill,
        Stroke::new(1.0_f32, edge),
        StrokeKind::Inside,
    );
    painter.text(
        lamp.center(),
        Align2::CENTER_CENTER,
        "CLIP",
        caption.clone(),
        ink,
    );

    let bars = Rect::from_min_max(pos2(rect.left() + S16, top.bottom() + S8), rect.max);
    let x_at = |db: f32| bars.left() + bars.width() * Meter::norm(db);
    for (ch, name) in ["L", "R"].into_iter().enumerate() {
        let y = bars.top() + ch as f32 * (S16 + S4);
        let bar = Rect::from_min_size(pos2(bars.left(), y), vec2(bars.width(), S16));
        painter.text(
            pos2(rect.left(), bar.center().y),
            Align2::LEFT_CENTER,
            name,
            caption.clone(),
            theme::TEXT_MUTED,
        );
        sunken_well(&painter, bar);
        let level = meter.level[ch];
        if level > Meter::FLOOR {
            let lit = bar.shrink(2.0);
            painter.rect_filled(lit.with_max_x(x_at(level.min(0.0))), 0.0, theme::PEARL);
            if level > 0.0 {
                let over = Rect::from_x_y_ranges(x_at(0.0)..=x_at(level), lit.y_range());
                painter.rect_filled(over, 0.0, theme::CLIP);
            }
        }
        let hold = meter.hold[ch];
        if hold > Meter::FLOOR {
            let color = if hold >= 0.0 {
                theme::CLIP
            } else {
                theme::ACCENT
            };
            painter.vline(
                x_at(hold).min(bar.right() - 2.0),
                bar.shrink(1.0).y_range(),
                Stroke::new(2.0_f32, color),
            );
        }
    }
    for db in [-48.0, -36.0, -24.0, -12.0, -6.0, 0.0] {
        painter.text(
            pos2(x_at(db), rect.bottom()),
            Align2::CENTER_BOTTOM,
            format!("{db:.0}"),
            theme::font_silk(theme::FS_CAPTION),
            theme::TEXT_MUTED,
        );
    }
}

/// True when every control a preset sets still holds the preset's value.
fn preset_matches(p: &SilkParams, preset: &Preset) -> bool {
    let near = |a: &FloatParam, b: f32| (a.unmodulated_plain_value() - b).abs() < 1e-3;
    let band = |ty: &EnumParam<HarmonicType>, drive, mix, want: (HarmonicType, f32, f32)| {
        ty.unmodulated_plain_value() == want.0 && near(drive, want.1) && near(mix, want.2)
    };
    band(&p.lo_type, &p.lo_drive, &p.lo_mix, preset.lo)
        && band(&p.mid_type, &p.mid_drive, &p.mid_mix, preset.mid)
        && band(&p.hi_type, &p.hi_drive, &p.hi_mix, preset.hi)
        && near(&p.smile, preset.smile)
        && near(&p.air, preset.air)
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
    use crate::snapshot;
    use egui::{Event, Modifiers, PointerButton};
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::prelude::{ParamPtr, PluginApi, PluginState};

    const W: f32 = PANEL_W as f32;
    const H: f32 = PANEL_H as f32;

    /// Host stand-in: applies edits straight to the parameter.
    struct StubGui;

    impl GuiContextInner for StubGui {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }
        fn request_restart(&self) {}
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, v: f32) {
            assert!((0.0..=1.0).contains(&v), "unclamped edit: {v}");
            unsafe { param._internal_set_normalized_value(v) };
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {
            unimplemented!()
        }
    }

    struct Harness {
        ctx: egui::Context,
        params: SilkParams,
        meter: Meter,
        textures: snapshot::Textures,
        ppp: f32,
        time: f64,
    }

    impl Harness {
        fn new(ppp: f32) -> Self {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            Self {
                ctx,
                params: SilkParams::default(),
                meter: Meter::default(),
                textures: Default::default(),
                ppp,
                time: 0.0,
            }
        }

        fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
            self.time += 1.0 / 60.0;
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(W, H))),
                time: Some(self.time),
                focused: true,
                events,
                ..Default::default()
            };
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(self.ppp);
            let setter = ParamSetter::new(&StubGui);
            let (params, meter) = (&self.params, &mut self.meter);
            let mut out = self
                .ctx
                .run_ui(input, |ui| draw(ui, params, &setter, meter));
            self.textures.update(&out.textures_delta);
            out.textures_delta.clear();
            out
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        fn click(&mut self, pos: Pos2) {
            self.button(pos, true);
            self.button(pos, false);
        }

        fn key(&mut self, key: Key) {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }

        fn png(&mut self, path: &str) {
            let out = self.frame(vec![]);
            let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
            let size = [W, H].map(|v| (v * self.ppp) as usize);
            let img = snapshot::rasterize(&prims, &self.textures, size, self.ppp);
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
            snapshot::write_png(&root.join(path), &img);
        }
    }

    /// Centre of the low band's Drive knob.
    fn low_drive() -> Pos2 {
        let band = Regions::new(Rect::from_min_size(Pos2::ZERO, vec2(W, H))).bands[0];
        pos2(
            band.left() + band.width() * 0.3,
            band.bottom() - KNOB_VALUE_H - S4 - KNOB_HERO / 2.0,
        )
    }

    fn text_rects(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect, Rect)>) {
        match shape {
            Shape::Text(t) => {
                out.push((t.galley.text().to_owned(), t.visual_bounding_rect(), clip))
            }
            Shape::Vec(v) => v.iter().for_each(|s| text_rects(s, clip, out)),
            _ => {}
        }
    }

    #[test]
    fn regions_fit_the_window_without_overlap() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(W, H));
        let r = Regions::new(window);
        for panel in [r.header, r.hero, r.tone, r.output, r.meter] {
            assert!(window.shrink(S16).contains_rect(panel), "{panel:?}");
            assert!(panel.is_positive());
        }
        for part in [r.display, r.bands[0], r.bands[1], r.bands[2]] {
            assert!(r.hero.contains_rect(part), "{part:?} leaves the hero panel");
        }
        let all = [
            r.header, r.display, r.bands[0], r.bands[1], r.bands[2], r.tone, r.output, r.meter,
        ];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(!a.intersects(*b), "{a:?} overlaps {b:?}");
            }
        }
    }

    /// Regression for docs/issues/editor-band-card-overflow.md: no text may be cut or collide,
    /// with the widest values and every character name.
    #[test]
    fn text_is_never_clipped_or_overlapping() {
        let setter = ParamSetter::new(&StubGui);
        for ppp in [1.0, 1.5, 2.0] {
            let mut h = Harness::new(ppp);
            for ty in HarmonicType::ALL {
                let p = &h.params;
                for t in [&p.lo_type, &p.mid_type, &p.hi_type] {
                    set(t, ty, &setter);
                }
                for d in [&p.lo_drive, &p.mid_drive, &p.hi_drive] {
                    set(d, 24.0, &setter);
                }
                for m in [&p.lo_mix, &p.mid_mix, &p.hi_mix, &p.smile, &p.air, &p.mix] {
                    set(m, 1.0, &setter);
                }
                set(&p.output, -12.0, &setter);
                h.frame(vec![]);
                let out = h.frame(vec![]);
                let mut texts = Vec::new();
                for s in &out.shapes {
                    text_rects(&s.shape, s.clip_rect, &mut texts);
                }
                assert!(texts.iter().any(|t| t.0 == type_name(ty)), "{ty:?} is cut");
                for (i, (text, rect, clip)) in texts.iter().enumerate() {
                    let window = Rect::from_min_size(Pos2::ZERO, vec2(W, H));
                    assert!(
                        window.contains_rect(*rect) && clip.expand(0.5).contains_rect(*rect),
                        "{text:?} at {rect:?} is cut by {clip:?}"
                    );
                    for (other, r2, _) in &texts[i + 1..] {
                        assert!(!rect.shrink(0.5).intersects(*r2), "{text:?} hits {other:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn knob_drag_keys_and_reset_stay_in_range() {
        let mut h = Harness::new(1.0);
        let at = low_drive();
        h.frame(vec![]);
        h.button(at, true);
        h.frame(vec![Event::PointerMoved(at - vec2(0.0, 50.0))]);
        h.button(at - vec2(0.0, 50.0), false);
        assert!((h.params.lo_drive.value() - 12.0).abs() < 0.05);
        // Past the top, then keys push further.
        h.button(at, true);
        h.frame(vec![Event::PointerMoved(at - vec2(0.0, 400.0))]);
        h.button(at - vec2(0.0, 400.0), false);
        assert_eq!(h.params.lo_drive.value(), 24.0);
        h.time += 1.0;
        h.click(at);
        h.frame(vec![]);
        for _ in 0..3 {
            h.key(Key::ArrowUp);
        }
        assert_eq!(h.params.lo_drive.value(), 24.0);
        h.key(Key::ArrowDown);
        assert!((h.params.lo_drive.value() - 23.8).abs() < 0.05);
        h.time += 1.0;
        h.click(at);
        h.click(at);
        assert_eq!(h.params.lo_drive.value(), 6.0);
    }

    #[test]
    fn typed_values_apply_and_clamp() {
        let mut h = Harness::new(1.0);
        let field = low_drive() + vec2(0.0, KNOB_HERO / 2.0 + S4 + KNOB_VALUE_H / 2.0);
        h.frame(vec![]);
        h.click(field);
        h.frame(vec![]);
        h.frame(vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]);
        h.frame(vec![Event::Text("9.5".into())]);
        h.key(Key::Enter);
        assert!((h.params.lo_drive.value() - 9.5).abs() < 1e-3);
        let p = &h.params;
        assert_eq!(typed_value(&p.lo_drive, "99"), Some(1.0));
        assert_eq!(typed_value(&p.output, "-99 dB"), Some(0.0));
        assert_eq!(typed_value(&p.lo_drive, "NaN"), None);
        assert_eq!(typed_value(&p.lo_drive, "loud"), None);
    }

    #[test]
    fn preset_lights_only_while_it_matches() {
        let p = SilkParams::default();
        let setter = ParamSetter::new(&StubGui);
        for (i, preset) in PRESETS.iter().enumerate() {
            apply_preset(&p, &setter, preset);
            for (j, other) in PRESETS.iter().enumerate() {
                assert_eq!(preset_matches(&p, other), i == j, "{}", other.name);
            }
        }
        set(&p.air, 0.9, &setter);
        assert!(!PRESETS.iter().any(|preset| preset_matches(&p, preset)));
    }

    #[test]
    fn meter_holds_falls_and_latches_clip() {
        let mut m = Meter::default();
        m.update([1.0, 0.5], 0.01);
        assert_eq!(m.level[0], 0.0);
        assert!(m.clipped);
        for _ in 0..100 {
            m.update([0.0; 2], 0.01);
        }
        assert!((m.level[0] + 24.0).abs() < 0.1);
        assert_eq!(m.hold[0], 0.0);
        for _ in 0..500 {
            m.update([0.0; 2], 0.01);
        }
        assert!(!m.moving());
        assert!(m.clipped);
        assert_eq!(Meter::norm(f32::NEG_INFINITY), 0.0);
        assert_eq!(Meter::norm(Meter::TOP), 1.0);
    }

    fn settle(h: &mut Harness) {
        h.meter.update([0.42, 0.36], 0.0);
        for _ in 0..90 {
            h.meter.update([0.28, 0.25], 1.0 / 60.0);
        }
        for _ in 0..10 {
            h.frame(vec![]);
        }
    }

    // `cargo test render_ui -- --ignored` writes docs/silk-ui.png and review states in target/ui.

    #[test]
    #[ignore]
    fn render_ui_default() {
        for (ppp, path) in [
            (2.0, "docs/silk-ui.png"),
            (1.0, "target/ui/100.png"),
            (1.5, "target/ui/150.png"),
        ] {
            let mut h = Harness::new(ppp);
            settle(&mut h);
            h.png(path);
        }
    }

    #[test]
    #[ignore]
    fn render_ui_bypass() {
        let mut h = Harness::new(1.0);
        set(&h.params.bypass, true, &ParamSetter::new(&StubGui));
        settle(&mut h);
        h.png("target/ui/bypass.png");
    }

    #[test]
    #[ignore]
    fn render_ui_driven_and_clipping() {
        let setter = ParamSetter::new(&StubGui);
        let mut h = Harness::new(1.0);
        apply_preset(&h.params, &setter, &PRESETS[5]);
        set(&h.params.lo_type, HarmonicType::HardClip, &setter);
        set(&h.params.lo_mix, 1.0, &setter);
        set(&h.params.mid_type, HarmonicType::SineFold, &setter);
        set(&h.params.mid_mix, 1.0, &setter);
        set(&h.params.output, 6.0, &setter);
        settle(&mut h);
        h.meter.update([1.3, 1.1], 0.0);
        // Value field open under one knob, pointer over the next.
        h.click(low_drive() + vec2(0.0, KNOB_HERO / 2.0 + S4 + KNOB_VALUE_H / 2.0));
        h.frame(vec![Event::PointerMoved(low_drive() + vec2(130.0, 8.0))]);
        h.png("target/ui/driven.png");
    }

    #[test]
    #[ignore]
    fn render_ui_character_menu() {
        let band = Regions::new(Rect::from_min_size(Pos2::ZERO, vec2(W, H))).bands[1];
        let mut h = Harness::new(1.0);
        settle(&mut h);
        h.click(band.right_top() + vec2(-40.0, 16.0));
        for _ in 0..20 {
            h.frame(vec![]);
        }
        h.png("target/ui/menu.png");
    }
}
