use crate::HarmonicType;

mod curves;
mod halfband;

use curves::*;
use halfband::{CENTER, H, TAPS};

pub const OS: usize = 4;
pub const PDC_SAMPLES: usize = 47;
const XFADE_SECONDS: f32 = 0.01;

pub fn db_to_gain(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

fn flush(x: f64) -> f64 {
    if x.abs() < 1e-30 {
        0.0
    } else {
        x
    }
}

fn flush_f32(x: f32) -> f32 {
    if x.abs() < 1e-30 {
        0.0
    } else {
        x
    }
}

#[derive(Clone, Copy, Default)]
pub struct DcBlocker {
    x1: f64,
    y1: f64,
    r: f64,
}

impl DcBlocker {
    fn new(fs: f32, hz: f32) -> Self {
        Self {
            x1: 0.0,
            y1: 0.0,
            r: (-2.0 * std::f64::consts::PI * hz as f64 / fs as f64).exp(),
        }
    }

    fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = x as f64 - self.x1 + self.r * self.y1;
        self.x1 = x as f64;
        self.y1 = flush(y);
        self.y1 as f32
    }
}

#[derive(Clone, Copy, Default)]
struct OnePole {
    z: f64,
    a: f64,
}

impl OnePole {
    fn new(fs: f32, hz: f32) -> Self {
        Self {
            z: 0.0,
            a: 1.0 - (-2.0 * std::f64::consts::PI * hz as f64 / fs as f64).exp(),
        }
    }

    fn reset(&mut self) {
        self.z = 0.0;
    }

    fn process(&mut self, x: f32) -> f32 {
        self.z = flush(self.z + (x as f64 - self.z) * self.a);
        self.z as f32
    }
}

#[derive(Clone, Copy)]
struct TapeHysteresis {
    ms: f64,
    a: f64,
    k: f64,
    alpha: f64,
    c: f64,
    inv_norm: f64,
    m: f64,
    man_prev: f64,
    h_prev: f64,
    bias: f64,
    offset: f64,
    lp: OnePole,
}

impl TapeHysteresis {
    fn new(fs: f32) -> Self {
        let mut h = Self {
            ms: 1.0,
            a: 0.30,
            k: 0.15,
            alpha: 0.10,
            c: 0.20,
            inv_norm: 1.0,
            m: 0.0,
            man_prev: 0.0,
            h_prev: 0.0,
            bias: 0.14,
            offset: 0.0,
            lp: OnePole::new(fs, 16_000.0),
        };
        h.set_params(1.0, 0.30, 0.15, 0.10, 0.20);
        h.prime(h.bias);
        h.offset = h.bias * h.inv_norm;
        h
    }

    fn set_params(&mut self, ms: f32, a: f32, k: f32, alpha: f32, c: f32) {
        self.ms = (ms as f64).max(1e-3);
        self.a = (a as f64).max(1e-3);
        self.k = (k as f64).max(1e-4);
        self.c = (c as f64).clamp(0.0, 0.9);
        let chi = self.ms / (3.0 * self.a);
        self.alpha = (alpha as f64).clamp(0.0, 0.9 / (chi * self.c.max(1e-3)));
        let ac = self.c * chi / (1.0 - self.alpha * self.c * chi);
        self.inv_norm = 1.0 / (1.0 + ac);
    }

    fn prime(&mut self, h: f64) {
        self.h_prev = h;
        self.man_prev = self.ms * langevin((h + self.alpha * self.m) / self.a);
    }

    fn reset(&mut self) {
        self.m = 0.0;
        self.man_prev = 0.0;
        self.h_prev = 0.0;
        self.lp.reset();
        self.prime(self.bias);
        self.offset = self.bias * self.inv_norm;
    }

    fn process(&mut self, x: f32) -> f32 {
        let h = x as f64 + self.bias;
        let he = h + self.alpha * self.m;
        let man = self.ms * langevin(he / self.a);
        let d = man - self.m;
        let dh = h - self.h_prev;

        if dh != 0.0 {
            let den = self.k * dh.signum() - self.alpha * d;
            let den = if den.abs() < 0.05 * self.k {
                0.05 * self.k * den.signum()
            } else {
                den
            };
            let rev = self.c * (man - self.man_prev);
            let lim = (1.0 - self.c) * d;
            let irr = ((1.0 - self.c) * d * dh / den).clamp(lim.min(0.0), lim.max(0.0));
            self.m = flush(self.m + irr + rev);
        }

        self.man_prev = man;
        self.h_prev = h;
        self.m = self.m.clamp(-2.0 * self.ms, 2.0 * self.ms);
        let y = flush((h + self.m) * self.inv_norm - self.offset) as f32;
        self.lp.process(y)
    }
}

fn langevin(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 0.1 {
        x / 3.0 + x * x * x * (-1.0 / 45.0 + x * x * (2.0 / 945.0))
    } else {
        let t = (-2.0 * ax).exp();
        ((1.0 + t) / (1.0 - t)) * x.signum() - 1.0 / x
    }
}

