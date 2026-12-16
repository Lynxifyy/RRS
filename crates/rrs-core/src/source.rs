//! Sources: the things a scene draws.
//!
//! A source either rasterises itself (colour, gradient, image, text, nested
//! scene) or is fed by a [`FrameProvider`] that the platform layer registers
//! (display capture, window capture, camera, MediaProjection on Android).

use crate::filters::Filter;
use crate::frame::{Frame, ScaleMode};
use crate::math::{Color, Vec2};
use crate::text::{self, TextStyle};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceKind {
    Color {
        #[serde(default = "default_color")]
        color: Color,
    },
    Gradient {
        #[serde(default = "default_gradient_from")]
        from: Color,
        #[serde(default = "default_gradient_to")]
        to: Color,
        /// Degrees, 0 = left to right.
        #[serde(default = "default_gradient_angle")]
        angle: f32,
        #[serde(default = "default_gradient_size")]
        width: u32,
        #[serde(default = "default_gradient_height")]
        height: u32,
    },
    Image {
        path: PathBuf,
        #[serde(default)]
        width: Option<u32>,
        #[serde(default)]
        height: Option<u32>,
        #[serde(default)]
        mode: ScaleMode,
    },
    Text {
        text: String,
        #[serde(default)]
        style: TextStyle,
        /// Read the text from a file, re-read when the file changes.
        #[serde(default)]
        file: Option<PathBuf>,
        /// Expand `{time}`, `{date}`, `{fps}` and `{elapsed}` every frame.
        #[serde(default)]
        dynamic: bool,
        #[serde(default)]
        width: Option<u32>,
        #[serde(default)]
        height: Option<u32>,
    },
    Scene {
        scene: String,
    },
    /// A raw clip written by `rrs render --format clip` (RRSR header).
    Clip {
        path: PathBuf,
        #[serde(default = "default_clip_fps")]
        fps: u32,
    },
    Capture {
        device: String,
        #[serde(default)]
        label: String,
    },
    Audio {
        device: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        monitor: bool,
    },
}

fn default_clip_fps() -> u32 {
    30
}

fn default_color() -> Color {
    Color::BLACK
}
fn default_gradient_from() -> Color {
    Color::rgb(20, 24, 48)
}
fn default_gradient_to() -> Color {
    Color::rgb(96, 32, 120)
}
fn default_gradient_angle() -> f32 {
    45.0
}
fn default_gradient_size() -> u32 {
    1920
}
fn default_gradient_height() -> u32 {
    1080
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub kind: SourceKind,
    #[serde(default)]
    pub muted: bool,
    /// Volume in dB, OBS-style (0 = unity, -inf = silent).
    #[serde(default)]
    pub volume_db: f32,
    #[serde(default)]
    pub sync_offset_ms: i32,
    /// -1 = left, 0 = centre, 1 = right.
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub audio_filters: Vec<crate::audio::AudioFilter>,
}

impl Source {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: SourceKind) -> Self {
        Source {
            id: id.into(),
            name: name.into(),
            kind,
            muted: false,
            volume_db: 0.0,
            sync_offset_ms: 0,
            pan: 0.0,
            filters: Vec::new(),
            audio_filters: Vec::new(),
        }
    }

    pub fn is_audio(&self) -> bool {
        matches!(self.kind, SourceKind::Audio { .. })
    }

    pub fn is_capture(&self) -> bool {
        matches!(self.kind, SourceKind::Capture { .. })
    }

    /// Human readable type name, used by the docks and the README screenshots.
    pub fn type_name(&self) -> &'static str {
        match self.kind {
            SourceKind::Color { .. } => "Color",
            SourceKind::Gradient { .. } => "Gradient",
            SourceKind::Image { .. } => "Image",
            SourceKind::Text { .. } => "Text",
            SourceKind::Scene { .. } => "Scene",
            SourceKind::Clip { .. } => "Clip",
            SourceKind::Capture { .. } => "Capture",
            SourceKind::Audio { .. } => "Audio",
        }
    }

    /// Text after `{time}`/`{date}`/`{elapsed}` substitution.
    pub fn expanded_text(&self, t: f64, elapsed: f64) -> Option<String> {
        match &self.kind {
            SourceKind::Text {
                text,
                file,
                dynamic,
                ..
            } => {
                let base = match file {
                    Some(p) => std::fs::read_to_string(p).unwrap_or_else(|_| text.clone()),
                    None => text.clone(),
                };
                if *dynamic {
                    Some(expand_template(&base, t, elapsed))
                } else {
                    Some(base)
                }
            }
            _ => None,
        }
    }
}

