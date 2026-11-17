//! Run with `cargo test measure -- --ignored --nocapture`. Prints harmonic levels and an alias
//! proxy per model, and writes mono WAV renders to `renders/` for listening.
use crate::dsp::{BandParams, DspParams, SilkDsp};
use crate::HarmonicType;
use rustfft::{num_complex::Complex, FftPlanner};
use std::f32::consts::PI;

const FS: f32 = 48_000.0;
const WARM: usize = 4_096;
const N: usize = 16_384;

fn params(kind: HarmonicType, drive_db: f32) -> DspParams {
    let band = |kind| BandParams {
        kind,
        drive_db,
        mix: 1.0,
    };
    DspParams {
        bypass: false,
        mix: 1.0,
        smile: 0.0,
        air: 0.0,
        output_db: 0.0,
        bands: [band(kind), band(kind), band(kind)],
    }
}

fn run(x: &[f32], p: &DspParams) -> Vec<f32> {
    let mut dsp = SilkDsp::new(FS, 512);
    let mut out = Vec::with_capacity(x.len());
    for c in x.chunks(512) {
        let (mut l, mut r) = (c.to_vec(), c.to_vec());
        dsp.process_stereo(&mut l, &mut r, p);
        out.extend_from_slice(&l);
    }
    out
}

fn spectrum(y: &[f32]) -> Vec<f32> {
    let n = y.len();
    let mut buf: Vec<Complex<f32>> = y
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            // Blackman-Harris 4-term: about -92 dB sidelobes, so leakage does not hide the floor.
            let t = 2.0 * PI * i as f32 / n as f32;
            let w =
                0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos();
            Complex::new(s * w, 0.0)
        })
        .collect();
    FftPlanner::new().plan_fft_forward(n).process(&mut buf);
    buf[..n / 2].iter().map(|c| c.norm()).collect()
}

fn bin(hz: f32, n: usize) -> usize {
    (hz * n as f32 / FS).round() as usize
}

fn peak_near(s: &[f32], hz: f32) -> f32 {
    let k = bin(hz, N);
    s[k - 3..k + 4].iter().cloned().fold(0.0, f32::max)
}

fn alias_db(s: &[f32], f: f32) -> f32 {
    let mut masked = vec![false; s.len()];
    for m in 1..=10 {
        let hz = m as f32 * f;
        if hz >= FS / 2.0 {
            break;
        }
        let k = bin(hz, N);
        masked[k - 8..(k + 9).min(s.len())]
            .iter_mut()
            .for_each(|x| *x = true);
    }
    let worst = (0..s.len())
        .filter(|&k| k as f32 * FS / N as f32 <= 20_000.0 && !masked[k])
        .map(|k| s[k])
        .fold(0.0, f32::max);
    20.0 * (worst / peak_near(s, f)).log10()
}

