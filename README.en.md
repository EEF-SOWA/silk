# Silk

[한국어](README.md) | **English**

Silk is a three-band harmonic exciter by EON Audio, for VST3 and CLAP. It splits the signal into low, mid and high bands, runs each band through one of 23 saturation characters, then adds a smile curve and an air shelf.

![Silk editor: threads of a sine shaped by each band, with drive and mix knobs, tone, output and peak meter](docs/silk-ui.png)

*The screenshot is rendered by the plugin's own UI code, with the default preset and sample meter levels.*

## Download

**[Get the latest release](https://github.com/EEF-SOWA/silk/releases/latest)**

- **macOS** (Apple silicon): `Silk-macOS.zip` (VST3, CLAP, standalone app). Copy `.vst3` to `~/Library/Audio/Plug-Ins/VST3/`, `.clap` to `~/Library/Audio/Plug-Ins/CLAP/` and `.app` to `/Applications/`.
- **Windows x64**: `Silk-Windows-x64.zip`. Copy `.vst3` to `C:\Program Files\Common Files\VST3\` and `.clap` to `C:\Program Files\Common Files\CLAP\`; the `.exe` runs without installing. Not yet tested in a Windows host.

The macOS builds are ad-hoc signed and not notarized, so macOS may block them at first. `INSTALL.txt` in the ZIP has the fix and all install paths.

Version 0.1.0.

## Features

- **Three bands**: low below 200 Hz, mid from 200 Hz to 4 kHz, high above 4 kHz. Each has its own character, drive and mix.
- **23 characters**: tape, triode, tube, transformer, germanium, sine fold and more. [MANUAL.md](MANUAL.md) describes each one.
- **Thread display**: a sine at eight levels, drawn through each band's real curve with its current drive and mix. The dashed line is the dry signal. It shows the settings, not the incoming audio.
- **Tone**: Smile lifts both ends and dips the middle. Air adds a high shelf.
- **Six presets**: Silk Air, Smile Curve, Tape Glue, Triode Warm, Dual Drive and Tube Heat. The matching preset stays lit until you change a value it sets.
- **Peak meter**: left and right peaks with peak hold and a clip lamp that stays on until you click it.
- **Latency-matched bypass**: 47 samples in both states, reported to the host.

## Controls

| Control | Range | Default | Function |
| --- | --- | --- | --- |
| Character (per band) | 23 types | Tube, Triode, Tape | Saturation curve |
| DRIVE (per band) | 0 to 24 dB | 6, 4, 8 dB | Level into the curve, with matching gain taken off after it |
| MIX (per band) | 0 to 100 % | 35, 25, 45 % | Shaped signal against the clean band |
| SMILE | 0 to 100 % | 30 % | Up to +4 dB at 100 Hz, -3 dB at 1 kHz, +4 dB at 8 kHz |
| AIR | 0 to 100 % | 25 % | Up to +6 dB high shelf at 12 kHz |
| MASTER MIX | 0 to 100 % | 100 % | Processed bands against the clean band sum. The host lists it as `Mix` |
| OUTPUT | -12 to +12 dB | 0 dB | Output trim |
| BYPASS | on, off | off | Passes the input through, delayed by 47 samples |

Drag a knob up or down, and hold Shift for fine moves. Double-click it, or Ctrl-click (Cmd-click on macOS), to reset it. Click a knob to use the arrow keys, or click its value to type one.

## DSP

- **Crossover**: 4th-order Linkwitz-Riley with allpass compensation. The mixes blend against the crossover's own output, so its phase shift does not comb against the dry path.
- **Characters**: Tape is a Jiles-Atherton hysteresis model. The other 22 are lookup tables with first-order antiderivative antialiasing (ADAA).
- **Oversampling**: fixed 4x, two cascaded halfband FIR stages of 63 taps each.
- **DC**: blocked after each band's curve and at the output.

## Formats

- VST3, CLAP and a standalone binary, stereo in and out.
- macOS is the development platform. Windows builds and Linux hosts are untested.
- There is no AU build.

## Build and test

You need a stable Rust toolchain.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release -p xtask -- bundle silk --release
```

The bundles are written to `target/bundled`. To install the VST3 on macOS, move any older copy out of the way first:

```sh
mv ~/Library/Audio/Plug-Ins/VST3/Silk.vst3 /tmp/
cp -R target/bundled/Silk.vst3 ~/Library/Audio/Plug-Ins/VST3/
```

To validate the bundles with [pluginval](https://github.com/Tracktion/pluginval) and [clap-validator](https://github.com/free-audio/clap-validator):

```sh
pluginval --strictness-level 10 --validate target/bundled/Silk.vst3
clap-validator validate --only-failed target/bundled/Silk.clap
```

On Linux, the build needs the development packages for ALSA, JACK, X11, XCB, Xcursor, xkbcommon and OpenGL.

To redraw the screenshot, run this. It needs no window or GPU, and also writes review images to `target/ui`:

```sh
cargo test --lib render_ui -- --ignored
```

The curve tables in `src/dsp/curves.rs` are generated from `tools/faust/curves.dsp`. Only changing the curves needs Faust: run `python3 tools/gen_curves.py`.

## Validation

| Check | Status |
| --- | --- |
| Unit tests: silence, finite output, crossover sum, curve points, latency, bypass delay, presets, editor layout and input | Pass (macOS arm64 & Linux x86_64: 17 passed, 6 ignored) |
| `cargo clippy --all-targets -- -D warnings` | Pass (macOS arm64 & Linux x86_64) |
| `pluginval --strictness-level 10` (VST3) | Pass (macOS arm64) |
| `clap-validator` (CLAP) | Pass (macOS arm64: 34 passed, 0 failed, 10 skipped) |
| Loading in a DAW, and listening | Not confirmed on this version |

## Known limitations

- Oversampling has no quality selector.
- There is no mid/side mode, external sidechain, user preset browser or spectrum analyzer.
- The window has a fixed size of 960 by 600.

## License

Silk is licensed under the ISC License; see [LICENSE](LICENSE) (also declared in `Cargo.toml`). The bundled fonts, Barlow Condensed, Inter and JetBrains Mono, are under the SIL Open Font License 1.1; their license texts are in `assets/fonts`.
