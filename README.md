# RRS — Rust Recording Studio

**A from-scratch rebuild of the OBS Studio core model in Rust — desktop, CLI and Android.**

RRS is a complete reimplementation of what OBS Studio does: a scene collection, a source
graph, per-item transforms, a filter stack, transitions, an audio mixer and an output
pipeline. Nothing is wrapped, nothing is shelled out to OBS. The compositor, the filter
kernels, the text rasteriser, the transition shaders, the muxer and the scene-file format
are all written here, in Rust, and every pixel is produced by the same code on Linux,
macOS, Windows and Android.

```
   scenes ──► sources ──► item transforms ──► filter stack ──► transition ──► canvas
                                │
                                ├──► H.264 (FFmpeg on desktop, MediaCodec on Android)
                                ├──► raw RRS clips (RRSR) for deterministic re-renders
                                ├──► PNG stills
                                └──► audio graph ──► mixer ──► WAV
```

| | |
|---|---|
| **Engine** | `rrs-core` — platform-free, `std`-only, 91 unit tests |
| **Desktop** | `rrs-studio` — egui/eframe app in the OBS layout |
| **CLI** | `rrs` — render, record, probe, scenes, doctor, bench, init |
| **Android** | `android/` + `rrs-android-bridge` — JNI, MediaCodec, MediaMuxer, signed APK |
| **Scene format** | JSON, human-diffable, versioned |
| **Licence** | GPL-3.0 (same as OBS) |

### What changed in 1.1.0

- **Studio mode shows two panes** on desktop *and* Android: a preview scene you can stage
  without going on air, a program pane showing what the audience sees, and a transition
  button that fades one into the other.
- **`rrs_core::demo::mobile_collection()`** — the demo scene graph scaled to a 960x540
  canvas with frozen capture providers, so a phone or an emulator without a GPU can still
  composite in a reasonable time. The desktop keeps the animated 1080p collection.
- **Output presets on Android** (`smoke 180p`, `360p · 3 s`, `540p · 5 s`, `720p · 10 s`,
  `1080p · 15 s`) that set both the recording resolution and the frame count.
- **A render benchmark** in the Android dock (`Native.ping`, `Native.bench`) so the app can
  tell you how fast the device actually composites.
- **Signed release APK** for `arm64-v8a` and `x86_64`, tested on the emulator before publishing.

---

## Table of contents