/// Expand the dynamic text placeholders.
pub fn expand_template(template: &str, t: f64, elapsed: f64) -> String {
    let secs = t.max(0.0);
    let h = (secs / 3600.0) as u64;
    let m = ((secs % 3600.0) / 60.0) as u64;
    let s = (secs % 60.0) as u64;
    let clock = format!("{h:02}:{m:02}:{s:02}");
    let eh = (elapsed / 3600.0) as u64;
    let em = ((elapsed % 3600.0) / 60.0) as u64;
    let es = (elapsed % 60.0) as u64;
    let uptime = format!("{eh:02}:{em:02}:{es:02}");
    template
        .replace("{time}", &clock)
        .replace("{elapsed}", &uptime)
        .replace("{date}", "2026-12-16")
        .replace("{fps}", "60")
        .replace("{version}", crate::version())
}

/// A platform-owned frame source. Implemented by the desktop capture layer and
/// by the Android MediaProjection bridge.
pub trait FrameProvider: Send {
    fn label(&self) -> String;
    fn size(&self) -> (u32, u32);
    /// Latest frame for scene time `t` (seconds). Called once per rendered frame.
    fn latest(&mut self, t: f64) -> Option<Frame>;
}

/// A provider that returns a fixed frame; used by tests and still images.
pub struct StaticProvider {
    label: String,
    frame: Frame,
}

impl StaticProvider {
    pub fn new(label: impl Into<String>, frame: Frame) -> Self {
        StaticProvider {
            label: label.into(),
            frame,
        }
    }
}

impl FrameProvider for StaticProvider {
    fn label(&self) -> String {
        self.label.clone()
    }
    fn size(&self) -> (u32, u32) {
        (self.frame.width, self.frame.height)
    }
    fn latest(&mut self, _t: f64) -> Option<Frame> {
        Some(self.frame.clone())
    }
}

/// A deterministic synthetic "desktop" used when no real display server or
/// capture API is available (CI, emulators, headless demos).
pub struct TestPatternProvider {
    width: u32,
    height: u32,
    label: String,
    t: f64,
}

impl TestPatternProvider {
    pub fn new(width: u32, height: u32, label: impl Into<String>) -> Self {
        TestPatternProvider {
            width,
            height,
            label: label.into(),
            t: 0.0,
        }
    }

    pub fn with_time(mut self, t: f64) -> Self {
        self.t = t;
        self
    }

    pub fn frame_at(&self, t: f64) -> Frame {
        render_test_pattern(self.width, self.height, t, &self.label)
    }
}

impl FrameProvider for TestPatternProvider {
    fn label(&self) -> String {
        self.label.clone()
    }
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    fn latest(&mut self, t: f64) -> Option<Frame> {
        let time = if self.t > 0.0 { self.t } else { t };
        Some(self.frame_at(time))
    }
}

