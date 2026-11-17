use crate::HarmonicType;

pub struct Preset {
    pub name: &'static str,
    pub lo: (HarmonicType, f32, f32),
    pub mid: (HarmonicType, f32, f32),
    pub hi: (HarmonicType, f32, f32),
    pub smile: f32,
    pub air: f32,
}

pub const PRESETS: [Preset; 6] = [
    Preset {
        name: "Silk Air",
        lo: (HarmonicType::Tube, 6.0, 0.35),
        mid: (HarmonicType::Triode, 4.0, 0.25),
        hi: (HarmonicType::Tape, 8.0, 0.45),
        smile: 0.30,
        air: 0.25,
    },
    Preset {
        name: "Smile Curve",
        lo: (HarmonicType::Tube, 3.0, 0.30),
        mid: (HarmonicType::Triode, 2.0, 0.20),
        hi: (HarmonicType::Tape, 5.0, 0.35),
        smile: 0.70,
        air: 0.40,
    },
    Preset {
        name: "Tape Glue",
        lo: (HarmonicType::Tape, 4.0, 0.25),
        mid: (HarmonicType::Tape, 6.0, 0.30),
        hi: (HarmonicType::Tape, 5.0, 0.25),
        smile: 0.20,
        air: 0.15,
    },
    Preset {
        name: "Triode Warm",
        lo: (HarmonicType::Triode, 4.0, 0.30),
        mid: (HarmonicType::Triode, 8.0, 0.35),
        hi: (HarmonicType::Triode, 3.0, 0.20),
        smile: 0.35,
        air: 0.10,
    },
    Preset {
        name: "Dual Drive",
        lo: (HarmonicType::DualTriode, 3.0, 0.25),
        mid: (HarmonicType::DualTriode, 10.0, 0.40),
        hi: (HarmonicType::DualTriode, 6.0, 0.30),
        smile: 0.25,
        air: 0.20,
    },
    Preset {
        name: "Tube Heat",
        lo: (HarmonicType::Tube, 10.0, 0.45),
        mid: (HarmonicType::Tube, 6.0, 0.30),
        hi: (HarmonicType::Tube, 8.0, 0.35),
        smile: 0.15,
        air: 0.10,
    },
];