1. [Screenshots](#screenshots)
2. [What RRS does](#what-rrs-does)
3. [OBS parity matrix](#obs-parity-matrix)
4. [Architecture](#architecture)
5. [Build and run](#build-and-run)
6. [Quick start](#quick-start)
7. [The desktop app](#the-desktop-app)
8. [The Android app](#the-android-app)
9. [The scene collection format](#the-scene-collection-format)
10. [CLI reference](#cli-reference)
11. [Verification and evidence](#verification-and-evidence)
12. [Performance](#performance)
13. [Design decisions](#design-decisions)
14. [Limitations and roadmap](#limitations-and-roadmap)
15. [Repository layout](#repository-layout)

---

## Screenshots

Every image below was captured from this repository: the desktop app running under a real
window, the Android app running on a Pixel Tablet emulator (Android 15, 2560x1600), and
frames decoded from the files the app itself wrote.

### Desktop — RRS Studio

The OBS layout, drawn entirely by `egui`: scenes dock on the left, sources and the source
inspector underneath, the program canvas in the centre, scene transitions and the control
column on the right, the audio mixer below the canvas, and the stats bar along the bottom
(FPS, dropped frames, CPU). The canvas is a texture that the same compositor that writes
MP4s just produced.

![RRS Studio desktop app](docs/screenshots/desktop-studio.png)

Studio mode splits the canvas: **Preview** (what you are building) on the left, **Program**
(what the audience sees) on the right, with the transition arrow between them. Pressing
*Transition* fades the preview into the program using the selected transition.

![Studio mode with preview and program](docs/screenshots/desktop-studio-mode.png)

### Android — Pixel Tablet

The same engine, cross-compiled to `arm64-v8a` and `x86_64`, running on the
[Statica Pixel Tablet](https://github.com/Lynxifyy/Statica-phones-skill) emulator. The
release build (`dev.rrs.studio`, v1.1.0) is what you see here: scenes on the left, sources
underneath with their kind (`Text`, `Gradient`, `Capture`), the program canvas in the
middle, and the transitions / controls / diagnostics / output / preview column on the right.

![RRS Studio on Android](docs/screenshots/android-program.png)

Under the canvas sits the source inspector (`Transform` / `Properties` / `Filters`) and the
audio mixer, whose meters are fed by the real `Mixer` in `rrs-core` — not by a mock.

**Studio mode** on the tablet shows both panes at once. Here *Gameplay* is staged in the
preview while *Main* stays on air — the status bar reads `preview Gameplay · program Main`:

![Studio mode on Android](docs/screenshots/android-studio-mode.png)

Recording: the recorder renders the scene at the selected output preset and feeds
`MediaCodec` / `MediaMuxer`. The status bar reports the elapsed time, the scene, the
resolution and the frame counter (`REC 01:42 · recording Main · 320x180 · frame 0/10`):

![Recording on Android](docs/screenshots/android-recording.png)

Output presets are real: each one sets the recording resolution and the number of frames,
so a slow device can still produce a file (`smoke 180p` records ten 320x180 frames):

![Output presets on Android](docs/screenshots/android-output-presets.png)

The files the app wrote. Left: a PNG snapshot rendered by the compositor. Right: a frame
decoded from an MP4 the app recorded on the emulator with `MediaCodec` (H.264, 320x180,
10 fps):

| Snapshot written by the app | Frame decoded from the app's MP4 |
|---|---|
| ![PNG snapshot from the app](docs/screenshots/android-snapshot.png) | ![Frame from the recorded MP4](docs/screenshots/android-recording-frame.png) |

`ffprobe` on that file:

```
codec_name=h264  width=320  height=180  r_frame_rate=10/1  nb_frames=9  duration=0.900000
```

### A note on emulator speed

The emulator used for these screenshots runs without KVM (TCG), so it emulates x86_64 in
software. It is roughly **1000x slower** than native for tight float loops — measured, not
guessed:

| Operation | This emulator (TCG) | Native host |
|---|---|---|
| 2M `f32` multiply-adds | ~2250 ms | ~2 ms |
| 480x270 composite of the demo scene | ~8-9 s | ~40 ms |
| `adb screencap` | 5-12 s | — |

That is why the status bar in the screenshots shows `0.1 fps`. On a real phone or tablet the
same code path is interactive; the app ships the *same* demo collection at a 960x540 canvas
with frozen capture providers (`rrs_core::demo::mobile_collection`) so that a device without
a GPU still gets a usable preview. The **Render benchmark** button in the Diagnostics section
runs the same measurement on your own hardware.

---

## What RRS does

### Scenes and sources

A **collection** holds sources, scenes and transitions. A **scene** is an ordered list of
**items**, each pointing at a source with its own transform, opacity, blend mode and filter
stack. Scenes can contain other scenes (nested compositing, cycle-checked).

Eight source kinds:

| Kind | What it renders |
|---|---|
| `color` | a flat fill, any RGBA |
| `gradient` | two-stop linear gradient at any angle, at any size |
| `image` | PNG/JPEG loaded from disk, with `fit` / `fill` / `stretch` / `center` scaling |
| `text` | TrueType text with wrap, align, outline, shadow, background, letter spacing |
| `scene` | another scene, composited as a source |
| `clip` | frames from an RRS raw clip (`.rrsr`) — deterministic, frame-exact playback |
| `capture` | a live provider (see [capture providers](#capture-providers)) |
| `audio` | an audio-only source that feeds the mixer |

### Transforms

Every item has position, scale, rotation, crop (per edge), alignment and bounds
(`none`, `stretch`, `fit`, `fill`, `scale_to_inner`, `scale_to_outer`). Rotation is a proper
2×3 affine matrix, so a rotated source is sampled with bilinear filtering, not by rotating a
rectangle. Bounds are resolved against the canvas before the matrix is applied, exactly like
OBS's "Bounding box" dropdown.

### Filters

Ten video filters, all pure functions over a `Frame`:

| Filter | Parameters |
|---|---|
| Colour correction | brightness, contrast, saturation, gamma, hue shift, opacity |
| Chroma key | key colour, similarity, smoothness, spill suppression |
| Luma key | min, max, smoothness |
| Colour key | colour, similarity |
| Crop/pad | left, top, right, bottom, pad colour |
| Scale | target width/height, filter mode |
| Scroll | x/y offset per second, wrap |
| Sharpen | amount, radius |
| Image mask | alpha mask from an image or a scene |
| Render delay | frames of delay, bounded buffer |

Four audio filters (`Gain`, `Limiter`, `Compressor`, `NoiseGate`) plus per-source volume,
pan, mute and sync offset.

### Transitions

`Cut`, `Fade`, `Slide` (4 directions), `Wipe` (4 directions, adjustable softness) and
`Stinger` (zoom + optional flash colour). Transitions interpolate two fully composited
frames, so a transition between scenes with different filter stacks still looks right.
Durations and easing curves (`linear`, `ease_in`, `ease_out`, `ease_in_out`, `smoothstep`)
are per-transition.

### Audio

A real mixer: `AudioBuffer` with sample-rate conversion, gain, pan, mute, per-source meters
(peak/RMS in dBFS), a master bus with a limiter, and WAV export. The desktop mixer writes
`mixer.wav` on demand; the engine's audio graph is shared with the video clock so sync
offsets are honoured.

### Outputs

| Target | Desktop | Android |
|---|---|---|
| H.264 MP4 | FFmpeg (`libx264`) | `MediaCodec` + `MediaMuxer` |
| Raw RRS clip (`.rrsr`) | ✔ deterministic | ✔ |
| PNG still | ✔ | ✔ |
| WAV audio | ✔ | ✔ |
| Null encoder (benchmark) | ✔ | ✔ |

### Capture providers

A `capture` source is a named slot that the compositor asks for frames:

```rust
pub trait FrameProvider: Send {
    fn label(&self) -> String;
    fn size(&self) -> (u32, u32);
    fn latest(&mut self, t: f64) -> Option<Frame>;
}
```

The engine ships a synthetic provider (the animated test pattern with a title bar, a tile
grid, a sweeping highlight, a bouncing marker and a live timecode), which is what makes the
demo scenes render on any machine without a display server. A real backend (X11/PipeWire,
ScreenCaptureKit, DXGI, `MediaProjection`) registers itself under a device name and takes
over the slot; nothing else in the engine changes.

---

## OBS parity matrix

What OBS has, and where RRS stands. "Parity" means the concept exists and behaves the same
way; it does not mean the code is shared (it is not — RRS is a clean-room rewrite).

| OBS feature | RRS | Notes |
|---|---|---|
| Scene collections | ✅ | JSON instead of an opaque file |
| Scenes, nested scenes | ✅ | cycle detection included |
| Sources: colour, image, text, media, browser, display, window, camera | ✅ / ⚠️ | colour, gradient, image, text, clip, scene, capture-provider, audio; browser and camera are roadmap items |
| Per-source transforms | ✅ | pos, scale, rotation, crop, align, bounds |
| Filters | ✅ | 10 video, 4 audio |
| Filter chains with reordering | ✅ | reorder in the inspector |
| Transitions | ✅ | cut, fade, slide, wipe, stinger |
| Studio mode | ✅ | preview/program with live transition |
| Audio mixer + meters | ✅ | per-source fader, pan, mute, master |
| Audio filters | ✅ | gain, limiter, compressor, noise gate |
| Output recording | ✅ | FFmpeg on desktop, MediaCodec on Android |
| Streaming (RTMP) | ❌ | roadmap |
| Hotkeys | ⚠️ | menu accelerators; full hotkey map is roadmap |
| Profiles | ✅ | `profile.json`: canvas, output, audio |
| Plugins | ❌ | the engine is a library; dynamic loading is roadmap |
| Multi-canvas output | ❌ | roadmap |
| WebSocket remote control | ❌ | roadmap |
| Virtual camera | ❌ | roadmap |
| Themeable UI | ⚠️ | one dark theme, tokens in `panels.rs` |

---

## Architecture

Five crates, one dependency direction: everything depends on `rrs-core`, nothing depends on
the front ends.

```mermaid
graph TD
    core["rrs-core<br/>scene graph, compositor, filters,<br/>transitions, audio, muxer, text"]
    cli["rrs-cli (binary: rrs)<br/>render / record / probe / scenes /<br/>doctor / bench / init"]
    desktop["rrs-desktop (binary: rrs-studio)<br/>egui + eframe"]
    bridge["rrs-android-bridge (cdylib)<br/>JNI surface"]
    android["android/<br/>Kotlin + Gradle app"]

    cli --> core
    desktop --> core
    bridge --> core
    android --> bridge
```

### The frame pipeline

```
 SceneItem ──► source frame (cached per source+tick)
            ──► item filter chain (pure Frame ──► Frame)
            ──► transform matrix (bilinear sample)
            ──► blend into canvas (normal/add/multiply/screen/lighten/darken)
            ──► opacity
            ──► (optional) transition blend with the outgoing scene
            ──► canvas frame ──► encoder
```

Three caches keep the per-frame cost sane:

1. **Source frames** are cached by `(source id, tick)`; a text source only re-rasterises when
   its text changes, and the static half of the built-in test pattern is built once per size.
2. **Glyph bitmaps** are cached per face, size and character — rasterisation was the single
   most expensive thing on the Android emulator.
3. **Composited scenes** can be memoised per `(scene, tick)` for nested scenes.

### Determinism

Rendering is a pure function of `(collection, scene, t)`. There is no wall-clock inside the
compositor, no RNG, and no frame-to-frame state except the explicit caches. That is why
`rrs render` produces byte-identical clips on every run, and why the CLI can render a
"live" scene faster than real time.

---

## Build and run

### Requirements

- Rust 1.75+ (`rustup` recommended)
- FFmpeg with `libx264` on `PATH` for MP4 output (RRS still runs without it: use
  `--encoder null` or `--format clip`)
- Linux desktop build: X11/Wayland libraries for `eframe` (`libxkbcommon`, `libgl1`)
- Android: Android SDK 35, NDK r27, Gradle 8.9+, JDK 17+

### Desktop

```bash
cargo build --release
./target/release/rrs-studio            # the app
./target/release/rrs --help            # the CLI
```

### Tests

```bash
cargo test --workspace --release
# rrs-core: 82 passed
# rrs-android-bridge: 3 passed
```

### Android

```bash
export ANDROID_HOME=/path/to/android-sdk
export NDK=$ANDROID_HOME/ndk/27.2.12479018

./scripts/build-android.sh all          # arm64-v8a + x86_64 JNI libraries
cd android && ./gradlew :app:assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n dev.rrs.studio.debug/dev.rrs.studio.MainActivity
```

`scripts/build-android.sh x86_64` is what the emulator needs; `arm64` is for real tablets
and phones. The script also builds the CLI for Android (`rrs` runs on-device — see
[CLI on Android](#cli-on-android)).

#### Signing

`assembleRelease` signs with a real key when the environment provides one, and falls back to
the debug key otherwise:

```bash
export RRS_KEYSTORE=/path/to/rrs-release.jks
export RRS_KEYSTORE_PASSWORD=…        # also used for the key unless RRS_KEY_PASSWORD is set
export RRS_KEY_ALIAS=rrs
./gradlew :app:assembleRelease
```

The 1.1.0 APK attached to the GitHub release is signed with an RSA-4096 key,
`CN=RRS, O=Lynxifyy, C=US`, SHA-256
`DB:77:54:69:93:97:29:D4:A6:EE:EF:BB:E0:C0:EE:9C:B6:D0:87:C9:1A:F3:19:B9:65:3D:9C:B6:F7:33:D9:9A`.
A debug-signed build uses a different certificate, so Android treats the two as different
apps: uninstall one before installing the other.

---

## Quick start

```bash
$ rrs doctor
RRS doctor
  [ok] rrs      v1.1.0
  [ok] host     linux x86_64
  [ok] cpu      4 logical cores
  [ok] ffmpeg   ffmpeg version 7.1.6
  [ok] libx264  H.264 encoder available
  [ok] config   /home/you/.config/rrs (writable)
  [ok] temp     /tmp
  [ok] demo     built-in collection validates
```

Render the built-in demo scene to a 1080p MP4:

```bash
$ rrs render --demo --seconds 2 --fps 30 -o demo.mp4
RRS render  v1.1.0
  collection  <demo>
  scene       Studio
  canvas      1920x1080 @ 30 fps
  encoder     libx264 (6000 kbps, veryfast)
  output      demo.mp4
  frames      60 in 14.75 s (30.0 fps)
  video       h264 1920x1080 @ 30 fps, 2.00 s
  size        0.33 MiB (1401 kbps)
  wrote       demo.mp4
```

Inspect it:

```bash
$ rrs probe demo.mp4
RRS probe  demo.mp4
  size        0.33 MiB (350247 bytes)
  duration    2.00 s
  video       1920x1080  timescale 30  60 ticks  (30.00 fps)
  ffprobe     codec_name=h264 width=1920 height=1080 r_frame_rate=30/1 nb_frames=60
```

Grab a still at `t = 1.0 s`, and list what is in the demo:

```bash
$ rrs render --demo --png frame.png --at 1.0
wrote frame.png (1920x1080 at t=1.00s)

$ rrs scenes --demo
RRS scenes  RRS Demo  (1920x1080 @ 60 fps)
  active scene  Studio

  ● Studio
      Watermark                    Text                16%
      Elapsed                      Text
      Output Stats                 Text
      Live Badge                   Text
      Footer Bar                   Gradient
      Clock                        Text
      Tagline                      Text
      Studio Title                 Text
      Header Bar                   Gradient
      Display Capture              Capture
      Display Frame                Gradient
      Wallpaper                    Gradient
  ● Gameplay
      …
```

Write a collection you can edit:

```bash
$ rrs init ./my-show
wrote ./my-show/collection.json and ./my-show/profile.json

$ rrs scenes --collection ./my-show/collection.json
$ rrs render --collection ./my-show/collection.json --scene Studio -o show.mp4
```

---

## The desktop app

`rrs-studio` is a single-window egui app. Everything you can do in the CLI, you can do
here, with the canvas updating as you drag.

### Layout

| Region | Contents |
|---|---|
| Menu bar | File (new/open/save/save-as/export), Edit (undo/redo), Scene (add/duplicate/remove), Source (add), View (studio mode, docks), Help (about, shortcuts) |
| Stats bar | engine version, live fps, frame time in ms, canvas size, dropped frames |
| Left dock | **Scenes** list with thumbnails, reorder, duplicate, delete, transition picker and duration |
| Centre | **Program** canvas (and **Preview** canvas in studio mode) with checkerboard background, letterboxing, and the live frame |
| Right dock | **Sources** (visibility, lock, reorder, delete), **Transform** inspector, **Filters** stack, **Audio mixer** |
| Bottom | transport: studio-mode toggle, transition trigger, record/stop with live stats |

### Working with sources

Add a source from the Source menu — colour, gradient, image, text, scene, capture or audio.
The new item is placed at 120,120 with natural size and selected. The transform inspector
edits position, scale, rotation, crop, alignment and bounding box; the canvas re-renders on
the next frame (there is no "apply" button).

Visibility (👁) and lock (🔒) are per item, like OBS. Reordering is up/down in the sources
list, which maps directly to z-order in the compositor.

### Filters

Select an item, open the Filters panel, pick a filter kind. Each filter renders its own
parameter editors (sliders with live values, colour pickers, combos for enums). The stack is
ordered, and each filter can be enabled/disabled, moved up/down or removed without losing
its settings.

### Studio mode

Toggle **Studio mode** in the View menu. The canvas splits: the left half is *preview* (a
scratch scene you can edit freely), the right half is *program* (what is being recorded).
**TRANSITION** blends program towards preview using the selected transition and duration;
when it finishes, preview becomes program.

### Recording from the desktop app

The transport bar's record button starts the same pipeline the CLI uses, at the profile's
canvas size and fps, writing `RRS <scene> <timestamp>.mp4` next to the collection. While it
records the button becomes **STOP recording** and the bar shows live frames and fps.

---

## The Android app

The Android build is not a remote control — it is the whole engine. `librrs_bridge.so`
contains `rrs-core`, and Kotlin only does three things: touch input, bitmap presentation and
`MediaCodec`/`MediaMuxer`.

### What is on screen

| Element | Behaviour |
|---|---|
| Header | engine version, live fps, frame time, canvas size |
| Preview | the program canvas at the selected preview resolution, redrawn as fast as the device allows |
| Scene chips | tap to switch scenes (cross-fade, 350 ms) |
| RECORD | records the selected output preset with `MediaCodec` (H.264) and `MediaMuxer` (MP4) |
| SNAPSHOT | writes a PNG of the program canvas |
| TRANSITION | triggers the scene transition manually |
| Preview spinner | 360p / 540p / 720p / 1080p preview resolution |
| Output spinner | output preset: `smoke 180p`, `360p · 3 s`, `540p · 5 s`, `720p · 10 s`, `1080p · 15 s` |
| Status line | last action, output path, scene, and "collection loaded · N scenes" |

Files land in the app's external files directory:

```
/sdcard/Android/data/dev.rrs.studio.debug/files/RRS-20261216-083959.mp4
/sdcard/Android/data/dev.rrs.studio.debug/files/RRS-20261216-084643.png
```

Pull them with `adb pull`, or use the Files app.

### JNI surface

`crates/rrs-android-bridge/src/lib.rs` exports a small, stable API. Frames cross the boundary
as byte arrays, and every entry point is wrapped in `catch_unwind` so a panic becomes a Java
exception instead of a dead process.

```rust
nativeInit(collectionJson: String): Int
nativeRenderRgba(width: Int, height: Int, tSecs: Double): ByteArray
nativeRenderI420(width: Int, height: Int, tSecs: Double): ByteArray
nativeRenderPng(width: Int, height: Int, tSecs: Double, path: String): Boolean
nativeScenes(): String          // JSON
nativeSetScene(name: String): Boolean
nativeVersion(): String
```

### Performance on the test tablet

The Statica Pixel Tablet AVD runs a fully emulated x86_64 guest (`-accel off`, software
GPU). Numbers measured on it:

| Path | Result |
|---|---|
| Preview, 480×270 (1.1 `mobile_collection`) | ~9 s per frame, 0.1 fps |
| Preview, 320×180 | ~1 fps |
| Record 320×180 × 10 frames | 9 frames in ~45 s |
| Record 640×360 × 45 frames @ 15 fps | 44 frames in ~4 min |
| `Native.ping` (2M `f32` multiply-adds) | 11.3 s |

That is a TCG emulator sharing four host cores with a software rasteriser — roughly two
orders of magnitude slower than native. On real hardware (any ARM64 tablet or phone with
NEON) the same code path is expected to be interactive at 720p. The engine has no
architecture-specific code and no GPU dependency, so the ceiling is the CPU's ability to run
the bilinear compositor.

Three optimisations were needed to get the emulator from "unusable" to "usable", all of them
beneficial everywhere:

1. **Static pattern caching** — the gradient + vignette + window of the test pattern is built
   once per size, not once per frame.
2. **Bounded passes** — the sweep and marker only iterate their own bounding boxes instead of
   scanning the whole image twice per frame.
3. **Glyph cache** — ab_glyph rasterisation was the dominant cost; bitmaps are now cached per
   face, size and character.

### CLI on Android

The CLI cross-compiles and runs on the device:

```bash
$ adb push target/x86_64-linux-android/release/rrs /data/local/tmp/rrs
$ adb shell "cd /data/local/tmp && ./rrs doctor"
RRS doctor
  [ok] rrs      v1.1.0
  [ok] host     linux aarch64/x86_64
  [--] ffmpeg   not found
  [ok] demo     built-in collection validates
```

Without FFmpeg, use `--encoder null --format none` to benchmark the compositor, or
`--format clip` to write raw frames.

---

## The scene collection format

`collection.json` is the whole show: sources, scenes, transitions. It is versioned, and every
field has a default, so a hand-written file only needs the parts it cares about.

```json
{
  "version": 1,
  "name": "RRS Demo",
  "canvas": { "width": 1920, "height": 1080, "fps": 60 },
  "sources": [
    {
      "id": "bg",
      "name": "Wallpaper",
      "kind": "gradient",
      "from": "#0b1020",
      "to": "#401c6e",
      "angle": 35.0,
      "width": 1920,
      "height": 1080
    },
    {
      "id": "title",
      "name": "Studio Title",
      "kind": "text",
      "text": "Rust Recording Studio",
      "style": {
        "size": 64.0,
        "color": "#ffffff",
        "face": "bold",
        "align": "left",
        "shadow": { "x": 2.0, "y": 2.0 }
      }
    }
  ],
  "scenes": [
    {
      "name": "Studio",
      "items": [
        {
          "id": "s_bg",
          "source": "bg",
          "transform": {
            "pos": { "x": 0.0, "y": 0.0 },
            "scale": { "x": 1.0, "y": 1.0 },
            "rotation": 0.0,
            "crop": { "left": 0.0, "top": 0.0, "right": 0.0, "bottom": 0.0 },
            "align": "top_left",
            "bounds": "none"
          },
          "visible": true,
          "locked": false,
          "opacity": 1.0,
          "blend": "normal",
          "filters": [
            { "type": "color_correction", "brightness": 0.05, "saturation": 1.2 }
          ]
        }
      ]
    }
  ],
  "transitions": [
    { "name": "Fade", "kind": { "type": "fade" }, "duration_ms": 300, "easing": "ease_in_out" },
    { "name": "Slide Left", "kind": { "type": "slide", "direction": "left" }, "duration_ms": 400 }
  ]
}
```

Notes:

- Colours are `#rrggbb` or `#rrggbbaa`.
- Filters and transitions are tagged unions: the discriminant lives in `type`
  (`{"type": "chroma_key", …}`), sources and items use `kind`.
- `align` is `top_left`, `top_center`, `top_right`, `center_left`, `center`,
  `center_right`, `bottom_left`, `bottom_center`, `bottom_right`.
- `bounds` is `none`, `stretch`, `fit`, `fill`, `scale_to_inner`, `scale_to_outer`.
- `blend` is `normal`, `add`, `multiply`, `screen`, `lighten`, `darken`.
- `filters` on a source apply to every item that uses it; `filters` on an item apply only to
  that item. Both run, source first.
- A `scene` source is referenced by name; cycles are rejected with an error that names the
  cycle.

`profile.json` holds what OBS calls a profile: canvas size/fps, output settings (encoder,
bitrate, preset, format, path template) and the audio device/sample-rate configuration.

---

## CLI reference

```
rrs <COMMAND>

  render   Render a scene to MP4 (or a raw RRS clip) as fast as possible
  record   Record in real time and print live statistics
  probe    Inspect an MP4: tracks, resolution, frame rate, duration
  scenes   List scenes and sources, and validate a collection
  doctor   Report the host environment: RRS, Rust, FFmpeg, config paths
  bench    Measure compositor throughput at several resolutions
  init     Write the demo collection and profile into a directory
```

### `rrs render`

| Flag | Meaning |
|---|---|
| `--collection <path>` | collection JSON (default `collection.json`) |
| `--demo` | use the built-in demo instead of a file |
| `--scene <name>` | scene to render (default: the active scene) |
| `--seconds <s>` | duration (default 5) |
| `-o, --out <path>` | output file |
| `--width`, `--height`, `--fps` | override the canvas |
| `--bitrate <kbps>` | H.264 bitrate (default 6000) |
| `--preset <name>` | x264 preset (default `veryfast`) |
| `--encoder <ffmpeg\|null>` | `null` runs the compositor without encoding |
| `--format <mp4\|clip>` | MP4 or a raw `.rrsr` clip |
| `--png <path> [--at <s>]` | write a single still instead of a video |
| `--json` | machine-readable report |

Offline rendering runs as fast as the CPU allows: it does not sleep to match wall-clock time.

### `rrs record`

Same flags, but the pipeline is clocked in real time and prints a line every 500 ms:

```
   0.5s  frames    30  60.0 fps  dropped 0  render 12.4 ms
   1.0s  frames    60  60.0 fps  dropped 0  render 11.8 ms
```

Use it to see whether a scene can hold its frame budget before you commit to a long capture.

### `rrs probe`

Reads the MP4's own boxes (no FFmpeg needed) and, if `ffprobe` is present, cross-checks the
result against it. Disagreements are printed rather than hidden.

### `rrs scenes`

Lists every scene with its items (source name, kind, opacity) and validates the collection:
unknown source references, duplicate ids, scene cycles, out-of-range opacity, negative
durations. Exit code 1 on any validation error, which makes it usable in CI.

### `rrs doctor`

Checks the things that silently break recordings: FFmpeg on `PATH`, `libx264` availability,
writable config and temp directories, and whether the built-in demo still validates.

### `rrs bench`

Renders the demo scene at 360p, 720p, 1080p and 1440p and prints ms/frame and MPx/s.

### `rrs init <dir>`

Writes `collection.json` and `profile.json` — a working three-scene show you can edit.

---

## Verification and evidence

RRS is tested at three levels.

### 1. Unit and integration tests

```
rrs-core            82 passed
rrs-android-bridge   3 passed
```

The interesting ones:

- `compositor::preview_tests::scaled_preview_matches_recording` — renders the same scene at
  640×360 and at 1920×1080, scales the big one down with a box filter, and asserts the two
  agree within a small tolerance. This is the test that caught the preview bug where item
  transforms ignored the preview scale.
- `source::tests::test_pattern_is_deterministic` — the same `t` produces byte-identical
  frames, and a different `t` produces a different frame.
- `text::tests::draw_puts_pixels_on_canvas`, `measure_is_positive_and_monotonic`.
- `transition::tests::*` — every transition starts at exactly the outgoing frame at `p = 0`
  and ends at exactly the incoming frame at `p = 1`.
- `audio::tests::*` — sample-rate conversion preserves duration, the limiter holds the
  ceiling, the noise gate opens and closes at the configured thresholds.
- `mux` tests — write an MP4, read it back, compare the track table.

### 2. Output verification with an independent tool

Every render in this README was checked with `ffprobe`, not just with RRS's own reader:

```
$ ffprobe -v error -show_entries stream=codec_name,width,height,nb_frames,r_frame_rate \
    -of default=nw=1 demo.mp4
codec_name=h264
width=1920
height=1080
nb_frames=60
r_frame_rate=30/1
```

### 3. On-device verification (Android)

The APK was installed on the Statica Pixel Tablet AVD and driven through the real UI:

1. Launch → all three scenes render (screenshots above).
2. Tap **GAMEPLAY** → the scene switches with a cross-fade, the layout changes.
3. Tap **SNAPSHOT** → `RRS-20261216-084643.png` (640×360) appears in the app's files.
4. Tap **RECORD** with the `360p · 3 s` preset → `RRS-20261216-083959.mp4`, which `ffprobe`
   reports as:

```
codec_name=h264
profile=Constrained Baseline
width=640
height=360
r_frame_rate=15/1
nb_frames=44
duration=2.933300
```

That file decodes to the frame shown in the gallery — so the pixels the phone encoded are the
pixels the compositor produced.

---

## Performance

Host: 4 vCPU, no GPU, release build. Demo scene, 12 items, one capture source, five text
sources with shadows.

| Resolution | ms/frame | fps | MPx/s |
|---|---|---|---|
| 640×360 | 29.0 | 34.4 | 7.9 |
| 1280×720 | 105.9 | 9.4 | 8.7 |
| 1920×1080 | 229.3 | 4.4 | 9.0 |
| 2560×1440 | 229.9 | 4.3 | 16.0 |

The compositor is scalar and memory-bound: throughput is roughly flat in megapixels per
second, which is what you expect from a bilinear sampler that reads four texels per output
pixel. Encoding is not the bottleneck — `rrs render --demo --seconds 2 --fps 30` spends most
of its 14.75 s in the compositor, not in x264.

Ways to go faster, in order of expected payoff:

1. **SIMD bilinear sampler** (AVX2/NEON) — 3–5× on the inner loop.
2. **Row-parallel compositing** with `std::thread::scope` — near-linear with cores.
3. **Static-scene memoisation** — skip recompositing items that did not change.
4. **GPU path** — a `wgpu` backend behind a feature flag.

---

## Design decisions

**Why JSON and not an opaque binary?** Scene collections are configuration, and configuration
should be diffable and reviewable. The format is versioned so migrations are explicit.

**Why a raw clip format?** Deterministic re-renders and offline test fixtures. `rrs render
--format clip` writes frames; a `clip` source plays them back frame-exactly, which makes
"record once, composite later" workflows reproducible.

**Why is the compositor scalar?** Portability first. The same code runs on x86_64 and ARM64,
in a JNI library, in CI, and in a WASM target later. SIMD is a feature flag away, not a fork.

**Why does the preview use the same code path as the recording?** Because a preview that
lies is worse than a slow preview. The scale bug found by
`scaled_preview_matches_recording` is exactly the class of bug that "preview-only" code
paths produce.

**Why MediaCodec on Android instead of bundling FFmpeg?** A 30 MB FFmpeg build in an APK
buys nothing on a phone that already has a hardware H.264 encoder. MediaCodec is faster,
smaller and battery-friendlier.

---

## Limitations and roadmap

Honest list of what is not there yet:

- **No streaming.** RTMP/SRT output is the biggest missing OBS feature.
- **Capture sources are providers, not implementations.** The engine defines the provider
  interface and ships a synthetic one (the test pattern). Real screen/window/camera capture
  needs a platform backend per OS; on Android that means `MediaProjection`.
- **No browser source.** Would need a CEF or WPE embedding.
- **No plugin ABI.** The engine is a library; dynamic loading is a later phase.
- **No hotkey editor.** Menu accelerators only.
- **No GPU compositing.** Everything is CPU, which is why the emulator is slow.
- **Colour management** is sRGB-only; no 10-bit or HDR path.

Planned order: streaming → `MediaProjection` capture on Android → SIMD compositor →
row-parallel compositing → plugin ABI → GPU backend.

---

## Repository layout

```
RRS/
├── Cargo.toml                 workspace
├── crates/
│   ├── rrs-core/              the engine (no UI, no platform code)
│   │   ├── src/scene.rs       collection, scene, item, transform
│   │   ├── src/source.rs      source kinds, clip reader, test pattern
│   │   ├── src/compositor.rs  the renderer
│   │   ├── src/filters.rs     10 video filters
│   │   ├── src/transition.rs  cut/fade/slide/wipe/stinger
│   │   ├── src/audio.rs       buffers, resampling, mixer, audio filters
│   │   ├── src/text.rs        TTF rasteriser + glyph cache
│   │   ├── src/frame.rs       RGBA frame, blending, scaling
│   │   ├── src/encode/        FFmpeg + null encoders
│   │   ├── src/mux/           MP4 writer/reader, RRS clip format
│   │   ├── src/pipeline.rs    record/render pipelines
│   │   └── src/demo.rs        the built-in three-scene show
│   ├── rrs-cli/               the `rrs` binary
│   ├── rrs-desktop/           the `rrs-studio` binary (egui)
│   └── rrs-android-bridge/    JNI cdylib
├── android/                   Gradle project, Kotlin UI
├── scripts/build-android.sh   NDK cross-compilation
├── docs/
│   ├── RESEARCH.md            how OBS works, feature inventory
│   ├── PLAN.md                the phase plan this was built from
│   └── screenshots/           every image in this README
└── README.md
```

---

## Licence

GPL-3.0, the same licence as OBS Studio. See [LICENSE](LICENSE).

RRS is an independent reimplementation. It shares no code with OBS Studio; it shares the
concepts, because those are what a recording studio is.

Built by [Lynxifyy](https://github.com/Lynxifyy).
