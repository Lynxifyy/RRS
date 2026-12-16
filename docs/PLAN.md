# RRS Implementation Plan

Rust Recording Studio — a Rust rebuild of OBS Studio's core authoring model, plus a
first-class Android app. Derived from `docs/RESEARCH.md`.

> **Status: complete.** All five phases shipped. Phase 5 added this README set, the
> screenshot gallery, the Android release build and the 1.0.0 release.

## Deliverables

| # | Crate / area | Contents |
| --- | --- | --- |
| 1 | `crates/rrs-core` | Scene graph, sources, software compositor, filters, transitions, audio mixer, MP4 muxer, encoder abstraction, recording pipeline, JSON config, stats. |
| 2 | `crates/rrs-cli` | `rrs` binary: `render`, `record`, `probe`, `scenes`, `doctor`, `bench`. |
| 3 | `crates/rrs-desktop` | `eframe`/`egui` desktop studio: preview, sources dock, scene list, mixer, filters, transitions, settings, stats bar. |
| 4 | `crates/rrs-android-bridge` | `cdylib` JNI surface: scene state, overlay compositing, I420 conversion, audio mixing, stats. |
| 5 | `android/` | Kotlin app: MediaProjection capture, MediaCodec encode, MediaMuxer output, foreground service, full UI (capture, overlays, scenes, recordings, settings). |
| 6 | `.github/workflows` | `ci.yml` (fmt, clippy, test, ffprobe round-trip, android build), `release.yml` (signed APK + GitHub release). |
| 7 | `docs/` + `README.md` | Research, plan, architecture, screenshots from the Pixel Tablet AVD, long organised README. |

## Phases (one commit each, authored by Lynxifyy)

### Phase 0 — Research and plan
`docs/RESEARCH.md`, `docs/PLAN.md`, workspace skeleton, `.gitignore`, license.

### Phase 1 — `rrs-core`
- `math`: geometry, colour, easing.
- `frame`: RGBA8 buffer, fill, blit, sampling, blend modes.
- `source`: colour, image, text (embedded font), external/provider, raw clip.
- `filters`: colour correction, chroma key, luma key, colour key, crop/pad, scale,
  scroll, sharpen, image mask, render delay.
- `scene` + `compositor`: items, transforms, groups, nesting, z-order, visibility,
  opacity, blend modes.
- `transition`: cut, fade, slide, wipe, stinger with easing curves.
- `audio`: mixer, gain/pan/mute/sync, resampler, meters, gain/compressor/gate/
  limiter/invert filters.
- `mux`: MP4 writer (avc1 + optional mp4a), Annex-B → AVCC conversion, avcC build.
- `encode`: trait + FFmpeg backend + null backend.
- `pipeline`: clocked recorder, offline renderer, stats.
- `config`: scene collection + profile JSON.
- Unit tests: compositor golden values, filter maths, resampler, muxer structure,
  config round-trip, transition interpolation.

### Phase 2 — `rrs-cli`
`render` (offline MP4), `record` (real-time, prints stats), `probe` (inspect an
MP4 we wrote), `scenes` (list/validate a collection), `doctor` (environment
report), `bench` (compositor throughput). Human and `--json` output.

### Phase 3 — `rrs-desktop`
egui studio window: canvas preview at output aspect, sources dock with
add/remove/reorder/visibility/lock, transform editor, filter editor, audio mixer
with live meters, transition picker with "studio mode" preview/program, settings
panel (video/encoder/output), stats bar (fps, dropped, bitrate, cpu), recording
controls, dark/light theme.

### Phase 4 — Android
- Gradle project (AGP 8.x, Kotlin 2.x, minSdk 29, targetSdk 35).
- `cargo-ndk`-style build of `rrs-android-bridge` for `arm64-v8a` + `x86_64`,
  wired into Gradle.
- Kotlin: `RrsEngine` (JNI wrapper), `CaptureService` (foreground, MediaProjection,
  ImageReader, MediaCodec, MediaMuxer), `MainActivity` with Compose-free Material
  UI: capture setup, overlay toggles (timer, watermark, border, mic indicator,
  scene name), resolution/fps/bitrate, recording list with play/share/delete,
  settings, stats.
- Verified on the Pixel Tablet AVD: install, launch, grant consent via
  `MediaProjection` dialog automation, record, stop, file exists, `ffprobe` it.

### Phase 5 — CI
`ci.yml`: `cargo fmt --check`, `clippy -D warnings`, `cargo test`, MP4 round-trip
with `ffprobe`, `cargo build --release`, Android `assembleRelease` with NDK, upload
artifacts. `release.yml`: on tag, build + sign APK, create GitHub release with
checksums.

### Phase 6 — Emulator verification and screenshots
Pixel Tablet AVD (`rrs-pixel-tablet`, Android 15, 2560×1600). Drive the app with
`adb`, capture PNGs into `docs/screenshots/`, verify recording output.

### Phase 7 — README
Long, organised, screenshot-heavy: hero, what it is, parity matrix vs OBS, feature
tour with screenshots, architecture with diagrams, build instructions for all
three targets, CLI reference, config format reference, Android guide, testing and
verification evidence, roadmap, credits/licensing.

### Phase 8 — Release
`v1.0.0` tag, signed release APK (+ x86_64/arm64 notes), SHA-256, GitHub release
notes, assets uploaded.

## Acceptance criteria

- `cargo test` green on the host.
- `rrs render` produces an MP4 that `ffprobe` reads as H.264 with the expected
  resolution/fps/duration.
- Desktop GUI builds and runs.
- APK installs and runs on the Pixel Tablet AVD, records a real MP4.
- README claims are all reproducible.