fn table_f(kind: HarmonicType) -> &'static [f32; N] {
    match kind {
        HarmonicType::Triode => &TRIODE_F,
        HarmonicType::DualTriode => &DUAL_TRIODE_F,
        HarmonicType::Tube => &TUBE_F,
        HarmonicType::Tape => &TRIODE_F,
        HarmonicType::ClassA => &CLASS_A_F,
        HarmonicType::Transformer => &TRANSFORMER_F,
        HarmonicType::Diode => &DIODE_F,
        HarmonicType::Transistor => &TRANSISTOR_F,
        HarmonicType::Germanium => &GERMANIUM_F,
        HarmonicType::Odd => &ODD_F,
        HarmonicType::SineFold => &SINE_FOLD_F,
        HarmonicType::Rail => &RAIL_F,
        HarmonicType::Pentode => &PENTODE_F,
        HarmonicType::Power => &POWER_F,
        HarmonicType::HardClip => &HARD_CLIP_F,
        HarmonicType::Fuzz => &FUZZ_F,
        HarmonicType::Arctan => &ARCTAN_F,
        HarmonicType::Varistor => &VARISTOR_F,
        HarmonicType::SineAsym => &SINE_ASYM_F,
        HarmonicType::Cubic => &CUBIC_F,
        HarmonicType::Quad => &QUAD_F,
        HarmonicType::Log => &LOG_F,
        HarmonicType::Half => &HALF_F,
    }
}

fn table_f1(kind: HarmonicType) -> &'static [f32; N] {
    match kind {
        HarmonicType::Triode => &TRIODE_F1,
        HarmonicType::DualTriode => &DUAL_TRIODE_F1,
        HarmonicType::Tube => &TUBE_F1,
        HarmonicType::Tape => &TRIODE_F1,
        HarmonicType::ClassA => &CLASS_A_F1,
        HarmonicType::Transformer => &TRANSFORMER_F1,
        HarmonicType::Diode => &DIODE_F1,
        HarmonicType::Transistor => &TRANSISTOR_F1,
        HarmonicType::Germanium => &GERMANIUM_F1,
        HarmonicType::Odd => &ODD_F1,
        HarmonicType::SineFold => &SINE_FOLD_F1,
        HarmonicType::Rail => &RAIL_F1,
        HarmonicType::Pentode => &PENTODE_F1,
        HarmonicType::Power => &POWER_F1,
        HarmonicType::HardClip => &HARD_CLIP_F1,
        HarmonicType::Fuzz => &FUZZ_F1,
        HarmonicType::Arctan => &ARCTAN_F1,
        HarmonicType::Varistor => &VARISTOR_F1,
        HarmonicType::SineAsym => &SINE_ASYM_F1,
        HarmonicType::Cubic => &CUBIC_F1,
        HarmonicType::Quad => &QUAD_F1,
        HarmonicType::Log => &LOG_F1,
        HarmonicType::Half => &HALF_F1,
    }
}

#[inline]
fn table_at(table: &[f32; N], x: f32) -> f32 {
    let x = x.clamp(LO, HI);
    let u = (x - LO) * ((N - 1) as f32 / (HI - LO));
    let i = u as usize;
    if i >= N - 1 {
        table[N - 1]
    } else {
        let f = u - i as f32;
        table[i] + (table[i + 1] - table[i]) * f
    }
}

/// Editor preview: one sine cycle at `level` through a band's character, drive and mix.
/// Leaves out oversampling, ADAA and the DC blocker. Never called on the audio thread.
pub fn preview_cycle(kind: HarmonicType, drive_db: f32, mix: f32, level: f32, out: &mut [f32]) {
    let n = out.len();
    let drive = db_to_gain(drive_db);
    // Runs the tape model as if the cycle were a 1 kHz tone.
    let mut tape = TapeHysteresis::new(n as f32 * 1000.0);
    // The first pass settles the tape loop, the second one is kept.
    for i in 0..2 * n {
        let x = level * (std::f32::consts::TAU * (i % n) as f32 / n as f32).sin();
        let wet = match kind {
            HarmonicType::Tape => tape.process(x * drive),
            kind => table_at(table_f(kind), x * drive),
        } / drive;
        out[i % n] = x + (wet - x) * mix.clamp(0.0, 1.0);
    }
}

#[inline]
fn adaa(kind: HarmonicType, prev: &mut f32, x: f32) -> f32 {
    let x = x.clamp(LO, HI);
    let d = x - *prev;
    let y = if d.abs() < 1e-6 {
        table_at(table_f(kind), 0.5 * (x + *prev))
    } else {
        (table_at(table_f1(kind), x) - table_at(table_f1(kind), *prev)) / d
    };
    *prev = x;
    flush_f32(y)
}

#[derive(Clone, Copy)]
struct ModelState {
    kind: HarmonicType,
    adaa_prev: [f32; 2],
    tape: [TapeHysteresis; 2],
    dc: [DcBlocker; 2],
}

