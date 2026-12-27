# Silk

**한국어** | [English](README.en.md)

Silk는 EON Audio의 VST3 및 CLAP용 3밴드 하모닉 익사이터(harmonic exciter)입니다. 입력 신호를 low, mid, high 대역으로 분할해 각 대역을 23가지 새추레이션 캐릭터 중 하나로 처리한 뒤, 스마일 커브(smile curve)와 에어 셸프(air shelf)를 더합니다.

![Silk 에디터: 각 대역의 커브로 변형된 사인파 스레드, Drive와 Mix 노브, 톤, 출력 및 피크 미터](docs/silk-ui.png)

*이 스크린샷은 기본 프리셋과 샘플 미터 레벨을 적용해 플러그인 자체 UI 코드로 렌더링한 이미지입니다.*

## 다운로드

**[최신 릴리스 받기](https://github.com/EEF-SOWA/silk/releases/latest)**

- **macOS**(Apple silicon): `Silk-macOS.zip` (VST3, CLAP, 스탠드얼론 앱). `.vst3`는 `~/Library/Audio/Plug-Ins/VST3/`, `.clap`은 `~/Library/Audio/Plug-Ins/CLAP/`, `.app`은 `/Applications/`에 복사하세요.
- **Windows x64**: `Silk-Windows-x64.zip`. `.vst3`는 `C:\Program Files\Common Files\VST3\`, `.clap`은 `C:\Program Files\Common Files\CLAP\`에 복사하세요. `.exe`는 설치 없이 바로 실행할 수 있습니다. 아직 Windows 호스트에서 테스트하지 않았습니다.

macOS 빌드는 ad-hoc 서명만 되어 있고 공증되지 않아 처음에 차단될 수 있습니다. 해결 방법과 전체 설치 경로는 ZIP 안의 `INSTALL.txt`를 참고하세요.

현재 버전은 0.1.0입니다.

## 주요 기능

- **3밴드 분할**: 200 Hz 미만(low), 200 Hz ~ 4 kHz(mid), 4 kHz 초과(high)로 나뉘며 각 대역에 독립적인 character, drive, mix를 적용합니다.
- **23가지 캐릭터**: tape, triode, tube, transformer, germanium, sine fold 등을 제공합니다. 각 캐릭터 설명은 [MANUAL.md](MANUAL.md)에서 확인할 수 있습니다.
- **스레드 디스플레이(Thread display)**: 8단계 레벨의 사인파를 각 대역의 실제 커브와 현재 drive, mix 설정으로 그려냅니다. 점선은 드라이(dry) 신호이며, 입력 오디오가 아닌 현재 설정 상태를 시각화합니다.
- **톤(Tone)**: Smile은 양 끝 대역을 올리고 중역대를 낮추며, Air는 하이 셸프(high shelf)를 더합니다.
- **6가지 프리셋**: Silk Air, Smile Curve, Tape Glue, Triode Warm, Dual Drive, Tube Heat를 제공합니다. 프리셋이 설정한 값을 변경하기 전까지 현재 일치하는 프리셋 표시등이 켜져 있습니다.
- **피크 미터**: 좌/우 피크 레벨, 피크 홀드(peak hold), 그리고 클릭해 초기화하기 전까지 유지되는 클립 램프를 제공합니다.
- **레이턴시 일치 바이패스**: 활성/바이패스 양쪽 상태 모두 47샘플의 지연 시간을 유지하며 호스트에 보고합니다.

## 컨트롤

| 컨트롤 | 범위 | 기본값 | 기능 |
| --- | --- | --- | --- |
| Character (대역별) | 23종 | Tube, Triode, Tape | 새추레이션 커브 |
| DRIVE (대역별) | 0 ~ 24 dB | 6, 4, 8 dB | 커브 입력 레벨 (커브 이후 동일 게인만큼 자동 보정) |
| MIX (대역별) | 0 ~ 100 % | 35, 25, 45 % | 클린 대역 대비 새추레이션 신호 비율 |
| SMILE | 0 ~ 100 % | 30 % | 100 Hz 최대 +4 dB, 1 kHz 최대 -3 dB, 8 kHz 최대 +4 dB |
| AIR | 0 ~ 100 % | 25 % | 12 kHz에서 최대 +6 dB 하이 셸프 |
| MASTER MIX | 0 ~ 100 % | 100 % | 클린 대역 합 대비 처리된 대역 비율 (호스트에는 `Mix`로 표시) |
| OUTPUT | -12 ~ +12 dB | 0 dB | 출력 트림 |
| BYPASS | on, off | off | 47샘플 지연된 입력 신호를 그대로 통과 |

노브를 위아래로 드래그해 조절하며, Shift 키를 누른 채 드래그하면 미세 조절할 수 있습니다. 더블클릭하거나 Ctrl+클릭(macOS에서는 Cmd+클릭)하면 기본값으로 초기화됩니다. 노브를 클릭한 뒤 방향키로 조절하거나, 수치 표시를 클릭해 값을 직접 입력할 수 있습니다.

## DSP

- **크로스오버**: 올패스(allpass) 위상 보상을 적용한 4차 Linkwitz-Riley 필터를 사용합니다. Mix는 크로스오버 자체 출력과 블렌딩되므로 드라이 경로와 위상 차이에 의한 콤 필터링(comb filtering)이 발생하지 않습니다.
- **캐릭터**: Tape는 Jiles-Atherton 히스테리시스 모델로 구현되었으며, 나머지 22개 캐릭터는 1차 역도함수 안티에일리어싱(ADAA)이 적용된 룩업 테이블을 사용합니다.
- **오버샘플링**: 63탭 하프밴드 FIR 필터 2단을 직렬 연결한 고정 4x 오버샘플링을 사용합니다.
- **DC 차단**: 각 대역의 커브 이후와 최종 출력단에서 DC 오프셋을 제거합니다.

## 지원 포맷

- VST3, CLAP 및 스탠드얼론 바이너리 (스테레오 입출력)
- macOS가 주 개발 플랫폼입니다. Windows 빌드와 Linux 호스트 환경은 테스트되지 않았습니다.
- AU 빌드는 제공하지 않습니다.

## 빌드 및 테스트

안정(stable) Rust 툴체인이 필요합니다.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release -p xtask -- bundle silk --release
```

빌드된 번들은 `target/bundled`에 생성됩니다. macOS에 VST3를 설치할 때는 기존 번들을 먼저 옮겨 두세요.

```sh
mv ~/Library/Audio/Plug-Ins/VST3/Silk.vst3 /tmp/
cp -R target/bundled/Silk.vst3 ~/Library/Audio/Plug-Ins/VST3/
```

[pluginval](https://github.com/Tracktion/pluginval)과 [clap-validator](https://github.com/free-audio/clap-validator)로 번들을 검증할 수 있습니다.

```sh
pluginval --strictness-level 10 --validate target/bundled/Silk.vst3
clap-validator validate --only-failed target/bundled/Silk.clap
```

Linux에서 빌드하려면 ALSA, JACK, X11, XCB, Xcursor, xkbcommon, OpenGL 개발 패키지가 필요합니다.

스크린샷을 다시 생성하려면 아래 명령을 실행합니다. 창이나 GPU 없이 동작하며, 검토용 이미지를 `target/ui`에도 함께 저장합니다.

```sh
cargo test --lib render_ui -- --ignored
```

`src/dsp/curves.rs`의 커브 테이블은 `tools/faust/curves.dsp`에서 생성됩니다. 커브를 수정하는 경우에만 Faust가 필요하며 `python3 tools/gen_curves.py`로 재생성합니다.

## 검증 현황

| 항목 | 상태 |
| --- | --- |
| 단위 테스트: 무음 출력, 유한 값 검증, 크로스오버 합산, 커브 포인트, 레이턴시, 바이패스 지연, 프리셋, 에디터 레이아웃 및 입력 | Pass (macOS arm64 & Linux x86_64: 17 passed, 6 ignored) |
| `cargo clippy --all-targets -- -D warnings` | Pass (macOS arm64 & Linux x86_64) |
| `pluginval --strictness-level 10` (VST3) | Pass (macOS arm64) |
| `clap-validator` (CLAP) | Pass (macOS arm64: 34 passed, 0 failed, 10 skipped) |
| DAW 로딩 및 청음 테스트 | Not confirmed on this version (이 버전에서는 미확인) |

## 알려진 제한사항

- 오버샘플링 품질 선택 기능이 없습니다.
- 미드/사이드(Mid/Side) 모드, 외부 사이드체인, 사용자 프리셋 브라우저, 스펙트럼 애널라이저는 지원하지 않습니다.
- 창 크기는 960 x 600으로 고정되어 있습니다.

## 라이선스

Silk는 ISC 라이선스를 따릅니다([LICENSE](LICENSE) 참고, `Cargo.toml`에도 명시). 포함된 폰트(Barlow Condensed, Inter, JetBrains Mono)는 SIL Open Font License 1.1을 따르며, 라이선스 전문은 `assets/fonts`에 있습니다.
