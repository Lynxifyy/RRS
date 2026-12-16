# RRS Research Notes

Date: 2026-12-16 — research pass before implementation.

This document records *what* OBS Studio is made of, *which* parts can be rebuilt in
Rust, *what* Android allows, and *which* engineering decisions follow. It is the
input to `docs/PLAN.md`.

---

## 1. What OBS Studio actually is

OBS Studio is a C/C++ desktop application built on libobs. Its documented feature
surface breaks into seven subsystems:

| Subsystem | OBS behaviour | Source |
| --- | --- | --- |
| **Scenes** | Named collections of sources with a z-order. Scenes can nest, be duplicated, reordered, and each scene has its own transition. | [Sources Guide](https://obsproject.com/kb/sources-guide) |
| **Sources** | Colour, Image (slideshow), Text (incl. from file), Media, Browser, Display capture, Window capture, Game capture, Video capture, Audio input/output, Scene (nested), Group. | [Sources Guide](https://obsproject.com/kb/sources-guide) |
| **Transforms** | Per-source position, scale, rotation, bounding-box type, alignment, crop (l/r/t/b), fit/stretch/centre-to-screen, edge snapping. | [Sources Guide §3](https://obsproject.com/kb/sources-guide) |
| **Filters** | *Video:* Apply LUT, Chroma Key, Colour Correction (incl. opacity), Colour Key, Crop/Pad, Image Mask/Blend, Luma Key, Render Delay, Scaling/Aspect Ratio, Scroll, Sharpen. *Audio:* Compressor, Expander, Gain, Invert Polarity, Limiter, Noise Gate, Noise Suppression, VST 2.x. | [Filters Guide](https://obsproject.com/kb/filters-guide) |
| **Transitions** | Cut, Fade, Slide, Stinger, Luma Wipe, per-scene overrides, duration. | [Scene Transitions](https://obsproject.com/kb/scene-transitions) |
| **Audio** | Per-source volume (dB), mute, sync offset, mono downmix, pan, meters, monitoring device, audio filters. | [Audio Sources](https://obsproject.com/kb/audio-sources) |
| **Outputs** | Recording (mp4/mkv/mov/flv/ts), replay buffer, virtual camera, streaming (RTMP/SRT/WHIP). Encoders: x264, NVENC, QSV, AMF, Apple VT, AOM AV1, SVT-AV1. | [Recording](https://obsproject.com/kb/recording-guide), [Encoder settings](https://obsproject.com/kb/encoder-settings) |

Cross-cutting: profiles (output settings) and scene collections (layout) as JSON;
hotkeys; studio mode (preview/program); multiview; replay buffer; groups; drag and
drop ordering; performance stats (FPS, dropped frames, CPU, bitrate); themes.

### What "same features" can honestly mean

A 1:1 port of libobs + obs-frontend-api + obs-browser (CEF) + every GPU encoder is
not a realistic single-session deliverable, and claiming it would be dishonest.
What *is* realistic — and what RRS targets — is the **core authoring model**:
scenes, sources, transforms, filters, transitions, audio mixer, profiles, scene
collections, a real encode/mux path and stats, written from scratch in Rust with
the same object model and JSON-shaped configuration, plus a genuine Android
product (which OBS does not have at all).

The README carries an explicit parity matrix: implemented / partial / roadmap.

---

## 2. The Rust side: what exists, what to write

| Need | Candidate crates | Verdict |
| --- | --- | --- |
| GUI | `egui`/`eframe` (immediate mode, cross-platform, glow or wgpu) | **Adopt.** Immediate mode suits a preview canvas + docks and keeps the tree small. |
| PNG I/O | `png` (pure Rust, no C) | **Adopt** for image sources and screenshot export. |
| Text raster | `ab_glyph` + embedded TTF | **Adopt.** No system-font dependency (Android has no guaranteed path). |
| Serialisation | `serde` + `serde_json` | **Adopt** — OBS also stores collections as JSON. |
| H.264 encode | `openh264` (bundled C++, nasm on x86_64), `x264` bindings (GPL, C), `rav1e` (AV1, pure Rust, slow), FFmpeg CLI | **FFmpeg CLI** on desktop/CI, **MediaCodec** on Android (§4). |
| Muxing | `mp4` crate (limited writer), `mp4parse` (read-only) | **Write our own** MP4 writer. It makes the pipeline Rust end to end and is unit-testable against `ffprobe`. |
| Audio I/O | `cpal` (desktop), `AudioRecord`/`AudioTrack` (Android) | Platform layer; core takes PCM and links no device backend. |
| Screen capture | `xcap`/`windows-capture`/PipeWire portal, `MediaProjection` on Android | Platform layer behind a `FrameProvider` trait. |

Deliberate non-goals for v1: CEF browser source, VST hosting, NVENC/QSV/AMF,
RTMP/WHIP streaming, virtual-camera kernel drivers. Each needs a platform SDK or
a C dependency that cannot be exercised here; shipping untested code is worse
than documenting the gap.

---

## 3. The compositor: why a software rasteriser

OBS composites on the GPU with shaders. RRS ships a **software rasteriser** in the
core crate instead:

- deterministic → golden-image tests are possible;
- runs headless in CI: no GPU, no display server, no driver matrix;
- byte-identical frames on the emulator, on the host, and in tests;
- one code path serves `rrs render` (offline), `rrs record`, the desktop preview
  and the Android overlay pipeline.

It implements nearest/bilinear sampling, full affine transform (translate, scale,
rotate) via inverse mapping, crop rectangles, opacity, six blend modes and
per-pixel filter chains. At 1080p with a handful of layers this costs a few
milliseconds per frame on one core — which is why the frame budget holds on a
TCG emulator as well as on the host.

---

## 4. Encoding: the honest split

**Desktop / CI.** `rrs` pipes raw RGBA frames to the system `ffmpeg`, reads back an
**Annex-B H.264 elementary stream**, and muxes it itself into MP4. Real H.264,
real MP4, and the muxer is exercised on every run. `ffmpeg` is needed for encoding
only; compositing is pure Rust. Without `ffmpeg`, `rrs doctor` says so and
`--encoder null` still renders and measures frames.

**Android.** There is no usable pure-Rust hardware H.264 encoder; `MediaCodec` is
the only path to the device encoder and it is driven from the JVM. The split:

```
MediaProjection → ImageReader → RGBA bytes
        ↓ JNI
RRS core: composite overlays → RGBA → I420 conversion
        ↓ JNI
MediaCodec (hardware H.264) → MediaMuxer → MP4 in Movies/
```

Rust owns capture post-processing, overlays, scene state, audio mixing, colour
conversion and stats; the platform owns the codec — the same boundary OBS draws
with its encoder plugins, and documented as such.

---

## 5. Android constraints that shape the design

- **`MediaProjection`** needs a consent dialog per session; on Android 14+ the
  token is single-use and must be re-requested after a stop.
- **`VirtualDisplay` + `ImageReader`** with `PixelFormat.RGBA_8888` gives
  CPU-readable frames. A `Surface`-fed `MediaCodec` is faster but cannot be
  composited on by the Rust core, so RRS takes the readable path and converts to
  I420 in Rust.
- **Foreground service** (`mediaProjection` + `microphone` types) is mandatory or
  capture dies when the activity leaves the foreground.
- **Audio**: `AudioRecord` (mic) and `AudioPlaybackCapture` (internal, API 29+).
  Emulators have no real microphone, so audio is implemented but *cannot be
  verified* here — the README says so rather than claiming otherwise.
- **Storage**: `MediaStore` on API 29+; `WRITE_EXTERNAL_STORAGE` is dead.
- **ABIs**: `arm64-v8a` (devices) and `x86_64` (emulator). The emulator here is
  x86_64, so the x86_64 slice is what gets tested.

---

## 6. Emulator reality check (measured here)

`/dev/kvm` is absent; QEMU runs in TCG. On this 4 vCPU / 15 GB host:

- Pixel Tablet AVD (2560×1600, 320 dpi, Android 15) cold boot: 5–10 min.
- `screencap` of a 2560×1600 framebuffer: ~10–25 s.
- `adb shell screenrecord`: ~1 frame per 8 s — unusable for a demo clip.
- GPU must be host-side SwiftShader (`hw.gpu.enabled=yes`,
  `hw.gpu.mode=swiftshader_indirect`) or the framebuffer composites black.

Consequence: README screenshots are real `screencap` PNGs from the Pixel Tablet
AVD; the demo clip is produced by `rrs render` on the host (deterministic) rather
than by screen-recording the emulator.

---

## 7. Decisions (ADR summary)

1. **Workspace of small crates**: `rrs-core` (no platform code), `rrs-cli`,
   `rrs-desktop`, `rrs-android-bridge` (cdylib). Core builds for host and Android.
2. **Software compositor**, GPU-optional: deterministic and CI-testable.
3. **Own MP4 muxer**, verified with `ffprobe` on every run.
4. **Platform codecs** for H.264/AAC behind a trait.
5. **JSON config** shaped like OBS scene collections (`sources`, `scenes`,
   `items`, `filters`, `audio`, `transitions`), so profiles are portable and
   diffable.
6. **Android is a first-class target**: foreground service, consent flow,
   MediaStore output, scene/overlay editing, settings, recording browser.
7. **Every README claim is reproducible** by a command in the README.