fn write_wav(path: &std::path::Path, x: &[f32]) {
    let data_len = (x.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend(b"RIFF");
    b.extend((36 + data_len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend((FS as u32).to_le_bytes());
    b.extend((FS as u32 * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    for s in x {
        b.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

#[test]
#[ignore]
fn measure_and_render() {
    // Linear path gain: band mix 0, so the output is the crossover sum through the oversampler.
    let x: Vec<f32> = (0..WARM + N)
        .map(|i| 0.25 * (2.0 * PI * 1000.0 * i as f32 / FS).sin())
        .collect();
    let mut zero = params(HarmonicType::Tube, 0.0);
    for b in zero.bands.iter_mut() {
        b.mix = 0.0;
    }
    let y = run(&x, &zero);
    let rms = |v: &[f32]| (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt();
    println!(
        "linear gain 1 kHz: {:.4} (input rms {:.4})",
        rms(&y[WARM..]),
        rms(&x[WARM..])
    );
    // Level sweep for one type: harmonic balance should hold across input level.
    for amp in [0.03f32, 0.06, 0.125, 0.2, 0.25] {
        let x: Vec<f32> = (0..WARM + N)
            .map(|i| amp * (2.0 * PI * 1000.0 * i as f32 / FS).sin())
            .collect();
        let s = spectrum(&run(&x, &params(HarmonicType::Triode, 12.0))[WARM..]);
        let p1 = peak_near(&s, 1000.0);
        let db = |m: f32| 20.0 * (peak_near(&s, m * 1000.0) / p1).log10();
        println!(
            "sweep Triode amp {amp}: H2 {:.1} H3 {:.1} H2-H3 {:.1}",
            db(2.0),
            db(3.0),
            db(2.0) - db(3.0)
        );
    }
    // Plan budget: under 3 percent of one core for stereo at 48 kHz, 4x oversampling.
    let secs = 10.0f32;
    let x: Vec<f32> = (0..(FS * secs) as usize)
        .map(|i| 0.1 * (2.0 * PI * 440.0 * i as f32 / FS).sin())
        .collect();
    let p = params(HarmonicType::Tape, 12.0);
    let t0 = std::time::Instant::now();
    let _ = run(&x, &p);
    let used = t0.elapsed().as_secs_f32();
    println!(
        "cpu: {:.2} percent of one core, stereo, 48 kHz, all bands active",
        100.0 * used / secs
    );
    for kind in [HarmonicType::Tube, HarmonicType::Triode] {
        let t0 = std::time::Instant::now();
        let _ = run(&x, &params(kind, 12.0));
        println!(
            "cpu {kind:?}: {:.2} percent of one core",
            100.0 * t0.elapsed().as_secs_f32() / secs
        );
    }
}

#[test]
#[ignore]
fn measure_and_render_listening() {
    // Floor check: band mix 0 leaves only the crossover and oversampler path.
    let x: Vec<f32> = (0..WARM + N)
        .map(|i| 0.5 * (2.0 * PI * 10_000.0 * i as f32 / FS).sin())
        .collect();
    let mut zero = params(HarmonicType::Tube, 0.0);
    for b in zero.bands.iter_mut() {
        b.mix = 0.0;
    }
    let s = spectrum(&run(&x, &zero)[WARM..]);
    println!(
        "linear path floor, 10 kHz at -6 dBFS: alias proxy {:.1} dB",
        alias_db(&s, 10_000.0)
    );

    let kinds = HarmonicType::ALL;
    for kind in kinds {
        let x: Vec<f32> = (0..WARM + N)
            .map(|i| 0.125 * (2.0 * PI * 1000.0 * i as f32 / FS).sin())
            .collect();
        let s = spectrum(&run(&x, &params(kind, 12.0))[WARM..]);
        let p1 = peak_near(&s, 1000.0);
        let h: Vec<String> = (2..=5)
            .map(|m| {
                format!(
                    "H{m} {:.1}",
                    20.0 * (peak_near(&s, m as f32 * 1000.0) / p1).log10()
                )
            })
            .collect();
        println!("{kind:?} 1 kHz at -18 dBFS, drive 12 dB: {}", h.join(", "));

        let x: Vec<f32> = (0..WARM + N)
            .map(|i| 0.5 * (2.0 * PI * 10_000.0 * i as f32 / FS).sin())
            .collect();
        let s = spectrum(&run(&x, &params(kind, 12.0))[WARM..]);
        println!(
            "{kind:?} 10 kHz at -6 dBFS, drive 12 dB: alias proxy {:.1} dB",
            alias_db(&s, 10_000.0)
        );
    }

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("renders");
    std::fs::create_dir_all(&dir).unwrap();
    let chord: Vec<f32> = (0..2 * FS as usize)
        .map(|i| {
            let t = i as f32 / FS;
            0.1 * [110.0, 440.0, 1760.0, 7040.0]
                .iter()
                .map(|f| (2.0 * PI * f * t).sin())
                .sum::<f32>()
        })
        .collect();
    write_wav(&dir.join("dry.wav"), &chord);
    for kind in kinds {
        let name = format!("{kind:?}_12db").to_lowercase();
        write_wav(
            &dir.join(format!("{name}.wav")),
            &run(&chord, &params(kind, 12.0)),
        );
    }
    let preset = &crate::presets::PRESETS[0];
    let p = DspParams {
        bypass: false,
        mix: 1.0,
        smile: preset.smile,
        air: preset.air,
        output_db: 0.0,
        bands: [
            BandParams {
                kind: preset.lo.0,
                drive_db: preset.lo.1,
                mix: preset.lo.2,
            },
            BandParams {
                kind: preset.mid.0,
                drive_db: preset.mid.1,
                mix: preset.mid.2,
            },
            BandParams {
                kind: preset.hi.0,
                drive_db: preset.hi.1,
                mix: preset.hi.2,
            },
        ],
    };
    write_wav(&dir.join("silk_air_preset.wav"), &run(&chord, &p));
}