impl ModelState {
    fn new(kind: HarmonicType, fs: f32) -> Self {
        Self {
            kind,
            adaa_prev: [0.0; 2],
            tape: [TapeHysteresis::new(fs), TapeHysteresis::new(fs)],
            dc: [DcBlocker::new(fs, 5.0), DcBlocker::new(fs, 5.0)],
        }
    }

    fn reset(&mut self) {
        self.adaa_prev = [0.0; 2];
        for t in &mut self.tape {
            t.reset();
        }
        for d in &mut self.dc {
            d.reset();
        }
    }

    fn process(&mut self, x: [f32; 2], drive: f32) -> [f32; 2] {
        let mut out = [0.0; 2];
        let inv_drive = 1.0 / drive.max(1e-6);
        for ch in 0..2 {
            let d = x[ch] * drive;
            let wet = match self.kind {
                HarmonicType::Tape => self.tape[ch].process(d),
                kind => adaa(kind, &mut self.adaa_prev[ch], d),
            };
            out[ch] = self.dc[ch].process(wet * inv_drive);
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Band {
    cur: ModelState,
    prev: ModelState,
    use_prev: bool,
    xfade: f32,
    xfade_step: f32,
}

impl Band {
    fn new(kind: HarmonicType, fs: f32) -> Self {
        Self {
            cur: ModelState::new(kind, fs),
            prev: ModelState::new(kind, fs),
            use_prev: false,
            xfade: 0.0,
            xfade_step: 1.0 / (XFADE_SECONDS * fs),
        }
    }

    fn set_kind(&mut self, kind: HarmonicType, fs: f32) {
        if kind == self.cur.kind {
            return;
        }
        self.prev = self.cur;
        self.cur = ModelState::new(kind, fs);
        self.use_prev = true;
        self.xfade = 1.0;
        self.xfade_step = 1.0 / (XFADE_SECONDS * fs);
    }

    fn reset(&mut self) {
        self.cur.reset();
        self.prev.reset();
        self.use_prev = false;
        self.xfade = 0.0;
    }

    fn process(&mut self, x: [f32; 2], drive: f32, mix: f32) -> [f32; 2] {
        let wet = self.cur.process(x, drive);
        let wet = if self.use_prev {
            let old = self.prev.process(x, drive);
            let t = self.xfade.clamp(0.0, 1.0);
            let y = [
                wet[0] * (1.0 - t) + old[0] * t,
                wet[1] * (1.0 - t) + old[1] * t,
            ];
            self.xfade -= self.xfade_step;
            if self.xfade <= 0.0 {
                self.use_prev = false;
            }
            y
        } else {
            wet
        };
        let m = mix.clamp(0.0, 1.0);
        [x[0] + (wet[0] - x[0]) * m, x[1] + (wet[1] - x[1]) * m]
    }
}

#[derive(Clone, Copy)]
struct HalfBand {
    buf: [f32; TAPS],
    pos: usize,
}

impl Default for HalfBand {
    fn default() -> Self {
        Self {
            buf: [0.0; TAPS],
            pos: 0,
        }
    }
}

impl HalfBand {
    fn reset(&mut self) {
        self.buf = [0.0; TAPS];
        self.pos = 0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.buf[self.pos] = x;
        self.pos += 1;
        if self.pos == TAPS {
            self.pos = 0;
        }
        // Halfband: every tap with an odd offset from the centre is zero, so only the even taps
        // and the centre tap contribute. Tap k reads the sample k steps back from the newest.
        let at = |k: usize| {
            let i = self.pos + TAPS - 1 - k;
            self.buf[if i >= TAPS { i - TAPS } else { i }]
        };
        let mut y = H[CENTER] * at(CENTER);
        for k in (0..TAPS).step_by(2) {
            y += H[k] * at(k);
        }
        y
    }
}

struct Oversampler4x {
    up1: [HalfBand; 2],
    up2: [HalfBand; 2],
    down2: [HalfBand; 2],
    down1: [HalfBand; 2],
    tmp2: [Vec<f32>; 2],
    tmp4: [Vec<f32>; 2],
}

impl Oversampler4x {
    fn new() -> Self {
        Self {
            up1: [HalfBand::default(); 2],
            up2: [HalfBand::default(); 2],
            down2: [HalfBand::default(); 2],
            down1: [HalfBand::default(); 2],
            tmp2: [Vec::new(), Vec::new()],
            tmp4: [Vec::new(), Vec::new()],
        }
    }

    fn prepare(&mut self, max_block: usize) {
        for ch in 0..2 {
            self.tmp2[ch] = vec![0.0; max_block * 2];
            self.tmp4[ch] = vec![0.0; max_block * 4];
        }
    }

    fn reset(&mut self) {
        for ch in 0..2 {
            self.up1[ch].reset();
            self.up2[ch].reset();
            self.down2[ch].reset();
            self.down1[ch].reset();
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            ..Default::default()
        }
    }

    fn set(&mut self, b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) {
        self.b0 = (b0 / a0) as f32;
        self.b1 = (b1 / a0) as f32;
        self.b2 = (b2 / a0) as f32;
        self.a1 = (a1 / a0) as f32;
        self.a2 = (a2 / a0) as f32;
    }

    fn lowpass(&mut self, fs: f32, f: f32, q: f32) {
        let w0 = 2.0 * std::f64::consts::PI * f.min(0.45 * fs) as f64 / fs as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q as f64);
        let b0 = (1.0 - cos) / 2.0;
        let b1 = 1.0 - cos;
        let b2 = b0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos;
        let a2 = 1.0 - alpha;
        self.set(b0, b1, b2, a0, a1, a2);
    }

    fn highpass(&mut self, fs: f32, f: f32, q: f32) {
        let w0 = 2.0 * std::f64::consts::PI * f.min(0.45 * fs) as f64 / fs as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q as f64);
        let b0 = (1.0 + cos) / 2.0;
        let b1 = -(1.0 + cos);
        let b2 = b0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos;
        let a2 = 1.0 - alpha;
        self.set(b0, b1, b2, a0, a1, a2);
    }

    fn allpass(&mut self, fs: f32, f: f32, q: f32) {
        let w0 = 2.0 * std::f64::consts::PI * f.min(0.45 * fs) as f64 / fs as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q as f64);
        let b0 = 1.0 - alpha;
        let b1 = -2.0 * cos;
        let b2 = 1.0 + alpha;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos;
        let a2 = 1.0 - alpha;
        self.set(b0, b1, b2, a0, a1, a2);
    }

