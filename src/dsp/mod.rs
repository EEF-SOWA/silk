use std::sync::LazyLock;

use nice_plug::prelude::Enum;

use crate::HarmonicType;

mod curves;
mod halfband;

use curves::*;
use halfband::{CENTER, H};

pub const OS: usize = 4;
pub const PDC_SAMPLES: usize = 47;
const XFADE_SECONDS: f32 = 0.01;
const TONE_SECONDS: f32 = 0.03;

/// Host-rate sub-block size. Keeps all 4x oversampled scratch buffers L1-resident and ensures
/// recursive `f64` filter states are flushed well before they could ever reach subnormals.
const SUB_BLOCK: usize = 64;
const SUB_2X: usize = SUB_BLOCK * 2;
const SUB_OS: usize = SUB_BLOCK * OS;

pub fn db_to_gain(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

#[inline(always)]
fn flush(x: f64) -> f64 {
    if x.abs() < 1e-30 {
        0.0
    } else {
        x
    }
}

#[inline(always)]
fn flush2(x: [f64; 2]) -> [f64; 2] {
    [flush(x[0]), flush(x[1])]
}

/// Branchless clamp without `f64::clamp`'s runtime `lo <= hi` panic check; preserves NaN.
#[inline(always)]
fn clamp_fast(x: f64, lo: f64, hi: f64) -> f64 {
    let x = if x < lo { lo } else { x };
    if x > hi { hi } else { x }
}

#[derive(Clone, Copy, Default)]
pub struct DcBlocker {
    x1: [f64; 2],
    y1: [f64; 2],
    r: f64,
}

impl DcBlocker {
    fn new(fs: f32, hz: f32) -> Self {
        Self {
            x1: [0.0; 2],
            y1: [0.0; 2],
            r: (-2.0 * std::f64::consts::PI * hz as f64 / fs as f64).exp(),
        }
    }

    fn reset(&mut self) {
        self.x1 = [0.0; 2];
        self.y1 = [0.0; 2];
    }

    #[inline(always)]
    fn process_stereo(&mut self, x: [f64; 2]) -> [f64; 2] {
        let y = [
            x[0] - self.x1[0] + self.r * self.y1[0],
            x[1] - self.x1[1] + self.r * self.y1[1],
        ];
        self.x1 = x;
        self.y1 = y;
        y
    }

    fn flush_state(&mut self) {
        self.y1 = flush2(self.y1);
    }
}

const LANG_A1: f64 = 423.5161138797895;
const LANG_A2: f64 = 203.14558188836654;
const LANG_A3: f64 = 78.65665630423067;
const LANG_A4: f64 = 21.765588763954774;
const LANG_A5: f64 = 3.787573653349069;
const LANG_B0: f64 = 1270.5483416393686;
const LANG_B1: f64 = 609.4367456650996;
const LANG_B2: f64 = 321.03273217216474;
const LANG_B3: f64 = 104.60954009728228;
const LANG_B4: f64 = 26.563276384835742;
const LANG_B5: f64 = 4.787573653349069;

/// C^2-smooth minimax rational approximation of the Langevin function `coth(x) - 1/x` on
/// `(-inf, +inf)`. Exact `1/3` slope and zero curvature at 0, exact `1 - 1/|x|` asymptote,
/// max absolute error `8.25e-7` (-121.7 dB), all-positive denominator (`>= 1270.5`).
#[inline(always)]
fn langevin_fast(x: f64) -> f64 {
    let xc = clamp_fast(x, -1e15, 1e15);
    let u = xc.abs();
    let u2 = u * u;
    let u4 = u2 * u2;
    let num = (LANG_A1 + LANG_A2 * u) + (LANG_A3 + LANG_A4 * u) * u2 + (LANG_A5 + u) * u4;
    let den =
        (LANG_B0 + LANG_B1 * u) + (LANG_B2 + LANG_B3 * u) * u2 + ((LANG_B4 + LANG_B5 * u) + u2) * u4;
    (xc * num) / den
}

#[inline(always)]
fn langevin_fast_2(x: [f64; 2]) -> [f64; 2] {
    let xc = [clamp_fast(x[0], -1e15, 1e15), clamp_fast(x[1], -1e15, 1e15)];
    let u = [xc[0].abs(), xc[1].abs()];
    let u2 = [u[0] * u[0], u[1] * u[1]];
    let u4 = [u2[0] * u2[0], u2[1] * u2[1]];
    let p0 = [LANG_A1 + LANG_A2 * u[0], LANG_A1 + LANG_A2 * u[1]];
    let p1 = [LANG_A3 + LANG_A4 * u[0], LANG_A3 + LANG_A4 * u[1]];
    let p2 = [LANG_A5 + u[0], LANG_A5 + u[1]];
    let q0 = [LANG_B0 + LANG_B1 * u[0], LANG_B0 + LANG_B1 * u[1]];
    let q1 = [LANG_B2 + LANG_B3 * u[0], LANG_B2 + LANG_B3 * u[1]];
    let q2 = [
        (LANG_B4 + LANG_B5 * u[0]) + u2[0],
        (LANG_B4 + LANG_B5 * u[1]) + u2[1],
    ];
    let num = [
        xc[0] * (p0[0] + p1[0] * u2[0] + p2[0] * u4[0]),
        xc[1] * (p0[1] + p1[1] * u2[1] + p2[1] * u4[1]),
    ];
    let den = [
        q0[0] + q1[0] * u2[0] + q2[0] * u4[0],
        q0[1] + q1[1] * u2[1] + q2[1] * u4[1],
    ];
    [num[0] / den[0], num[1] / den[1]]
}

#[derive(Clone, Copy)]
struct TapeHysteresisStereo {
    m: [f64; 2],
    man_prev: [f64; 2],
    h_prev: [f64; 2],
    lp_z: [f64; 2],
    lp_a: f64,
}

impl TapeHysteresisStereo {
    const MS: f64 = 1.0;
    const A: f64 = 0.30;
    const INV_A: f64 = 1.0 / Self::A;
    const K: f64 = 0.15;
    const K_MIN: f64 = 0.05 * Self::K;
    const ALPHA: f64 = 0.10;
    const C: f64 = 0.20;
    const ONE_MINUS_C: f64 = 1.0 - Self::C;
    const BIAS: f64 = 0.14;
    const CHI: f64 = Self::MS / (3.0 * Self::A);
    const AC: f64 = Self::C * Self::CHI / (1.0 - Self::ALPHA * Self::C * Self::CHI);
    const INV_NORM: f64 = 1.0 / (1.0 + Self::AC);
    const OFFSET: f64 = Self::BIAS * Self::INV_NORM;
    const M_MAX: f64 = 2.0 * Self::MS;

    fn new(fs: f32) -> Self {
        let lp_a = 1.0 - (-2.0 * std::f64::consts::PI * 16_000.0 / fs as f64).exp();
        let mut h = Self {
            m: [0.0; 2],
            man_prev: [0.0; 2],
            h_prev: [0.0; 2],
            lp_z: [0.0; 2],
            lp_a,
        };
        h.prime();
        h
    }

    fn prime(&mut self) {
        self.h_prev = [Self::BIAS; 2];
        let man0 = Self::MS * langevin_fast(Self::BIAS * Self::INV_A);
        self.man_prev = [man0; 2];
    }

    fn reset(&mut self) {
        self.m = [0.0; 2];
        self.lp_z = [0.0; 2];
        self.prime();
    }

    #[inline(always)]
    fn step(&mut self, x: [f64; 2]) -> [f64; 2] {
        let h = [x[0] + Self::BIAS, x[1] + Self::BIAS];
        let he = [h[0] + Self::ALPHA * self.m[0], h[1] + Self::ALPHA * self.m[1]];
        let man = langevin_fast_2([he[0] * Self::INV_A, he[1] * Self::INV_A]);

        let d = [man[0] - self.m[0], man[1] - self.m[1]];
        let dh = [h[0] - self.h_prev[0], h[1] - self.h_prev[1]];
        let den_raw = [
            Self::K.copysign(dh[0]) - Self::ALPHA * d[0],
            Self::K.copysign(dh[1]) - Self::ALPHA * d[1],
        ];
        let den = [
            if den_raw[0].abs() < Self::K_MIN {
                Self::K_MIN.copysign(den_raw[0])
            } else {
                den_raw[0]
            },
            if den_raw[1].abs() < Self::K_MIN {
                Self::K_MIN.copysign(den_raw[1])
            } else {
                den_raw[1]
            },
        ];
        let rev = [
            Self::C * (man[0] - self.man_prev[0]),
            Self::C * (man[1] - self.man_prev[1]),
        ];
        let lim = [Self::ONE_MINUS_C * d[0], Self::ONE_MINUS_C * d[1]];
        let raw_irr = [lim[0] * dh[0] / den[0], lim[1] * dh[1] / den[1]];
        let lo = [
            if lim[0] < 0.0 { lim[0] } else { 0.0 },
            if lim[1] < 0.0 { lim[1] } else { 0.0 },
        ];
        let hi = [
            if lim[0] > 0.0 { lim[0] } else { 0.0 },
            if lim[1] > 0.0 { lim[1] } else { 0.0 },
        ];
        let irr = [
            clamp_fast(raw_irr[0], lo[0], hi[0]),
            clamp_fast(raw_irr[1], lo[1], hi[1]),
        ];
        let dm = [
            if dh[0] == 0.0 { 0.0 } else { irr[0] + rev[0] },
            if dh[1] == 0.0 { 0.0 } else { irr[1] + rev[1] },
        ];
        self.m = [
            clamp_fast(self.m[0] + dm[0], -Self::M_MAX, Self::M_MAX),
            clamp_fast(self.m[1] + dm[1], -Self::M_MAX, Self::M_MAX),
        ];
        self.man_prev = man;
        self.h_prev = h;
        let y = [
            (h[0] + self.m[0]) * Self::INV_NORM - Self::OFFSET,
            (h[1] + self.m[1]) * Self::INV_NORM - Self::OFFSET,
        ];
        self.lp_z = [
            self.lp_z[0] + (y[0] - self.lp_z[0]) * self.lp_a,
            self.lp_z[1] + (y[1] - self.lp_z[1]) * self.lp_a,
        ];
        self.lp_z
    }

    fn flush_state(&mut self) {
        self.m = flush2(self.m);
        self.lp_z = flush2(self.lp_z);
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

const LO_F64: f64 = LO as f64;
const HI_F64: f64 = HI as f64;
/// Table spacing. A power of two (`1 / 128`), so exact.
const STEP: f64 = (HI - LO) as f64 / (N - 1) as f64;
const INV_STEP: f64 = 1.0 / STEP;

#[inline]
fn table_at(table: &[f32; N], x: f32) -> f32 {
    let x = x.clamp(LO, HI);
    // Added in f64: `x + 16` in f32 rounds quiet samples off.
    let u = (x as f64 - LO_F64) * INV_STEP;
    let i = u as usize;
    if i >= N - 1 {
        table[N - 1]
    } else {
        let f = (u - i as f64) as f32;
        table[i] + (table[i + 1] - table[i]) * f
    }
}

/// One interval `[x_i, x_{i+1}]` of a curve's antiderivative `F1(x_i + t * STEP)`:
/// `f1 + t * (c1 + t * c2)`. Packed into 16 bytes so each lookup touches one cache line.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct CurveCell {
    f1: f64,
    c1: f32,
    c2: f32,
}

/// Packed antiderivative tables for every curve, indexed by `HarmonicType`.
/// `SilkDsp::new` forces initialization so the audio thread never allocates.
static CURVE_TABLES: LazyLock<Vec<[CurveCell; N - 1]>> = LazyLock::new(|| {
    HarmonicType::all()
        .map(|kind| {
            let f = table_f(kind);
            let mut sum = 0.0f64;
            let mut cells = [CurveCell {
                f1: 0.0,
                c1: 0.0,
                c2: 0.0,
            }; N - 1];
            for i in 0..N - 1 {
                let a = f[i] as f64;
                let b = f[i + 1] as f64;
                cells[i] = CurveCell {
                    f1: sum,
                    c1: (STEP * a) as f32,
                    c2: (0.5 * STEP * (b - a)) as f32,
                };
                sum += 0.5 * STEP * (a + b);
            }
            cells
        })
        .collect()
});

#[inline(always)]
fn integral_at_cells(cells: &[CurveCell; N - 1], x: f64) -> f64 {
    let u = (x - LO_F64) * INV_STEP;
    let i = (u as usize).min(N - 2);
    let t = u - i as f64;
    let c = &cells[i];
    c.f1 + t * (c.c1 as f64 + t * c.c2 as f64)
}

#[inline(always)]
fn table_at_cells(cells: &[CurveCell; N - 1], x: f64) -> f64 {
    let u = (x - LO_F64) * INV_STEP;
    let i = (u as usize).min(N - 2);
    let t = u - i as f64;
    let c = &cells[i];
    (c.c1 as f64 + 2.0 * t * c.c2 as f64) * INV_STEP
}

/// Editor preview: one sine cycle at `level` through a band's character, drive and mix.
/// Leaves out oversampling, ADAA and the DC blocker. Never called on the audio thread.
pub fn preview_cycle(kind: HarmonicType, drive_db: f32, mix: f32, level: f32, out: &mut [f32]) {
    let n = out.len();
    let drive = db_to_gain(drive_db);
    // Runs the tape model as if the cycle were a 1 kHz tone.
    let mut tape = TapeHysteresisStereo::new(n as f32 * 1000.0);
    // The first pass settles the tape loop, the second one is kept.
    for i in 0..2 * n {
        let x = level * (std::f32::consts::TAU * (i % n) as f32 / n as f32).sin();
        let wet = match kind {
            HarmonicType::Tape => tape.step([(x * drive) as f64; 2])[0] as f32,
            kind => table_at(table_f(kind), x * drive),
        } / drive;
        out[i % n] = x + (wet - x) * mix.clamp(0.0, 1.0);
    }
}

#[derive(Clone, Copy)]
struct ModelState {
    kind: HarmonicType,
    cells: &'static [CurveCell; N - 1],
    adaa_prev: [f64; 2],
    adaa_f1_prev: [f64; 2],
    tape: TapeHysteresisStereo,
    dc: DcBlocker,
}

impl ModelState {
    fn new(kind: HarmonicType, fs: f32) -> Self {
        let cells = &CURVE_TABLES[kind.to_index()];
        let f1_0 = integral_at_cells(cells, 0.0);
        Self {
            kind,
            cells,
            adaa_prev: [0.0; 2],
            adaa_f1_prev: [f1_0; 2],
            tape: TapeHysteresisStereo::new(fs),
            dc: DcBlocker::new(fs, 5.0),
        }
    }

    fn reset(&mut self) {
        self.adaa_prev = [0.0; 2];
        let f1_0 = integral_at_cells(self.cells, 0.0);
        self.adaa_f1_prev = [f1_0; 2];
        self.tape.reset();
        self.dc.reset();
    }

    /// Process a sub-block with constant drive (the common steady-state path).
    fn process_block_const(&mut self, buf: &mut [[f64; 2]], drive: f64, mix: f64) {
        let inv_drive = 1.0 / drive.max(1e-6);
        let m = mix.clamp(0.0, 1.0);
        if self.kind == HarmonicType::Tape {
            let mut tape = self.tape;
            let mut dc = self.dc;
            for s in buf.iter_mut() {
                let x = *s;
                let wet = tape.step([x[0] * drive, x[1] * drive]);
                let y = dc.process_stereo([wet[0] * inv_drive, wet[1] * inv_drive]);
                *s = [x[0] + (y[0] - x[0]) * m, x[1] + (y[1] - x[1]) * m];
            }
            tape.flush_state();
            dc.flush_state();
            self.tape = tape;
            self.dc = dc;
        } else {
            let cells = self.cells;
            let mut prev = self.adaa_prev;
            let mut f1_prev = self.adaa_f1_prev;
            let mut dc = self.dc;
            for s in buf.iter_mut() {
                let x = *s;
                let xc0 = (x[0] * drive).clamp(LO_F64, HI_F64);
                let xc1 = (x[1] * drive).clamp(LO_F64, HI_F64);
                let f1_0 = integral_at_cells(cells, xc0);
                let f1_1 = integral_at_cells(cells, xc1);
                let d0 = xc0 - prev[0];
                let d1 = xc1 - prev[1];
                let w = if d0.abs() >= 1e-6 && d1.abs() >= 1e-6 {
                    [(f1_0 - f1_prev[0]) / d0, (f1_1 - f1_prev[1]) / d1]
                } else {
                    [
                        if d0.abs() < 1e-6 {
                            table_at_cells(cells, 0.5 * (xc0 + prev[0]))
                        } else {
                            (f1_0 - f1_prev[0]) / d0
                        },
                        if d1.abs() < 1e-6 {
                            table_at_cells(cells, 0.5 * (xc1 + prev[1]))
                        } else {
                            (f1_1 - f1_prev[1]) / d1
                        },
                    ]
                };
                prev = [xc0, xc1];
                f1_prev = [f1_0, f1_1];
                let y = dc.process_stereo([w[0] * inv_drive, w[1] * inv_drive]);
                *s = [x[0] + (y[0] - x[0]) * m, x[1] + (y[1] - x[1]) * m];
            }
            dc.flush_state();
            self.adaa_prev = prev;
            self.adaa_f1_prev = f1_prev;
            self.dc = dc;
        }
    }

    #[inline(always)]
    fn process_sample(&mut self, x: [f64; 2], drive: f64) -> [f64; 2] {
        let inv_drive = 1.0 / drive.max(1e-6);
        let wet = if self.kind == HarmonicType::Tape {
            self.tape.step([x[0] * drive, x[1] * drive])
        } else {
            let cells = self.cells;
            let mut w = [0.0; 2];
            for ch in 0..2 {
                let xc = (x[ch] * drive).clamp(LO_F64, HI_F64);
                let f1 = integral_at_cells(cells, xc);
                let d = xc - self.adaa_prev[ch];
                w[ch] = if d.abs() < 1e-6 {
                    table_at_cells(cells, 0.5 * (xc + self.adaa_prev[ch]))
                } else {
                    (f1 - self.adaa_f1_prev[ch]) / d
                };
                self.adaa_prev[ch] = xc;
                self.adaa_f1_prev[ch] = f1;
            }
            w
        };
        self.dc
            .process_stereo([wet[0] * inv_drive, wet[1] * inv_drive])
    }

    fn flush_state(&mut self) {
        self.tape.flush_state();
        self.dc.flush_state();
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

    fn process_block(
        &mut self,
        buf: &mut [[f64; 2]],
        drive0: f32,
        drive_step: f32,
        mix0: f32,
        mix_step: f32,
    ) {
        if !self.use_prev && drive_step == 0.0 && mix_step == 0.0 {
            self.cur.process_block_const(buf, drive0 as f64, mix0 as f64);
            return;
        }
        let mut drive = drive0;
        let mut mix = mix0;
        for s in buf.iter_mut() {
            drive += drive_step;
            mix += mix_step;
            let x = *s;
            let wet = self.cur.process_sample(x, drive as f64);
            let wet = if self.use_prev {
                let old = self.prev.process_sample(x, drive as f64);
                let t = self.xfade.clamp(0.0, 1.0) as f64;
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
            let m = mix.clamp(0.0, 1.0) as f64;
            *s = [x[0] + (wet[0] - x[0]) * m, x[1] + (wet[1] - x[1]) * m];
        }
        self.cur.flush_state();
        if self.use_prev {
            self.prev.flush_state();
        }
    }
}

/// First half of the 32 symmetric non-zero even taps of the 63-tap halfband filter.
const HALF_EVEN: usize = 16;
const HIST_EVEN: usize = 31;
const HIST_CENTER: usize = 15;
const H_CENTER: f32 = H[CENTER];
const H_CENTER2: f32 = 2.0 * H[CENTER];

static HE: [f32; HALF_EVEN] = {
    let mut h = [0.0; HALF_EVEN];
    let mut i = 0;
    while i < HALF_EVEN {
        h[i] = H[2 * i];
        i += 1;
    }
    h
};

static HE2: [f32; HALF_EVEN] = {
    let mut h = [0.0; HALF_EVEN];
    let mut i = 0;
    while i < HALF_EVEN {
        h[i] = 2.0 * H[2 * i];
        i += 1;
    }
    h
};

/// 2x polyphase halfband upsampler using symmetric folded taps and 4-wide block accumulation.
#[derive(Clone, Copy)]
struct UpHalfBand {
    hist: [f32; HIST_EVEN],
}

impl Default for UpHalfBand {
    fn default() -> Self {
        Self {
            hist: [0.0; HIST_EVEN],
        }
    }
}

impl UpHalfBand {
    fn reset(&mut self) {
        self.hist = [0.0; HIST_EVEN];
    }

    fn process_block(&mut self, inp: &[f32], out: &mut [f32]) {
        let m = inp.len();
        debug_assert!(m <= SUB_2X);
        debug_assert!(out.len() >= 2 * m);

        let mut buf = [0.0f32; HIST_EVEN + SUB_2X];
        buf[..HIST_EVEN].copy_from_slice(&self.hist);
        buf[HIST_EVEN..HIST_EVEN + m].copy_from_slice(inp);

        let mut i = 0;
        while i + 4 <= m {
            let mut acc = [0.0f32; 4];
            for j in 0..HALF_EVEN {
                let c = HE2[j];
                let a = &buf[i + j..i + j + 4];
                let b = &buf[i + HIST_EVEN - j..i + HIST_EVEN - j + 4];
                for k in 0..4 {
                    acc[k] += c * (a[k] + b[k]);
                }
            }
            for k in 0..4 {
                out[2 * (i + k)] = acc[k];
                out[2 * (i + k) + 1] = H_CENTER2 * buf[i + 16 + k];
            }
            i += 4;
        }
        while i < m {
            let mut acc = 0.0f32;
            for j in 0..HALF_EVEN {
                acc += HE2[j] * (buf[i + j] + buf[i + HIST_EVEN - j]);
            }
            out[2 * i] = acc;
            out[2 * i + 1] = H_CENTER2 * buf[i + 16];
            i += 1;
        }

        self.hist.copy_from_slice(&buf[m..m + HIST_EVEN]);
    }
}

/// 2x polyphase halfband downsampler using symmetric folded taps and 4-wide block accumulation.
#[derive(Clone, Copy)]
struct DownHalfBand {
    even: [f32; HIST_CENTER],
    odd: [f32; HIST_EVEN],
}

impl Default for DownHalfBand {
    fn default() -> Self {
        Self {
            even: [0.0; HIST_CENTER],
            odd: [0.0; HIST_EVEN],
        }
    }
}

impl DownHalfBand {
    fn reset(&mut self) {
        self.even = [0.0; HIST_CENTER];
        self.odd = [0.0; HIST_EVEN];
    }

    fn process_block(&mut self, inp: &[f32], out: &mut [f32]) {
        let m = out.len();
        debug_assert!(m <= SUB_2X);
        debug_assert!(inp.len() >= 2 * m);

        let mut ev = [0.0f32; HIST_CENTER + SUB_2X];
        let mut od = [0.0f32; HIST_EVEN + SUB_2X];
        ev[..HIST_CENTER].copy_from_slice(&self.even);
        od[..HIST_EVEN].copy_from_slice(&self.odd);
        for i in 0..m {
            ev[HIST_CENTER + i] = inp[2 * i];
            od[HIST_EVEN + i] = inp[2 * i + 1];
        }

        let mut i = 0;
        while i + 4 <= m {
            let mut acc = [0.0f32; 4];
            for k in 0..4 {
                acc[k] = H_CENTER * ev[i + k];
            }
            for j in 0..HALF_EVEN {
                let c = HE[j];
                let a = &od[i + j..i + j + 4];
                let b = &od[i + HIST_EVEN - j..i + HIST_EVEN - j + 4];
                for k in 0..4 {
                    acc[k] += c * (a[k] + b[k]);
                }
            }
            out[i..i + 4].copy_from_slice(&acc);
            i += 4;
        }
        while i < m {
            let mut acc = H_CENTER * ev[i];
            for j in 0..HALF_EVEN {
                acc += HE[j] * (od[i + j] + od[i + HIST_EVEN - j]);
            }
            out[i] = acc;
            i += 1;
        }

        self.even.copy_from_slice(&ev[m..m + HIST_CENTER]);
        self.odd.copy_from_slice(&od[m..m + HIST_EVEN]);
    }
}

struct Oversampler4x {
    up1: [UpHalfBand; 2],
    up2: [UpHalfBand; 2],
    down2: [DownHalfBand; 2],
    down1: [DownHalfBand; 2],
}

impl Oversampler4x {
    fn new() -> Self {
        Self {
            up1: [UpHalfBand::default(); 2],
            up2: [UpHalfBand::default(); 2],
            down2: [DownHalfBand::default(); 2],
            down1: [DownHalfBand::default(); 2],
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
struct StereoBiquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: [f64; 2],
    z2: [f64; 2],
}

impl StereoBiquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            ..Default::default()
        }
    }

    fn set(&mut self, b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) {
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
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
        self.z1 = [0.0; 2];
        self.z2 = [0.0; 2];
    }

    #[inline(always)]
    fn step(&mut self, x: [f64; 2]) -> [f64; 2] {
        let y = [
            self.b0 * x[0] + self.z1[0],
            self.b0 * x[1] + self.z1[1],
        ];
        self.z1 = [
            self.b1 * x[0] - self.a1 * y[0] + self.z2[0],
            self.b1 * x[1] - self.a1 * y[1] + self.z2[1],
        ];
        self.z2 = [
            self.b2 * x[0] - self.a2 * y[0],
            self.b2 * x[1] - self.a2 * y[1],
        ];
        y
    }

    fn flush_state(&mut self) {
        self.z1 = flush2(self.z1);
        self.z2 = flush2(self.z2);
    }
}

struct Crossover {
    low1: StereoBiquad,
    low2: StereoBiquad,
    high1: StereoBiquad,
    high2: StereoBiquad,
    mid1: StereoBiquad,
    mid2: StereoBiquad,
    hi1: StereoBiquad,
    hi2: StereoBiquad,
    ap: StereoBiquad,
}

impl Crossover {
    fn new(fs: f32) -> Self {
        let mut c = Self {
            low1: StereoBiquad::identity(),
            low2: StereoBiquad::identity(),
            high1: StereoBiquad::identity(),
            high2: StereoBiquad::identity(),
            mid1: StereoBiquad::identity(),
            mid2: StereoBiquad::identity(),
            hi1: StereoBiquad::identity(),
            hi2: StereoBiquad::identity(),
            ap: StereoBiquad::identity(),
        };
        c.set(fs);
        c
    }

    fn set(&mut self, fs: f32) {
        let q = std::f32::consts::FRAC_1_SQRT_2;
        self.low1.lowpass(fs, 200.0, q);
        self.low2.lowpass(fs, 200.0, q);
        self.high1.highpass(fs, 200.0, q);
        self.high2.highpass(fs, 200.0, q);
        self.mid1.lowpass(fs, 4000.0, q);
        self.mid2.lowpass(fs, 4000.0, q);
        self.hi1.highpass(fs, 4000.0, q);
        self.hi2.highpass(fs, 4000.0, q);
        self.ap.allpass(fs, 4000.0, q);
    }

    fn reset(&mut self) {
        self.low1.reset();
        self.low2.reset();
        self.high1.reset();
        self.high2.reset();
        self.mid1.reset();
        self.mid2.reset();
        self.hi1.reset();
        self.hi2.reset();
        self.ap.reset();
    }

    /// Split stereo `inp[0..n]` into three phase-aligned stereo bands.
    /// Two register-friendly passes over the L1-resident sub-block avoid XMM register spills,
    /// and each LR4 pair shares its coefficients.
    fn process_block(&mut self, in_l: &[f32], in_r: &[f32], bands: &mut [[[f64; 2]; SUB_OS]; 3]) {
        let n = in_l.len();
        #[inline(always)]
        fn bq(c: &StereoBiquad, z1: &mut [f64; 2], z2: &mut [f64; 2], x: [f64; 2]) -> [f64; 2] {
            let y = [c.b0 * x[0] + z1[0], c.b0 * x[1] + z1[1]];
            let n1 = [
                c.b1 * x[0] - c.a1 * y[0] + z2[0],
                c.b1 * x[1] - c.a1 * y[1] + z2[1],
            ];
            let n2 = [c.b2 * x[0] - c.a2 * y[0], c.b2 * x[1] - c.a2 * y[1]];
            *z1 = n1;
            *z2 = n2;
            y
        }

        let lc = self.low1;
        let hc = self.high1;
        let ac = self.ap;
        let (mut lz1a, mut lz2a) = (self.low1.z1, self.low1.z2);
        let (mut lz1b, mut lz2b) = (self.low2.z1, self.low2.z2);
        let (mut az1, mut az2) = (self.ap.z1, self.ap.z2);
        let (mut hz1a, mut hz2a) = (self.high1.z1, self.high1.z2);
        let (mut hz1b, mut hz2b) = (self.high2.z1, self.high2.z2);
        for i in 0..n {
            let x = [in_l[i] as f64, in_r[i] as f64];
            let l = bq(&lc, &mut lz1a, &mut lz2a, x);
            let l = bq(&lc, &mut lz1b, &mut lz2b, l);
            bands[0][i] = bq(&ac, &mut az1, &mut az2, l);
            let h = bq(&hc, &mut hz1a, &mut hz2a, x);
            bands[1][i] = bq(&hc, &mut hz1b, &mut hz2b, h);
        }
        self.low1.z1 = flush2(lz1a);
        self.low1.z2 = flush2(lz2a);
        self.low2.z1 = flush2(lz1b);
        self.low2.z2 = flush2(lz2b);
        self.ap.z1 = flush2(az1);
        self.ap.z2 = flush2(az2);
        self.high1.z1 = flush2(hz1a);
        self.high1.z2 = flush2(hz2a);
        self.high2.z1 = flush2(hz1b);
        self.high2.z2 = flush2(hz2b);

        let mc = self.mid1;
        let tc = self.hi1;
        let (mut mz1a, mut mz2a) = (self.mid1.z1, self.mid1.z2);
        let (mut mz1b, mut mz2b) = (self.mid2.z1, self.mid2.z2);
        let (mut tz1a, mut tz2a) = (self.hi1.z1, self.hi1.z2);
        let (mut tz1b, mut tz2b) = (self.hi2.z1, self.hi2.z2);
        let [_, mid_buf, hi_buf] = bands;
        for (mid_s, hi_s) in mid_buf[..n].iter_mut().zip(&mut hi_buf[..n]) {
            let h = *mid_s;
            let m = bq(&mc, &mut mz1a, &mut mz2a, h);
            *mid_s = bq(&mc, &mut mz1b, &mut mz2b, m);
            let t = bq(&tc, &mut tz1a, &mut tz2a, h);
            *hi_s = bq(&tc, &mut tz1b, &mut tz2b, t);
        }
        self.mid1.z1 = flush2(mz1a);
        self.mid1.z2 = flush2(mz2a);
        self.mid2.z1 = flush2(mz1b);
        self.mid2.z2 = flush2(mz2b);
        self.hi1.z1 = flush2(tz1a);
        self.hi1.z2 = flush2(tz2a);
        self.hi2.z1 = flush2(tz1b);
        self.hi2.z2 = flush2(tz2b);
    }

    #[cfg(test)]
    fn process(&mut self, x: [f32; 2]) -> [[f32; 2]; 3] {
        let x = [x[0] as f64, x[1] as f64];
        let l = self.ap.step(self.low2.step(self.low1.step(x)));
        let h = self.high2.step(self.high1.step(x));
        let m = self.mid2.step(self.mid1.step(h));
        let t = self.hi2.step(self.hi1.step(h));
        [l, m, t].map(|v| [v[0] as f32, v[1] as f32])
    }
}

struct Tone {
    low: StereoBiquad,
    mid: StereoBiquad,
    high: StereoBiquad,
    air: StereoBiquad,
    last_smile: f32,
    last_air: f32,
}

impl Tone {
    fn new(fs: f32) -> Self {
        let mut t = Self {
            low: StereoBiquad::identity(),
            mid: StereoBiquad::identity(),
            high: StereoBiquad::identity(),
            air: StereoBiquad::identity(),
            last_smile: f32::NAN,
            last_air: f32::NAN,
        };
        t.set(fs, 0.0, 0.0);
        t
    }

    fn set(&mut self, fs: f32, smile: f32, air: f32) {
        if (smile - self.last_smile).abs() <= 1e-7 && (air - self.last_air).abs() <= 1e-7 {
            return;
        }
        self.last_smile = smile;
        self.last_air = air;
        let q = 0.707;
        // Shelf corners above Nyquist give bad coefficients at low host rates.
        let top = 0.45 * fs;
        self.low.low_shelf(fs, 100.0f32.min(top), q, 4.0 * smile);
        self.mid.peaking(fs, 1000.0, 0.9, -3.0 * smile);
        self.high.high_shelf(fs, 8000.0f32.min(top), q, 4.0 * smile);
        self.air.high_shelf(fs, 12000.0f32.min(top), q, 6.0 * air);
    }

    fn reset(&mut self) {
        self.low.reset();
        self.mid.reset();
        self.high.reset();
        self.air.reset();
    }

    #[inline(always)]
    fn step(&mut self, x: [f64; 2]) -> [f64; 2] {
        let y = self.low.step(x);
        let y = self.mid.step(y);
        let y = self.high.step(y);
        self.air.step(y)
    }

    fn flush_state(&mut self) {
        self.low.flush_state();
        self.mid.flush_state();
        self.high.flush_state();
        self.air.flush_state();
    }
}

struct DelayLine {
    buf: [f32; PDC_SAMPLES],
    pos: usize,
}

impl DelayLine {
    fn new() -> Self {
        Self {
            buf: [0.0; PDC_SAMPLES],
            pos: 0,
        }
    }

    fn clear(&mut self) {
        self.buf = [0.0; PDC_SAMPLES];
        self.pos = 0;
    }

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.buf[self.pos];
        self.buf[self.pos] = x;
        self.pos += 1;
        if self.pos == PDC_SAMPLES {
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
    out_dc: DcBlocker,
    dry: [DelayLine; 2],
    drive: [f32; 3],
    band_mix: [f32; 3],
    smile: f32,
    air: f32,
    out_gain: f32,
    mix: f32,
    /// 0 is processed, 1 is bypassed; in between during the crossfade.
    bypass: f32,
    /// Nothing played since `prepare` or `reset`: the next block starts on its settings.
    fresh: bool,
}

impl SilkDsp {
    pub fn new(fs: f32, max_block: usize) -> Self {
        LazyLock::force(&CURVE_TABLES);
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
            out_dc: DcBlocker::new(fs, 5.0),
            dry: [DelayLine::new(), DelayLine::new()],
            drive: [db_to_gain(6.0), db_to_gain(4.0), db_to_gain(8.0)],
            band_mix: [0.35, 0.25, 0.45],
            smile: 0.30,
            air: 0.25,
            out_gain: 1.0,
            mix: 1.0,
            bypass: 0.0,
            fresh: true,
        };
        dsp.prepare(fs, max_block);
        dsp
    }

    pub fn prepare(&mut self, fs: f32, _max_block: usize) {
        self.fs = fs;
        let os_fs = fs * OS as f32;
        self.os.reset();
        self.crossover = Crossover::new(os_fs);
        self.tone = Tone::new(fs);
        self.out_dc = DcBlocker::new(fs, 5.0);
        self.dry = [DelayLine::new(), DelayLine::new()];
        for (band, kind) in self.bands.iter_mut().zip([
            HarmonicType::Tube,
            HarmonicType::Triode,
            HarmonicType::Tape,
        ]) {
            *band = Band::new(kind, os_fs);
        }
        self.fresh = true;
    }

    pub fn reset(&mut self) {
        self.os.reset();
        self.crossover.reset();
        for b in &mut self.bands {
            b.reset();
        }
        self.tone.reset();
        self.out_dc.reset();
        for d in &mut self.dry {
            d.clear();
        }
        self.fresh = true;
    }

    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32], p: &DspParams) {
        let n = left.len().min(right.len());
        if n == 0 {
            return;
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
        let target_bypass = if p.bypass { 1.0 } else { 0.0 };

        let os_fs = self.fs * OS as f32;
        if self.fresh {
            self.fresh = false;
            for (band, want) in self.bands.iter_mut().zip(&p.bands) {
                *band = Band::new(want.kind, os_fs);
            }
            self.drive = target_drive;
            self.band_mix = target_mix;
            self.smile = target_smile;
            self.air = target_air;
            self.out_gain = target_out;
            self.mix = target_global;
            self.bypass = target_bypass;
        }
        for (band, want) in self.bands.iter_mut().zip(&p.bands) {
            band.set_kind(want.kind, os_fs);
        }

        // Tone coefficients change once per block, at the same speed for every block size.
        let glide = 1.0 - (-(n as f32) / (TONE_SECONDS * self.fs)).exp();
        self.smile += (target_smile - self.smile) * glide;
        self.air += (target_air - self.air) * glide;
        self.tone.set(self.fs, self.smile, self.air);

        let inv_n4 = 1.0 / (n * OS) as f32;
        let inv_n = 1.0 / n as f32;
        let drive_step = [
            (target_drive[0] - self.drive[0]) * inv_n4,
            (target_drive[1] - self.drive[1]) * inv_n4,
            (target_drive[2] - self.drive[2]) * inv_n4,
        ];
        let bmix_step = [
            (target_mix[0] - self.band_mix[0]) * inv_n4,
            (target_mix[1] - self.band_mix[1]) * inv_n4,
            (target_mix[2] - self.band_mix[2]) * inv_n4,
        ];
        let global_step = (target_global - self.mix) * inv_n4;
        let out_step = (target_out - self.out_gain) * inv_n;
        let fade_step = 1.0 / (XFADE_SECONDS * self.fs);

        let mut tmp2 = [0.0f32; SUB_2X];
        let mut tmp4 = [[0.0f32; SUB_OS]; 2];
        let mut host = [[0.0f32; SUB_BLOCK]; 2];
        let mut band_buf = [[[0.0f64; 2]; SUB_OS]; 3];
        let mut dry_buf = [[0.0f64; 2]; SUB_OS];

        let mut offset = 0;
        while offset < n {
            let m = (n - offset).min(SUB_BLOCK);
            let m2 = m * 2;
            let m4 = m * 4;
            let os_offset = (offset * OS) as f32;

            // Upsample 1x -> 2x -> 4x.
            self.os.up1[0].process_block(&left[offset..offset + m], &mut tmp2[..m2]);
            self.os.up2[0].process_block(&tmp2[..m2], &mut tmp4[0][..m4]);
            self.os.up1[1].process_block(&right[offset..offset + m], &mut tmp2[..m2]);
            self.os.up2[1].process_block(&tmp2[..m2], &mut tmp4[1][..m4]);

            // Split into three phase-aligned stereo bands.
            self.crossover
                .process_block(&tmp4[0][..m4], &tmp4[1][..m4], &mut band_buf);

            let full_wet = self.mix == 1.0 && target_global == 1.0;
            if !full_wet {
                for i in 0..m4 {
                    dry_buf[i] = [
                        band_buf[0][i][0] + band_buf[1][i][0] + band_buf[2][i][0],
                        band_buf[0][i][1] + band_buf[1][i][1] + band_buf[2][i][1],
                    ];
                }
            }

            // Saturate bands. When all three bands run steady-state Tape, interleave them in a
            // separate helper so their independent division chains overlap without bloating this
            // function's register allocation for non-Tape paths.
            if (0..3).all(|b| {
                !self.bands[b].use_prev
                    && self.bands[b].cur.kind == HarmonicType::Tape
                    && drive_step[b] == 0.0
                    && bmix_step[b] == 0.0
            }) {
                process_three_tape_bands(
                    &mut self.bands,
                    &mut band_buf,
                    m4,
                    self.drive,
                    self.band_mix,
                );
            } else {
                for b in 0..3 {
                    let d0 = self.drive[b] + drive_step[b] * os_offset;
                    let m0 = self.band_mix[b] + bmix_step[b] * os_offset;
                    self.bands[b].process_block(
                        &mut band_buf[b][..m4],
                        d0,
                        drive_step[b],
                        m0,
                        bmix_step[b],
                    );
                }
            }

            // Recombine bands and apply global wet/dry mix.
            if full_wet {
                for i in 0..m4 {
                    tmp4[0][i] = (band_buf[0][i][0] + band_buf[1][i][0] + band_buf[2][i][0]) as f32;
                    tmp4[1][i] = (band_buf[0][i][1] + band_buf[1][i][1] + band_buf[2][i][1]) as f32;
                }
            } else {
                let mut g = self.mix + global_step * os_offset;
                for i in 0..m4 {
                    g += global_step;
                    let gm = g as f64;
                    let s0 = band_buf[0][i][0] + band_buf[1][i][0] + band_buf[2][i][0];
                    let s1 = band_buf[0][i][1] + band_buf[1][i][1] + band_buf[2][i][1];
                    tmp4[0][i] = (dry_buf[i][0] + (s0 - dry_buf[i][0]) * gm) as f32;
                    tmp4[1][i] = (dry_buf[i][1] + (s1 - dry_buf[i][1]) * gm) as f32;
                }
            }

            // Downsample 4x -> 2x -> 1x.
            self.os.down2[0].process_block(&tmp4[0][..m4], &mut tmp2[..m2]);
            self.os.down1[0].process_block(&tmp2[..m2], &mut host[0][..m]);
            self.os.down2[1].process_block(&tmp4[1][..m4], &mut tmp2[..m2]);
            self.os.down1[1].process_block(&tmp2[..m2], &mut host[1][..m]);

            // Host-rate tone, output DC blocker, output gain, and bypass crossfade.
            let mut out_gain = self.out_gain + out_step * offset as f32;
            for i in 0..m {
                out_gain += out_step;
                let g = out_gain as f64;
                let wet = self.tone.step([host[0][i] as f64, host[1][i] as f64]);
                let wet = self.out_dc.process_stereo(wet);
                let wet = [(wet[0] * g) as f32, (wet[1] * g) as f32];
                let dry = [
                    self.dry[0].process(left[offset + i]),
                    self.dry[1].process(right[offset + i]),
                ];
                self.bypass += (target_bypass - self.bypass).clamp(-fade_step, fade_step);
                left[offset + i] = wet[0] * (1.0 - self.bypass) + dry[0] * self.bypass;
                right[offset + i] = wet[1] * (1.0 - self.bypass) + dry[1] * self.bypass;
            }
            self.tone.flush_state();
            self.out_dc.flush_state();

            offset += m;
        }

        self.drive = target_drive;
        self.band_mix = target_mix;
        self.out_gain = target_out;
        self.mix = target_global;

        // One NaN from the host would stay in the filters for good.
        if !left[..n].iter().chain(&right[..n]).all(|x| x.is_finite()) {
            left[..n].fill(0.0);
            right[..n].fill(0.0);
            self.reset();
        }
    }
}

#[inline(never)]
fn process_three_tape_bands(
    bands: &mut [Band; 3],
    band_buf: &mut [[[f64; 2]; SUB_OS]; 3],
    m4: usize,
    drive: [f32; 3],
    band_mix: [f32; 3],
) {
    let dr = [drive[0] as f64, drive[1] as f64, drive[2] as f64];
    let inv = dr.map(|d| 1.0 / d.max(1e-6));
    let bm = [
        band_mix[0].clamp(0.0, 1.0) as f64,
        band_mix[1].clamp(0.0, 1.0) as f64,
        band_mix[2].clamp(0.0, 1.0) as f64,
    ];
    let mut t0 = bands[0].cur.tape;
    let mut t1 = bands[1].cur.tape;
    let mut t2 = bands[2].cur.tape;
    let mut d0 = bands[0].cur.dc;
    let mut d1 = bands[1].cur.dc;
    let mut d2 = bands[2].cur.dc;
    let [b0, b1, b2] = band_buf;
    for ((s0, s1), s2) in b0[..m4]
        .iter_mut()
        .zip(&mut b1[..m4])
        .zip(&mut b2[..m4])
    {
        let (x0, x1, x2) = (*s0, *s1, *s2);
        let w0 = t0.step([x0[0] * dr[0], x0[1] * dr[0]]);
        let w1 = t1.step([x1[0] * dr[1], x1[1] * dr[1]]);
        let w2 = t2.step([x2[0] * dr[2], x2[1] * dr[2]]);
        let y0 = d0.process_stereo([w0[0] * inv[0], w0[1] * inv[0]]);
        let y1 = d1.process_stereo([w1[0] * inv[1], w1[1] * inv[1]]);
        let y2 = d2.process_stereo([w2[0] * inv[2], w2[1] * inv[2]]);
        *s0 = [
            x0[0] + (y0[0] - x0[0]) * bm[0],
            x0[1] + (y0[1] - x0[1]) * bm[0],
        ];
        *s1 = [
            x1[0] + (y1[0] - x1[0]) * bm[1],
            x1[1] + (y1[1] - x1[1]) * bm[1],
        ];
        *s2 = [
            x2[0] + (y2[0] - x2[0]) * bm[2],
            x2[1] + (y2[1] - x2[1]) * bm[2],
        ];
    }
    t0.flush_state();
    t1.flush_state();
    t2.flush_state();
    d0.flush_state();
    d1.flush_state();
    d2.flush_state();
    bands[0].cur.tape = t0;
    bands[1].cur.tape = t1;
    bands[2].cur.tape = t2;
    bands[0].cur.dc = d0;
    bands[1].cur.dc = d1;
    bands[2].cur.dc = d2;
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
        for kind in HarmonicType::all() {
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
    fn curves_match_known_points() {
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
        for kind in HarmonicType::all().filter(|k| *k != HarmonicType::Tape) {
            let (f, cells) = (table_f(kind), &CURVE_TABLES[kind.to_index()]);
            for x in [-2.0f32, -0.7, -0.2, 0.1, 0.5, 1.3, 2.5] {
                let h = 1e-3f64;
                let (lo, hi) = (x as f64 - h, x as f64 + h);
                let slope = (integral_at_cells(cells, hi) - integral_at_cells(cells, lo))
                    / (hi - lo);
                let y = table_at(f, x) as f64;
                assert!(
                    (slope - y).abs() < 1e-3,
                    "{kind:?} at {x}: F1' {slope} vs f {y}"
                );
            }
        }
        // Every model stays finite at full drive, across host rates.
        for kind in HarmonicType::all() {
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

    /// Runs blocks of a sine through `dsp`, with `p` chosen per block, and returns the left output.
    fn play(
        dsp: &mut SilkDsp,
        amp: f32,
        hz: f32,
        blocks: usize,
        p: impl Fn(usize) -> DspParams,
    ) -> Vec<f32> {
        let mut out = Vec::new();
        for b in 0..blocks {
            let mut l: Vec<f32> = (0..500)
                .map(|i| amp * (std::f32::consts::TAU * hz * (b * 500 + i) as f32 / 48_000.0).sin())
                .collect();
            let mut r = l.clone();
            dsp.process_stereo(&mut l, &mut r, &p(b));
            out.extend(l);
        }
        out
    }

    fn all_bands(kind: HarmonicType, drive_db: f32) -> DspParams {
        let band = || BandParams {
            kind,
            drive_db,
            mix: 1.0,
        };
        DspParams {
            bands: [band(), band(), band()],
            ..params()
        }
    }

    #[test]
    fn quiet_sines_stay_clean() {
        for kind in HarmonicType::all().filter(|k| *k != HarmonicType::Tape) {
            let cells = &CURVE_TABLES[kind.to_index()];
            for amp in [1e-4f32, 1e-3, 1e-2] {
                let mut prev = 0.0f64;
                let mut f1_prev = integral_at_cells(cells, 0.0);
                let (mut err, mut sig) = (0.0f64, 0.0f64);
                for i in 0..20_000 {
                    let x = (amp * (std::f32::consts::TAU * i as f32 / 1920.0).sin()) as f64;
                    let mid = table_at(table_f(kind), (0.5 * (x + prev)) as f32) as f64;
                    let f1 = integral_at_cells(cells, x);
                    let d = x - prev;
                    let y = if d.abs() < 1e-6 {
                        table_at_cells(cells, 0.5 * (x + prev))
                    } else {
                        (f1 - f1_prev) / d
                    };
                    prev = x;
                    f1_prev = f1;
                    err += (y - mid).powi(2);
                    sig += mid * mid;
                }
                assert!(
                    err < sig * 1e-5,
                    "{kind:?} at {amp}: error {err}, signal {sig}"
                );
            }
        }
    }

    #[test]
    fn bypass_switch_does_not_click() {
        let mut dsp = SilkDsp::new(48_000.0, 500);
        let y = play(&mut dsp, 0.25, 110.0, 40, |b| DspParams {
            bypass: b % 8 >= 4,
            ..all_bands(HarmonicType::Tape, 6.0)
        });
        let step = y
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(step < 0.02, "step {step}");
    }

    #[test]
    fn langevin_fast_matches_exact() {
        let exact = |x: f64| {
            let ax = x.abs();
            if ax < 0.1 {
                x / 3.0 + x * x * x * (-1.0 / 45.0 + x * x * (2.0 / 945.0))
            } else {
                let t = (-2.0 * ax).exp();
                ((1.0 + t) / (1.0 - t)) * x.signum() - 1.0 / x
            }
        };
        assert_eq!(langevin_fast(0.0), 0.0);
        for &x in &[
            -100.0, -20.0, -5.0, -1.0, -0.3, -1e-4, 1e-4, 0.3, 1.0, 5.0, 20.0, 100.0,
        ] {
            let err = (langevin_fast(x) - exact(x)).abs();
            assert!(err < 1e-6, "x={x}: err={err}");
        }
    }

    #[test]
    fn recovers_from_a_nan_sample() {
        for p in [params(), all_bands(HarmonicType::Tape, 12.0)] {
            let mut dsp = SilkDsp::new(48_000.0, 500);
            let (mut l, mut r) = ([0.0f32; 500], [0.0f32; 500]);
            l[499] = f32::NAN;
            dsp.process_stereo(&mut l, &mut r, &p);
            let y = play(&mut dsp, 0.25, 440.0, 10, |_| params());
            assert!(y.iter().all(|x| x.is_finite()));
            assert!(y[4000..].iter().any(|x| x.abs() > 0.1));
        }
    }

    #[test]
    fn first_block_uses_the_saved_settings() {
        let p = |_| DspParams {
            smile: 1.0,
            ..all_bands(HarmonicType::HardClip, 24.0)
        };
        let mut fresh = SilkDsp::new(48_000.0, 500);
        let mut settled = SilkDsp::new(48_000.0, 500);
        play(&mut settled, 0.0, 110.0, 100, p);
        let a = play(&mut fresh, 0.25, 110.0, 4, p);
        let b = play(&mut settled, 0.25, 110.0, 4, p);
        for (i, (a, b)) in a.iter().zip(&b).enumerate() {
            assert!((a - b).abs() < 1e-3, "sample {i}: {a} vs {b}");
        }
    }
}
