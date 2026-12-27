use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{EguiEditor, EguiEditorState, RepaintNotifier};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub mod dsp;
mod editor;
#[cfg(test)]
mod measure;
mod presets;
#[cfg(test)]
mod snapshot;
mod theme;

use dsp::{DspParams, SilkDsp, PDC_SAMPLES};

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum HarmonicType {
    Tape,
    Triode,
    #[name = "Dual Triode"]
    DualTriode,
    Tube,
    // Appended after the first four so saved sessions keep their indexes.
    #[name = "Class A"]
    ClassA,
    Transformer,
    Diode,
    Transistor,
    Germanium,
    Odd,
    #[name = "Sine Fold"]
    SineFold,
    Rail,
    Pentode,
    Power,
    #[name = "Hard Clip"]
    HardClip,
    Fuzz,
    Arctan,
    Varistor,
    #[name = "Sine Asym"]
    SineAsym,
    Cubic,
    Quad,
    Log,
    Half,
}

impl HarmonicType {
    pub const ALL: [HarmonicType; 23] = [
        HarmonicType::Tape,
        HarmonicType::Triode,
        HarmonicType::DualTriode,
        HarmonicType::Tube,
        HarmonicType::ClassA,
        HarmonicType::Transformer,
        HarmonicType::Diode,
        HarmonicType::Transistor,
        HarmonicType::Germanium,
        HarmonicType::Odd,
        HarmonicType::SineFold,
        HarmonicType::Rail,
        HarmonicType::Pentode,
        HarmonicType::Power,
        HarmonicType::HardClip,
        HarmonicType::Fuzz,
        HarmonicType::Arctan,
        HarmonicType::Varistor,
        HarmonicType::SineAsym,
        HarmonicType::Cubic,
        HarmonicType::Quad,
        HarmonicType::Log,
        HarmonicType::Half,
    ];
}

fn unit_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn drive_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: 0.0,
            max: 24.0,
        },
    )
    .with_unit(" dB")
    .with_step_size(0.1)
    .with_value_to_string(formatters::v2s_f32_rounded(1))
}

fn output_param() -> FloatParam {
    FloatParam::new(
        "Output",
        0.0,
        FloatRange::Linear {
            min: -12.0,
            max: 12.0,
        },
    )
    .with_unit(" dB")
    .with_step_size(0.1)
    .with_value_to_string(formatters::v2s_f32_rounded(1))
}

#[derive(Params)]
pub struct SilkParams {
    #[id = "bypass"]
    pub bypass: BoolParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "smile"]
    pub smile: FloatParam,
    #[id = "air"]
    pub air: FloatParam,
    #[id = "output"]
    pub output: FloatParam,

    #[id = "lo_type"]
    pub lo_type: EnumParam<HarmonicType>,
    #[id = "lo_drive"]
    pub lo_drive: FloatParam,
    #[id = "lo_mix"]
    pub lo_mix: FloatParam,

    #[id = "mid_type"]
    pub mid_type: EnumParam<HarmonicType>,
    #[id = "mid_drive"]
    pub mid_drive: FloatParam,
    #[id = "mid_mix"]
    pub mid_mix: FloatParam,

    #[id = "hi_type"]
    pub hi_type: EnumParam<HarmonicType>,
    #[id = "hi_drive"]
    pub hi_drive: FloatParam,
    #[id = "hi_mix"]
    pub hi_mix: FloatParam,
}

impl Default for SilkParams {
    fn default() -> Self {
        Self {
            bypass: BoolParam::new("Bypass", false),
            mix: unit_param("Mix", 1.0),
            smile: unit_param("Smile", 0.30),
            air: unit_param("Air", 0.25),
            output: output_param(),
            lo_type: EnumParam::new("Low Type", HarmonicType::Tube),
            lo_drive: drive_param("Low Drive", 6.0),
            lo_mix: unit_param("Low Mix", 0.35),
            mid_type: EnumParam::new("Mid Type", HarmonicType::Triode),
            mid_drive: drive_param("Mid Drive", 4.0),
            mid_mix: unit_param("Mid Mix", 0.25),
            hi_type: EnumParam::new("High Type", HarmonicType::Tape),
            hi_drive: drive_param("High Drive", 8.0),
            hi_mix: unit_param("High Mix", 0.45),
        }
    }
}