    fn peaking(&mut self, fs: f32, f: f32, q: f32, db: f32) {
        let a = 10.0f64.powf(db as f64 / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * f.min(0.45 * fs) as f64 / fs as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q as f64);
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos;
        let a2 = 1.0 - alpha / a;
        self.set(b0, b1, b2, a0, a1, a2);
    }

    fn low_shelf(&mut self, fs: f32, f: f32, q: f32, db: f32) {
        let a = 10.0f64.powf(db as f64 / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * f.min(0.45 * fs) as f64 / fs as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q as f64);
        let sqrt_a = a.sqrt();
        let b0 = a * ((a + 1.0) - (a - 1.0) * cos + 2.0 * sqrt_a * alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos - 2.0 * sqrt_a * alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos + 2.0 * sqrt_a * alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos);
        let a2 = (a + 1.0) + (a - 1.0) * cos - 2.0 * sqrt_a * alpha;
        self.set(b0, b1, b2, a0, a1, a2);
    }

    fn high_shelf(&mut self, fs: f32, f: f32, q: f32, db: f32) {
        let a = 10.0f64.powf(db as f64 / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * f.min(0.45 * fs) as f64 / fs as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q as f64);
        let sqrt_a = a.sqrt();
        let b0 = a * ((a + 1.0) + (a - 1.0) * cos + 2.0 * sqrt_a * alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos - 2.0 * sqrt_a * alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos + 2.0 * sqrt_a * alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos);
        let a2 = (a + 1.0) - (a - 1.0) * cos - 2.0 * sqrt_a * alpha;
        self.set(b0, b1, b2, a0, a1, a2);
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 as f64 * x as f64 + self.z1;
        self.z1 = flush(self.b1 as f64 * x as f64 - self.a1 as f64 * y + self.z2);
        self.z2 = flush(self.b2 as f64 * x as f64 - self.a2 as f64 * y);
        flush_f32(y as f32)
    }
}

struct Crossover {
    low1: [Biquad; 2],
    low2: [Biquad; 2],
    high1: [Biquad; 2],
    high2: [Biquad; 2],
    mid1: [Biquad; 2],
    mid2: [Biquad; 2],
    hi1: [Biquad; 2],
    hi2: [Biquad; 2],
    ap: [Biquad; 2],
}

impl Crossover {
    fn new(fs: f32) -> Self {
        let mut c = Self {
            low1: [Biquad::identity(); 2],
            low2: [Biquad::identity(); 2],
            high1: [Biquad::identity(); 2],
            high2: [Biquad::identity(); 2],
            mid1: [Biquad::identity(); 2],
            mid2: [Biquad::identity(); 2],
            hi1: [Biquad::identity(); 2],
            hi2: [Biquad::identity(); 2],
            ap: [Biquad::identity(); 2],
        };
        c.set(fs);
        c
    }

    fn set(&mut self, fs: f32) {
        let q = std::f32::consts::FRAC_1_SQRT_2;
        for ch in 0..2 {
            self.low1[ch].lowpass(fs, 200.0, q);
            self.low2[ch].lowpass(fs, 200.0, q);
            self.high1[ch].highpass(fs, 200.0, q);
            self.high2[ch].highpass(fs, 200.0, q);
            self.mid1[ch].lowpass(fs, 4000.0, q);
            self.mid2[ch].lowpass(fs, 4000.0, q);
            self.hi1[ch].highpass(fs, 4000.0, q);
            self.hi2[ch].highpass(fs, 4000.0, q);
            self.ap[ch].allpass(fs, 4000.0, q);
        }
    }