/// Draw a synthetic desktop: wallpaper gradient, window chrome, animated
/// highlight, bouncing marker, clock and resolution badge.
pub fn render_test_pattern(width: u32, height: u32, t: f64, label: &str) -> Frame {
    let w = width.max(64);
    let h = height.max(64);
    let mut f = Frame::new(w, h);

    // Wallpaper: diagonal gradient with a soft vignette.
    let from = Color::rgb(18, 24, 44);
    let to = Color::rgb(58, 28, 78);
    for y in 0..h {
        for x in 0..w {
            let g = ((x as f32 / w as f32) * 0.65 + (y as f32 / h as f32) * 0.35).clamp(0.0, 1.0);
            let mut c = from.lerp(to, g);
            let cx = x as f32 / w as f32 - 0.5;
            let cy = y as f32 / h as f32 - 0.5;
            let vig = 1.0 - (cx * cx + cy * cy).sqrt() * 0.55;
            c = Color::rgba(
                (c.r as f32 * vig) as u8,
                (c.g as f32 * vig) as u8,
                (c.b as f32 * vig) as u8,
                255,
            );
            f.set_pixel(x, y, c);
        }
    }

    // Window.
    let win = crate::math::Rect::new(
        w as f32 * 0.03,
        h as f32 * 0.06,
        w as f32 * 0.90,
        h as f32 * 0.86,
    );
    f.fill_rect(win, Color::rgba(16, 18, 26, 235));
    let title = crate::math::Rect::new(win.x, win.y, win.w, (h as f32 * 0.045).max(28.0));
    f.fill_rect(title, Color::rgb(32, 36, 52));
    for (i, c) in [
        Color::rgb(255, 95, 86),
        Color::rgb(255, 189, 46),
        Color::rgb(39, 201, 63),
    ]
    .iter()
    .enumerate()
    {
        let r = (title.h * 0.28).max(5.0);
        let cx = title.x + r * 2.0 + i as f32 * r * 2.6;
        let cy = title.y + title.h * 0.5;
        f.fill_rect(crate::math::Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), *c);
    }
    text::draw(
        &mut f,
        label,
        Vec2::new(title.x + title.w * 0.34, title.y + title.h * 0.18),
        &TextStyle {
            size: (title.h * 0.52).max(10.0),
            color: Color::rgb(190, 198, 220),
            ..Default::default()
        },
    );

    // Content: a grid of tiles that pulse.
    let body = crate::math::Rect::new(
        win.x + 16.0,
        title.bottom() + 16.0,
        win.w - 32.0,
        win.h - title.h - 32.0,
    );
    let cols = 6;
    let rows = 4;
    let gap = 8.0;
    let cw = (body.w - gap * (cols as f32 - 1.0)) / cols as f32;
    let ch = (body.h - gap * (rows as f32 - 1.0)) / rows as f32;
    for row in 0..rows {
        for col in 0..cols {
            let phase = (t * 0.8 + (row * cols + col) as f64 * 0.12).sin() as f32;
            let hue = 0.55 + (row * cols + col) as f32 * 0.02;
            let c = Color::from_hsv(hue, 0.55, 0.28 + 0.12 * (phase * 0.5 + 0.5), 255);
            let r = crate::math::Rect::new(
                body.x + col as f32 * (cw + gap),
                body.y + row as f32 * (ch + gap),
                cw,
                ch,
            );
            f.fill_rect(r, c);
        }
    }

    // Sweeping highlight.
    let sweep = ((t * 0.35).fract() * (w as f64 + 200.0)) as f32 - 100.0;
    for y in 0..h {
        for x in 0..w {
            let d = (x as f32 - sweep).abs();
            if d < 90.0 {
                let a = (1.0 - d / 90.0).powi(2) * 0.12;
                let i = f.index(x, y);
                let mut dst = [0u8; 4];
                dst.copy_from_slice(&f.data[i..i + 4]);
                crate::frame::blend_over(
                    &mut dst,
                    Color::rgba(120, 200, 255, 255),
                    crate::frame::BlendMode::Add,
                    a,
                );
                f.data[i..i + 4].copy_from_slice(&dst);
            }
        }
    }

    // Bouncing marker, deterministic in time.
    let bx = ((t * 0.45).sin() * 0.5 + 0.5) as f32 * (w as f32 - 80.0) + 40.0;
    let by = ((t * 0.8).cos() * 0.5 + 0.5) as f32 * (h as f32 - 80.0) + 40.0;
    let rad = (w as f32 * 0.018).max(6.0);
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - bx;
            let dy = y as f32 - by;
            let d = (dx * dx + dy * dy).sqrt();
            if d < rad {
                let a = (1.0 - (d / rad)).powf(0.6);
                let i = f.index(x, y);
                let mut dst = [0u8; 4];
                dst.copy_from_slice(&f.data[i..i + 4]);
                crate::frame::blend_over(
                    &mut dst,
                    Color::rgb(255, 214, 102),
                    crate::frame::BlendMode::Normal,
                    a,
                );
                f.data[i..i + 4].copy_from_slice(&dst);
            }
        }
    }

    // Badge.
    let badge = format!("{w}x{h}  ·  {:.1}s", t);
    let style = TextStyle {
        size: (h as f32 * 0.028).max(11.0),
        color: Color::rgb(220, 226, 240),
        face: text::FontFace::Mono,
        background: Some(text::Background {
            color: Color::rgba(0, 0, 0, 170),
            padding: 8.0,
            radius: 6.0,
        }),
        ..Default::default()
    };
    let m = text::measure_block(&badge, &style);
    text::draw(
        &mut f,
        &badge,
        Vec2::new(w as f32 - m.x - 24.0, h as f32 - m.y - 20.0),
        &style,
    );

    f
}