pub struct Silk {
    params: Arc<SilkParams>,
    dsp: SilkDsp,
    sample_rate: f32,
    peak: Arc<[AtomicU32; 2]>,
    repaint: RepaintNotifier,
    editor_state: Arc<EguiEditorState>,
}

impl Default for Silk {
    fn default() -> Self {
        Self {
            params: Arc::new(SilkParams::default()),
            dsp: SilkDsp::new(48_000.0, 1024),
            sample_rate: 48_000.0,
            peak: Arc::new([AtomicU32::new(0), AtomicU32::new(0)]),
            repaint: RepaintNotifier::new(),
            editor_state: EguiEditorState::from_size(
                LogicalSize::new(editor::PANEL_W as f32, editor::PANEL_H as f32),
                1.0,
            ),
        }
    }
}

impl Plugin for Silk {
    const NAME: &'static str = "Silk";
    const VENDOR: &'static str = "EON Audio";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = EguiEditor<editor::SilkEditor>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(
            self.params.clone(),
            self.editor_state.clone(),
            self.peak.clone(),
            self.repaint.clone(),
        )
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.dsp.prepare(
            buffer_config.sample_rate,
            buffer_config.max_buffer_size.max(1) as usize,
        );
        context.set_latency_samples(PDC_SAMPLES as u32);
        true
    }

    fn reset(&mut self) {
        self.dsp.reset();
        self.peak[0].store(0, Ordering::Relaxed);
        self.peak[1].store(0, Ordering::Relaxed);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let output = buffer.as_slice();
        if output.len() < 2 {
            return ProcessStatus::Normal;
        }
        let p = &self.params;
        let dsp_params = DspParams {
            bypass: p.bypass.value(),
            mix: p.mix.value(),
            smile: p.smile.value(),
            air: p.air.value(),
            output_db: p.output.value(),
            bands: [
                dsp::BandParams {
                    kind: p.lo_type.value(),
                    drive_db: p.lo_drive.value(),
                    mix: p.lo_mix.value(),
                },
                dsp::BandParams {
                    kind: p.mid_type.value(),
                    drive_db: p.mid_drive.value(),
                    mix: p.mid_mix.value(),
                },
                dsp::BandParams {
                    kind: p.hi_type.value(),
                    drive_db: p.hi_drive.value(),
                    mix: p.hi_mix.value(),
                },
            ],
        };
        let (left, right) = output.split_at_mut(1);
        self.dsp
            .process_stereo(&mut *left[0], &mut *right[0], &dsp_params);

        let mut pl = 0.0f32;
        let mut pr = 0.0f32;
        for &x in left[0].iter() {
            pl = pl.max(x.abs());
        }
        for &x in right[0].iter() {
            pr = pr.max(x.abs());
        }
        // Bits of non-negative floats sort like the floats, so the max survives until the editor
        // takes it and no block peak is missed.
        self.peak[0].fetch_max(pl.to_bits(), Ordering::Relaxed);
        self.peak[1].fetch_max(pr.to_bits(), Ordering::Relaxed);
        self.repaint.request_repaint();
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Silk {
    const CLAP_ID: &'static str = "audio.eon.silk";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Three-band harmonic exciter");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo];
}

impl Vst3Plugin for Silk {
    const VST3_CLASS_ID: [u8; 16] = *b"EonSilkExciter01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Stereo];
}

nice_export_clap!(Silk);
nice_export_vst3!(Silk);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_are_in_range() {
        let p = SilkParams::default();
        assert!((0.0..=1.0).contains(&p.mix.value()));
        assert!((0.0..=1.0).contains(&p.smile.value()));
        assert!((0.0..=1.0).contains(&p.air.value()));
        assert!((-12.0..=12.0).contains(&p.output.value()));
        assert!((0.0..=24.0).contains(&p.lo_drive.value()));
        assert!((0.0..=24.0).contains(&p.mid_drive.value()));
        assert!((0.0..=24.0).contains(&p.hi_drive.value()));
    }

    #[test]
    fn presets_are_in_range() {
        for preset in &presets::PRESETS {
            for (_, drive, mix) in [preset.lo, preset.mid, preset.hi] {
                assert!((0.0..=24.0).contains(&drive), "{}", preset.name);
                assert!((0.0..=1.0).contains(&mix), "{}", preset.name);
            }
            assert!((0.0..=1.0).contains(&preset.smile));
            assert!((0.0..=1.0).contains(&preset.air));
        }
    }
}