    fn reset(&mut self) {
        for ch in 0..2 {
            self.low1[ch].reset();
            self.low2[ch].reset();
            self.high1[ch].reset();
            self.high2[ch].reset();
            self.mid1[ch].reset();
            self.mid2[ch].reset();
            self.hi1[ch].reset();
            self.hi2[ch].reset();
            self.ap[ch].reset();
        }
    }

    #[inline]
    fn process(&mut self, x: [f32; 2]) -> [[f32; 2]; 3] {
        let mut out = [[0.0; 2]; 3];
        for ch in 0..2 {
            let low4 = self.low2[ch].process(self.low1[ch].process(x[ch]));
            let high4 = self.high2[ch].process(self.high1[ch].process(x[ch]));
            let mid = self.mid2[ch].process(self.mid1[ch].process(high4));
            let high = self.hi2[ch].process(self.hi1[ch].process(high4));
            out[0][ch] = self.ap[ch].process(low4);
            out[1][ch] = mid;
            out[2][ch] = high;
        }
        out
    }
}

struct Tone {
    low: [Biquad; 2],
    mid: [Biquad; 2],
    high: [Biquad; 2],
    air: [Biquad; 2],
}

impl Tone {
    fn new(fs: f32) -> Self {
        let mut t = Self {
            low: [Biquad::identity(); 2],
            mid: [Biquad::identity(); 2],
            high: [Biquad::identity(); 2],
            air: [Biquad::identity(); 2],
        };
        t.set(fs, 0.0, 0.0);
        t
    }

    fn set(&mut self, fs: f32, smile: f32, air: f32) {
        let q = 0.707;
        // Shelf corners above Nyquist give bad coefficients at low host rates.
        let top = 0.45 * fs;
        for ch in 0..2 {
            self.low[ch].low_shelf(fs, 100.0f32.min(top), q, 4.0 * smile);
            self.mid[ch].peaking(fs, 1000.0, 0.9, -3.0 * smile);
            self.high[ch].high_shelf(fs, 8000.0f32.min(top), q, 4.0 * smile);
            self.air[ch].high_shelf(fs, 12000.0f32.min(top), q, 6.0 * air);
        }
    }

    fn reset(&mut self) {
        for ch in 0..2 {
            self.low[ch].reset();
            self.mid[ch].reset();
            self.high[ch].reset();
            self.air[ch].reset();
        }
    }

    #[inline]
    fn process(&mut self, x: [f32; 2]) -> [f32; 2] {
        let mut out = [0.0; 2];
        for ch in 0..2 {
            let y = self.low[ch].process(x[ch]);
            let y = self.mid[ch].process(y);
            let y = self.high[ch].process(y);
            out[ch] = self.air[ch].process(y);
        }
        out
    }
}

struct DelayLine {
    buf: Vec<f32>,
    pos: usize,
}

impl DelayLine {
    fn new(delay: usize) -> Self {
        Self {
            buf: vec![0.0; delay.max(1)],
            pos: 0,
        }
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.buf[self.pos];
        self.buf[self.pos] = x;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        y
    }
}

pub struct BandParams {
    pub kind: HarmonicType,
    pub drive_db: f32,
    pub mix: f32,
}

pub struct DspParams {
    pub bypass: bool,
    pub mix: f32,
    pub smile: f32,
    pub air: f32,
    pub output_db: f32,
    pub bands: [BandParams; 3],
}

pub struct SilkDsp {
    fs: f32,
    os: Oversampler4x,
    crossover: Crossover,
    bands: [Band; 3],
    tone: Tone,
    out_dc: [DcBlocker; 2],
    dry: [DelayLine; 2],
    os_l: [Vec<f32>; 2],
    host: [Vec<f32>; 2],
    drive: [f32; 3],
    band_mix: [f32; 3],
    smile: f32,
    air: f32,
    out_gain: f32,
    mix: f32,
}

impl SilkDsp {
    pub fn new(fs: f32, max_block: usize) -> Self {
        let max_block = max_block.max(1);
        let os_fs = fs * OS as f32;
        let mut dsp = Self {
            fs,
            os: Oversampler4x::new(),
            crossover: Crossover::new(os_fs),
            bands: [
                Band::new(HarmonicType::Tube, os_fs),
                Band::new(HarmonicType::Triode, os_fs),
                Band::new(HarmonicType::Tape, os_fs),
            ],
            tone: Tone::new(fs),
            out_dc: [DcBlocker::new(fs, 5.0), DcBlocker::new(fs, 5.0)],
            dry: [DelayLine::new(PDC_SAMPLES), DelayLine::new(PDC_SAMPLES)],
            os_l: [Vec::new(), Vec::new()],
            host: [Vec::new(), Vec::new()],
            drive: [db_to_gain(6.0), db_to_gain(4.0), db_to_gain(8.0)],
            band_mix: [0.35, 0.25, 0.45],
            smile: 0.30,
            air: 0.25,
            out_gain: 1.0,
            mix: 1.0,
        };
        dsp.prepare(fs, max_block);
        dsp
    }

