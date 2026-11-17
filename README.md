# Silk

Silk is a three-band harmonic exciter for VST3 and CLAP. It adds tape, triode, dual triode and tube harmonics to three frequency bands, then applies a smile curve and an air shelf.

The static curves come from the Faust family in `tools/faust/curves.dsp`. The shipped DSP is a table-backed Rust port. Crossovers, 4x oversampling, Jiles-Atherton tape hysteresis, DC blocking and tone EQ run in Rust.

Latency is 47 samples. The plugin reports this value to the host.

## Build

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release -p xtask -- bundle silk --release
```

The bundles are in `target/bundled`.

```sh
rm -rf ~/Library/Audio/Plug-Ins/VST3/Silk.vst3
cp -R target/bundled/Silk.vst3 ~/Library/Audio/Plug-Ins/VST3/
pluginval --strictness-level 10 --validate target/bundled/Silk.vst3
clap-validator validate --only-failed target/bundled/Silk.clap
```

The standalone binary is `target/release/silk`.

## DSP

- Bands: low below 200 Hz, mid 200 Hz to 4 kHz, high above 4 kHz. Linkwitz-Riley 4th order with allpass compensation.
- Models: twenty-three character types per band (see the manual for the list). Tape uses Jiles-Atherton hysteresis. The other twenty-two are table-backed curves in `src/dsp/curves.rs`, each with a closed-form Faust definition and an ADAA integral.
- Oversampling: two cascaded 2x halfband FIR stages, 63 taps each, about -81 dB stopband.
- ADAA: first order on the table curves. The F1 table is the cumulative integral of the shipped curve.
- Tone: Smile adds a low shelf, a mid dip and a high shelf. Air adds a 12 kHz shelf.
- Mix: blends the processed band sum with the unprocessed band sum, so the phase shift of the crossover does not comb against the dry path.

## Curve regeneration

Faust is needed only to change the curve family.

```sh
python3 tools/gen_curves.py
```

This writes `src/dsp/curves.rs`. The plugin build does not call Faust.

## Status

- Unit tests cover silence, finite output, crossover sum, curve points, latency, bypass delay and preset ranges.
- Pending: alias measurement, harmonic profile checks, pluginval, clap-validator, Ableton load and listening.

## Limits

- No AU build. nice-plug exports VST3 and CLAP.
- No quality selector. Oversampling is fixed at 4x.
- No mid/side processing, external sidechain, preset file browser or spectrum analyzer.
