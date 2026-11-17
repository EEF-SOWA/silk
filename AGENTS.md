# Silk agent notes

- Build the bundle with `cargo run --release -p xtask -- bundle silk --release`. The release build can take over a minute, so poll the log instead of waiting in one call.
- Run `cargo test`, `cargo clippy --all-targets -- -D warnings`, `pluginval --strictness-level 10 --validate target/bundled/Silk.vst3`, and `clap-validator validate --only-failed target/bundled/Silk.clap` before reporting.
- Install by moving any old `~/Library/Audio/Plug-Ins/VST3/Silk.vst3` to `/tmp`, then copying the new bundle. Do not delete old bundles.
- For host checks use ableton-cli as in the global Audio plugins rules. The current test track is `5-Audio` with Silk loaded.
- Capture the plug-in window with `ableton-cli --output json screenshot --window Silk --path <png>` once the window is open in Live.
- Measurement and listening renders: `cargo test measure -- --ignored --nocapture` writes WAV files to `renders/`.