    pub fn prepare(&mut self, fs: f32, max_block: usize) {
        let max_block = max_block.max(1);
        self.fs = fs;
        let os_fs = fs * OS as f32;
        self.os.prepare(max_block);
        self.crossover = Crossover::new(os_fs);
        self.tone = Tone::new(fs);
        self.out_dc = [DcBlocker::new(fs, 5.0), DcBlocker::new(fs, 5.0)];
        self.dry = [DelayLine::new(PDC_SAMPLES), DelayLine::new(PDC_SAMPLES)];
        for (band, kind) in self.bands.iter_mut().zip([
            HarmonicType::Tube,
            HarmonicType::Triode,
            HarmonicType::Tape,
        ]) {
            *band = Band::new(kind, os_fs);
        }
        for ch in 0..2 {
            self.os_l[ch] = vec![0.0; max_block * OS];
            self.host[ch] = vec![0.0; max_block];
        }
    }

    pub fn reset(&mut self) {
        self.os.reset();
        self.crossover.reset();
        for b in &mut self.bands {
            b.reset();
        }
        self.tone.reset();
        for d in &mut self.out_dc {
            d.reset();
        }
        for d in &mut self.dry {
            d.clear();
        }
    }

    pub fn latency_samples(&self) -> u32 {
        PDC_SAMPLES as u32
    }

    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32], p: &DspParams) {
        let n = left.len().min(right.len()).min(self.host[0].len());
        if n == 0 {
            return;
        }

        for i in 0..3 {
            self.bands[i].set_kind(p.bands[i].kind, self.fs * OS as f32);
        }

        let target_drive = [
            db_to_gain(p.bands[0].drive_db),
            db_to_gain(p.bands[1].drive_db),
            db_to_gain(p.bands[2].drive_db),
        ];
        let target_mix = [p.bands[0].mix, p.bands[1].mix, p.bands[2].mix];
        let target_smile = p.smile;
        let target_air = p.air;
        let target_out = db_to_gain(p.output_db);
        let target_global = p.mix;

        // Tone coefficients change once per block. The 1/8 step is a short de-zipper.
        self.smile += (target_smile - self.smile) * 0.25;
        self.air += (target_air - self.air) * 0.25;
        self.tone.set(self.fs, self.smile, self.air);

        let n2 = n * 2;
        let n4 = n * 4;
        for ch in 0..2 {
            let input = if ch == 0 { &left[..n] } else { &right[..n] };
            let tmp2 = &mut self.os.tmp2[ch];
            let tmp4 = &mut self.os.tmp4[ch];
            let s1 = &mut self.os.up1[ch];
            let s2 = &mut self.os.up2[ch];
            for (i, &x) in input.iter().enumerate() {
                let a = s1.process(x) * 2.0;
                let b = s1.process(0.0) * 2.0;
                tmp2[2 * i] = a;
                tmp2[2 * i + 1] = b;
            }
            let mut o = 0;
            for &x in tmp2[..n2].iter() {
                let a = s2.process(x) * 2.0;
                let b = s2.process(0.0) * 2.0;
                tmp4[o] = a;
                tmp4[o + 1] = b;
                o += 2;
            }
        }

        for i in 0..n4 {
            let t = (i + 1) as f32 / n4 as f32;
            let drive = [
                self.drive[0] + (target_drive[0] - self.drive[0]) * t,
                self.drive[1] + (target_drive[1] - self.drive[1]) * t,
                self.drive[2] + (target_drive[2] - self.drive[2]) * t,
            ];
            let bmix = [
                self.band_mix[0] + (target_mix[0] - self.band_mix[0]) * t,
                self.band_mix[1] + (target_mix[1] - self.band_mix[1]) * t,
                self.band_mix[2] + (target_mix[2] - self.band_mix[2]) * t,
            ];
            let x = [self.os.tmp4[0][i], self.os.tmp4[1][i]];
            let bands = self.crossover.process(x);
            let dry = [
                bands[0][0] + bands[1][0] + bands[2][0],
                bands[0][1] + bands[1][1] + bands[2][1],
            ];
            let mut sum = [0.0; 2];
            for b in 0..3 {
                let y = self.bands[b].process(bands[b], drive[b], bmix[b]);
                sum[0] += y[0];
                sum[1] += y[1];
            }
            let m = self.mix + (target_global - self.mix) * t;
            self.os.tmp4[0][i] = dry[0] + (sum[0] - dry[0]) * m;
            self.os.tmp4[1][i] = dry[1] + (sum[1] - dry[1]) * m;
        }

        // Downsample the processed 4x stream.
        for ch in 0..2 {
            let tmp4 = &self.os.tmp4[ch];
            let tmp2 = &mut self.os.tmp2[ch];
            let down2 = &mut self.os.down2[ch];
            let down1 = &mut self.os.down1[ch];
            let mut n2 = 0;
            for (i, &x) in tmp4[..n4].iter().enumerate() {
                let y = down2.process(x);
                if i % 2 == 1 {
                    tmp2[n2] = y;
                    n2 += 1;
                }
            }
            let mut n1 = 0;
            for (i, &x) in tmp2[..n2].iter().enumerate() {
                let y = down1.process(x);
                if i % 2 == 1 {
                    self.host[ch][n1] = y;
                    n1 += 1;
                }
            }
        }

        for i in 0..n {
            let t = (i + 1) as f32 / n as f32;
            let out_gain = self.out_gain + (target_out - self.out_gain) * t;
            let wet = [self.host[0][i], self.host[1][i]];
            let wet = self.tone.process(wet);
            let wet = [
                self.out_dc[0].process(wet[0]) * out_gain,
                self.out_dc[1].process(wet[1]) * out_gain,
            ];
            let dry = [self.dry[0].process(left[i]), self.dry[1].process(right[i])];
            if p.bypass {
                left[i] = dry[0];
                right[i] = dry[1];
            } else {
                left[i] = wet[0];
                right[i] = wet[1];
            }
        }

        self.drive = target_drive;
        self.band_mix = target_mix;
        self.out_gain = target_out;
        self.mix = target_global;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> DspParams {
        DspParams {
            bypass: false,
            mix: 1.0,
            smile: 0.0,
            air: 0.0,
            output_db: 0.0,
            bands: [
                BandParams {
                    kind: HarmonicType::Tube,
                    drive_db: 0.0,
                    mix: 0.0,
                },
                BandParams {
                    kind: HarmonicType::Triode,
                    drive_db: 0.0,
                    mix: 0.0,
                },
                BandParams {
                    kind: HarmonicType::Tape,
                    drive_db: 0.0,
                    mix: 0.0,
                },
            ],
        }
    }

    #[test]
    fn preview_is_dry_at_zero_mix_and_finite_everywhere() {
        let mut y = [0.0f32; 96];
        for kind in HarmonicType::ALL {
            preview_cycle(kind, 24.0, 0.0, 1.0, &mut y);
            for (i, &v) in y.iter().enumerate() {
                let dry = (std::f32::consts::TAU * i as f32 / 96.0).sin();
                assert!((v - dry).abs() < 1e-6, "{kind:?} sample {i}");
            }
            for drive in [0.0, 24.0] {
                preview_cycle(kind, drive, 1.0, 1.0, &mut y);
                assert!(y.iter().all(|v| v.is_finite()), "{kind:?} at {drive} dB");
            }
        }
    }

    #[test]
    fn silence_is_silent() {
        let mut dsp = SilkDsp::new(48_000.0, 256);
        let mut l = [0.0; 256];
        let mut r = [0.0; 256];
        dsp.process_stereo(&mut l, &mut r, &params());
        assert!(l.iter().chain(r.iter()).all(|x| *x == 0.0));
    }

    #[test]
    fn curves_match_faust_points() {
        assert!((table_at(&TRIODE_F, 0.0)).abs() < 1e-6);
        assert!((table_at(&TRIODE_F, 1.0) - 0.591_300_36).abs() < 1e-4);
        assert!((table_at(&DUAL_TRIODE_F, 1.0) - 0.473_427_05).abs() < 1e-4);
        assert!((table_at(&TUBE_F, 1.0) - 0.786_131_74).abs() < 1e-4);
        assert!((table_at(&DUAL_TRIODE_F, 0.0)).abs() < 1e-6);
        assert!((table_at(&TUBE_F, 0.0)).abs() < 1e-6);
    }

    #[test]
    fn crossover_sums_flat() {
        let fs = 48_000.0 * OS as f32;
        let mut c = Crossover::new(fs);
        let mut ok = true;
        for hz in [
            50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 12000.0,
        ] {
            let mut peak = 0.0f32;
            let n = fs as usize / 5;
            for i in 0..n {
                let x = (2.0 * std::f32::consts::PI * hz * i as f32 / fs).sin();
                let b = c.process([x, x]);
                let y = b[0][0] + b[1][0] + b[2][0];
                if i > n / 2 {
                    peak = peak.max(y.abs());
                }
            }
            if (peak - 1.0).abs() > 0.02 {
                ok = false;
            }
        }
        assert!(ok, "crossover sum is not flat");
    }

    #[test]
    fn process_is_finite() {
        let mut dsp = SilkDsp::new(48_000.0, 64);
        let p = DspParams {
            bands: [
                BandParams {
                    kind: HarmonicType::Tape,
                    drive_db: 24.0,
                    mix: 1.0,
                },
                BandParams {
                    kind: HarmonicType::DualTriode,
                    drive_db: 24.0,
                    mix: 1.0,
                },
                BandParams {
                    kind: HarmonicType::Tube,
                    drive_db: 24.0,
                    mix: 1.0,
                },
            ],
            ..params()
        };
        let mut l = [0.0; 64];
        let mut r = [0.0; 64];
        for _ in 0..100 {
            for i in 0..64 {
                l[i] = 0.3 * (i as f32 * 0.1).sin();
                r[i] = -0.3 * (i as f32 * 0.13).cos();
            }
            dsp.process_stereo(&mut l, &mut r, &p);
            assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
        }
    }

    #[test]
    fn harmonic_models_are_consistent() {
        // ADAA needs F1' == f, or every curve aliases differently than its shape says.
        for kind in HarmonicType::ALL
            .into_iter()
            .filter(|k| *k != HarmonicType::Tape)
        {
            for x in [-2.0f32, -0.7, -0.2, 0.1, 0.5, 1.3, 2.5] {
                let h = 1e-3;
                let slope =
                    (table_at(table_f1(kind), x + h) - table_at(table_f1(kind), x - h)) / (2.0 * h);
                let f = table_at(table_f(kind), x);
                assert!(
                    (slope - f).abs() < 5e-3,
                    "{kind:?} at {x}: F1' {slope} vs f {f}"
                );
            }
        }
        // Every model stays finite at full drive, across host rates.
        for kind in HarmonicType::ALL {
            let mut dsp = SilkDsp::new(48_000.0, 64);
            let p = DspParams {
                bands: [
                    BandParams {
                        kind,
                        drive_db: 24.0,
                        mix: 1.0,
                    },
                    BandParams {
                        kind,
                        drive_db: 24.0,
                        mix: 1.0,
                    },
                    BandParams {
                        kind,
                        drive_db: 24.0,
                        mix: 1.0,
                    },
                ],
                ..params()
            };
            let mut l = [0.0f32; 64];
            let mut r = [0.0f32; 64];
            for block in 0..200 {
                for i in 0..64 {
                    l[i] = 0.9 * ((block * 64 + i) as f32 * 0.37).sin();
                    r[i] = -l[i];
                }
                dsp.process_stereo(&mut l, &mut r, &p);
                assert!(
                    l.iter().chain(r.iter()).all(|x| x.is_finite()),
                    "{kind:?} block {block}"
                );
            }
        }
    }

    #[test]
    fn wet_latency_matches_pdc() {
        // Host rates from 22.05 kHz to 192 kHz with full-scale noise must stay finite.
        for fs in [
            1_000.0f32, 1_234.57, 22_050.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0, 768_000.0,
        ] {
            let mut dsp = SilkDsp::new(fs, 64);
            let p = DspParams {
                smile: 1.0,
                air: 1.0,
                bands: [
                    BandParams {
                        kind: HarmonicType::Tube,
                        drive_db: 24.0,
                        mix: 1.0,
                    },
                    BandParams {
                        kind: HarmonicType::Tape,
                        drive_db: 24.0,
                        mix: 1.0,
                    },
                    BandParams {
                        kind: HarmonicType::DualTriode,
                        drive_db: 24.0,
                        mix: 1.0,
                    },
                ],
                ..params()
            };
            let mut s = 1u64;
            let mut l = [0.0f32; 64];
            let mut r = [0.0f32; 64];
            for block in 0..400 {
                for i in 0..64 {
                    s = s
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    l[i] = ((s >> 40) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0;
                    r[i] = -l[i];
                }
                dsp.process_stereo(&mut l, &mut r, &p);
                assert!(
                    l.iter().chain(r.iter()).all(|x| x.is_finite()),
                    "fs {fs} block {block}"
                );
            }
        }
        let mut dsp = SilkDsp::new(48_000.0, 512);
        let p = DspParams {
            bands: [
                BandParams {
                    kind: HarmonicType::Tape,
                    drive_db: 0.0,
                    mix: 0.0,
                },
                BandParams {
                    kind: HarmonicType::Tape,
                    drive_db: 0.0,
                    mix: 0.0,
                },
                BandParams {
                    kind: HarmonicType::Tape,
                    drive_db: 0.0,
                    mix: 0.0,
                },
            ],
            ..params()
        };
        let mut l = vec![0.0; 512];
        let mut r = vec![0.0; 512];
        l[0] = 1.0;
        r[0] = 1.0;
        dsp.process_stereo(&mut l, &mut r, &p);
        let peak = l
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .map(|(i, _)| i)
            .unwrap();
        println!("wet impulse peak at {peak}, PDC {PDC_SAMPLES}");
        assert!((peak as i32 - PDC_SAMPLES as i32).abs() <= 1, "peak {peak}");
    }

    #[test]
    fn bypass_is_delayed_dry() {
        let mut dsp = SilkDsp::new(48_000.0, 256);
        let p = DspParams {
            bypass: true,
            ..params()
        };
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        for i in 0..256 {
            l[i] = (i as f32 * 0.1).sin();
            r[i] = (i as f32 * 0.07).cos();
        }
        let orig_l = l.clone();
        let orig_r = r.clone();
        dsp.process_stereo(&mut l, &mut r, &p);
        for i in PDC_SAMPLES..256 {
            assert!((l[i] - orig_l[i - PDC_SAMPLES]).abs() < 1e-5);
            assert!((r[i] - orig_r[i - PDC_SAMPLES]).abs() < 1e-5);
        }
    }
}