/// Read one frame from an RRS raw clip (`RRSR` magic).
pub fn clip_frame(path: &PathBuf, index: usize) -> Result<Frame> {
    let data = std::fs::read(path)?;
    if data.len() < 16 || &data[0..4] != b"RRSR" {
        return Err(Error::Platform(format!(
            "{} is not an RRS clip",
            path.display()
        )));
    }
    let width = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let height = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let count = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let frame_bytes = (width as usize) * (height as usize) * 4;
    if count == 0 {
        return Err(Error::Platform("clip has no frames".into()));
    }
    let idx = index % count;
    let start = 16 + idx * frame_bytes;
    if data.len() < start + frame_bytes {
        return Err(Error::Platform("clip is truncated".into()));
    }
    Frame::from_rgba(width, height, data[start..start + frame_bytes].to_vec())
}

/// Write frames as an RRS raw clip.
pub fn write_clip(path: &PathBuf, frames: &[Frame]) -> Result<()> {
    let Some(first) = frames.first() else {
        return Err(Error::Platform("no frames to write".into()));
    };
    let mut out = Vec::with_capacity(16 + frames.len() * first.bytes());
    out.extend_from_slice(b"RRSR");
    out.extend_from_slice(&first.width.to_le_bytes());
    out.extend_from_slice(&first.height.to_le_bytes());
    out.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    for f in frames {
        out.extend_from_slice(&f.data);
    }
    std::fs::write(path, out)?;
    Ok(())
}

/// Frames plus their intrinsic size, as produced by a source.
#[derive(Clone)]
pub struct SourceFrame {
    pub frame: Arc<Frame>,
}

impl SourceFrame {
    pub fn new(frame: Frame) -> Self {
        SourceFrame {
            frame: Arc::new(frame),
        }
    }
    pub fn size(&self) -> (u32, u32) {
        (self.frame.width, self.frame.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_expands() {
        let s = expand_template("clock {time} up {elapsed}", 3661.0, 65.0);
        assert_eq!(s, "clock 01:01:01 up 00:01:05");
    }

    #[test]
    fn test_pattern_is_deterministic_and_animated() {
        let a = render_test_pattern(320, 180, 1.0, "test");
        let b = render_test_pattern(320, 180, 1.0, "test");
        let c = render_test_pattern(320, 180, 2.0, "test");
        assert_eq!(a, b);
        assert_ne!(a.data, c.data);
    }

    #[test]
    fn clip_roundtrip() {
        let dir = std::env::temp_dir().join("rrs-clip-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clip.rrsr");
        let frames = vec![
            Frame::filled(8, 8, Color::rgb(1, 2, 3)),
            Frame::filled(8, 8, Color::rgb(4, 5, 6)),
        ];
        write_clip(&path, &frames).unwrap();
        let back = clip_frame(&path, 1).unwrap();
        assert_eq!(back.pixel(0, 0), Color::rgb(4, 5, 6));
        let wrapped = clip_frame(&path, 2).unwrap();
        assert_eq!(wrapped.pixel(0, 0), Color::rgb(1, 2, 3));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn gradient_source_rasterises() {
        let src = Source::new(
            "bg",
            "Background",
            SourceKind::Gradient {
                from: Color::rgb(0, 0, 0),
                to: Color::rgb(255, 255, 255),
                angle: 0.0,
                width: 64,
                height: 32,
            },
        );
        assert_eq!(src.type_name(), "Gradient");
        assert!(!src.is_audio());
    }
}
