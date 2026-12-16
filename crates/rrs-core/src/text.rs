//! Text rasterisation with embedded fonts.
//!
//! Three faces ship inside the binary so text looks identical on Linux, on
//! Windows, on macOS and on Android, where no system font path is guaranteed.

use crate::frame::Frame;
use crate::math::{Color, Rect, Vec2};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, OnceLock};

pub const REGULAR_TTF: &[u8] = include_bytes!("../assets/LiberationSans-Regular.ttf");
pub const BOLD_TTF: &[u8] = include_bytes!("../assets/LiberationSans-Bold.ttf");
pub const MONO_TTF: &[u8] = include_bytes!("../assets/DejaVuSansMono.ttf");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontFace {
    #[default]
    Sans,
    Bold,
    Mono,
}

impl FontFace {
    pub fn font(self) -> &'static FontVec {
        static SANS: OnceLock<FontVec> = OnceLock::new();
        static BOLD: OnceLock<FontVec> = OnceLock::new();
        static MONO: OnceLock<FontVec> = OnceLock::new();
        match self {
            FontFace::Sans => {
                SANS.get_or_init(|| FontVec::try_from_vec(REGULAR_TTF.to_vec()).unwrap())
            }
            FontFace::Bold => {
                BOLD.get_or_init(|| FontVec::try_from_vec(BOLD_TTF.to_vec()).unwrap())
            }
            FontFace::Mono => {
                MONO.get_or_init(|| FontVec::try_from_vec(MONO_TTF.to_vec()).unwrap())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outline {
    pub width: f32,
    #[serde(default = "default_outline_color")]
    pub color: Color,
}

fn default_outline_color() -> Color {
    Color::BLACK
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Background {
    #[serde(default = "default_bg_color")]
    pub color: Color,
    #[serde(default = "default_padding")]
    pub padding: f32,
    #[serde(default)]
    pub radius: f32,
}

fn default_bg_color() -> Color {
    Color::rgba(0, 0, 0, 160)
}

fn default_padding() -> f32 {
    12.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TextStyle {
    #[serde(default = "default_size")]
    pub size: f32,
    #[serde(default = "default_text_color")]
    pub color: Color,
    #[serde(default)]
    pub face: FontFace,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default = "default_line_spacing")]
    pub line_spacing: f32,
    #[serde(default)]
    pub outline: Option<Outline>,
    #[serde(default)]
    pub shadow: Option<Vec2>,
    #[serde(default)]
    pub shadow_color: Color,
    #[serde(default)]
    pub background: Option<Background>,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub letter_spacing: f32,
}

fn default_size() -> f32 {
    48.0
}

fn default_text_color() -> Color {
    Color::WHITE
}

fn default_line_spacing() -> f32 {
    1.15
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            size: default_size(),
            color: Color::WHITE,
            face: FontFace::Sans,
            align: TextAlign::Left,
            line_spacing: default_line_spacing(),
            outline: None,
            shadow: None,
            shadow_color: Color::rgba(0, 0, 0, 180),
            background: None,
            max_width: None,
            letter_spacing: 0.0,
        }
    }
}

impl TextStyle {
    pub fn line_height(&self) -> f32 {
        let font = self.face.font();
        let scaled = font.as_scaled(PxScale::from(self.size));
        (scaled.ascent() - scaled.descent() + scaled.line_gap()) * self.line_spacing
    }

    pub fn wrap(&self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for raw in text.split('\n') {
            match self.max_width {
                None => out.push(raw.to_string()),
                Some(limit) => {
                    let mut line = String::new();
                    for word in raw.split_whitespace() {
                        let candidate = if line.is_empty() {
                            word.to_string()
                        } else {
                            format!("{line} {word}")
                        };
                        if measure(&candidate, self).x > limit && !line.is_empty() {
                            out.push(std::mem::take(&mut line));
                            line = word.to_string();
                        } else {
                            line = candidate;
                        }
                    }
                    out.push(line);
                }
            }
        }
        out
    }

    pub fn measure(&self, text: &str) -> Vec2 {
        measure(text, self)
    }
}

/// Measure a single line (no wrapping) in pixels.
pub fn measure(text: &str, style: &TextStyle) -> Vec2 {
    let font = style.face.font();
    let scaled = font.as_scaled(PxScale::from(style.size));
    let mut width = 0.0f32;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(p) = prev {
            width += scaled.kern(p, id);
        }
        width += scaled.h_advance(id) + style.letter_spacing;
        prev = Some(id);
    }
    Vec2::new(width.max(0.0), style.line_height())
}

/// Measure a block of text, honouring wrapping.
pub fn measure_block(text: &str, style: &TextStyle) -> Vec2 {
    let lines = style.wrap(text);
    let width = lines
        .iter()
        .map(|l| measure(l, style).x)
        .fold(0.0f32, f32::max);
    Vec2::new(width, style.line_height() * lines.len().max(1) as f32)
}

/// Draw `text` with its anchor at `origin` (top-left for `TextAlign::Left`).
pub fn draw(target: &mut Frame, text: &str, origin: Vec2, style: &TextStyle) {
    let lines = style.wrap(text);
    let block = Vec2::new(
        lines
            .iter()
            .map(|l| measure(l, style).x)
            .fold(0.0f32, f32::max),
        style.line_height() * lines.len().max(1) as f32,
    );

    if let Some(bg) = &style.background {
        let pad = bg.padding;
        let rect = Rect::new(
            origin.x - pad,
            origin.y - pad,
            block.x + pad * 2.0,
            block.y + pad * 2.0,
        );
        target.fill_rect(rect, bg.color);
    }

    if let Some(offset) = style.shadow {
        for (i, line) in lines.iter().enumerate() {
            let x = line_origin(origin.x, &line_measure(line, style), style.align, block.x);
            let y = origin.y + i as f32 * style.line_height();
            raster_line(
                target,
                line,
                Vec2::new(x + offset.x, y + offset.y),
                style,
                style.shadow_color,
            );
        }
    }

    for (i, line) in lines.iter().enumerate() {
        let x = line_origin(origin.x, &line_measure(line, style), style.align, block.x);
        let y = origin.y + i as f32 * style.line_height();
        if let Some(outline) = &style.outline {
            let w = outline.width.max(1.0);
            for (dx, dy) in [
                (-w, 0.0),
                (w, 0.0),
                (0.0, -w),
                (0.0, w),
                (-w * 0.7, -w * 0.7),
                (w * 0.7, -w * 0.7),
                (-w * 0.7, w * 0.7),
                (w * 0.7, w * 0.7),
            ] {
                raster_line(
                    target,
                    line,
                    Vec2::new(x + dx, y + dy),
                    style,
                    outline.color,
                );
            }
        }
        raster_line(target, line, Vec2::new(x, y), style, style.color);
    }
}

fn line_measure(line: &str, style: &TextStyle) -> f32 {
    measure(line, style).x
}

fn line_origin(base: f32, line_width: &f32, align: TextAlign, block_width: f32) -> f32 {
    match align {
        TextAlign::Left => base,
        TextAlign::Center => base + (block_width - line_width) / 2.0,
        TextAlign::Right => base + block_width - line_width,
    }
}

/// A rasterised glyph at one size, positioned relative to a pen at (0, 0).
struct GlyphBitmap {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    coverage: Vec<f32>,
}

/// Glyph rasterisation is the most expensive part of drawing text, and the same
/// few hundred glyphs are drawn on every frame, so they are cached by face,
/// size and character.
fn glyph_bitmap(face: FontFace, size: f32, c: char) -> Option<Arc<GlyphBitmap>> {
    use std::collections::HashMap;
    type Key = (u8, u32, char);
    static CACHE: OnceLock<Mutex<HashMap<Key, Option<Arc<GlyphBitmap>>>>> = OnceLock::new();

    let key = (face as u8, size.to_bits(), c);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
        let bitmap = build_glyph(face, size, c).map(Arc::new);
        guard.insert(key, bitmap.clone());
        return bitmap;
    }
    build_glyph(face, size, c).map(Arc::new)
}

fn build_glyph(face: FontFace, size: f32, c: char) -> Option<GlyphBitmap> {
    let font = face.font();
    let scale = PxScale::from(size);
    let id = font.glyph_id(c);
    let glyph = id.with_scale_and_position(scale, ab_glyph::point(0.0, 0.0));
    let outline = font.outline_glyph(glyph)?;
    let bounds = outline.px_bounds();
    let width = bounds.width() as u32;
    let height = bounds.height() as u32;
    if width == 0 || height == 0 {
        return None;
    }
    let mut coverage = vec![0.0f32; (width * height) as usize];
    outline.draw(|gx, gy, value| {
        if gx < width && gy < height {
            coverage[(gy * width + gx) as usize] = value;
        }
    });
    Some(GlyphBitmap {
        left: bounds.min.x as i32,
        top: bounds.min.y as i32,
        width,
        height,
        coverage,
    })
}

fn raster_line(target: &mut Frame, line: &str, origin: Vec2, style: &TextStyle, color: Color) {
    let font = style.face.font();
    let scale = PxScale::from(style.size);
    let scaled = font.as_scaled(scale);
    let mut pen_x = origin.x;
    // Baseline: ascent below the top of the line box.
    let baseline = origin.y + scaled.ascent();
    let mut prev: Option<ab_glyph::GlyphId> = None;

    for c in line.chars() {
        let id = font.glyph_id(c);
        if let Some(p) = prev {
            pen_x += scaled.kern(p, id);
        }
        if let Some(bitmap) = glyph_bitmap(style.face, style.size, c) {
            // Glyphs are cached at whole-pixel offsets; the advance stays
            // fractional so the line keeps its natural rhythm.
            let x0 = pen_x.round() as i32 + bitmap.left;
            let y0 = baseline.round() as i32 + bitmap.top;
            for gy in 0..bitmap.height {
                for gx in 0..bitmap.width {
                    let coverage = bitmap.coverage[(gy * bitmap.width + gx) as usize];
                    if coverage <= 0.004 {
                        continue;
                    }
                    let x = x0 + gx as i32;
                    let y = y0 + gy as i32;
                    if x < 0 || y < 0 || x >= target.width as i32 || y >= target.height as i32 {
                        continue;
                    }
                    let px = color.with_alpha((color.a as f32 * coverage) as u8);
                    let i = target.index(x as u32, y as u32);
                    let mut dst = [0u8; 4];
                    dst.copy_from_slice(&target.data[i..i + 4]);
                    crate::frame::blend_over(&mut dst, px, crate::frame::BlendMode::Normal, 1.0);
                    target.data[i..i + 4].copy_from_slice(&dst);
                }
            }
        }
        pen_x += scaled.h_advance(id) + style.letter_spacing;
        prev = Some(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_is_positive_and_monotonic() {
        let style = TextStyle {
            size: 40.0,
            ..Default::default()
        };
        let a = measure("hello", &style);
        let b = measure("hello world", &style);
        assert!(a.x > 0.0);
        assert!(b.x > a.x);
    }

    #[test]
    fn draw_puts_pixels_on_canvas() {
        let mut f = Frame::new(200, 80);
        draw(
            &mut f,
            "RRS",
            Vec2::new(10.0, 10.0),
            &TextStyle {
                size: 48.0,
                color: Color::WHITE,
                ..Default::default()
            },
        );
        let lit = f.data.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(lit > 100, "only {lit} lit pixels");
    }

    #[test]
    fn wrapping_respects_max_width() {
        let style = TextStyle {
            size: 24.0,
            max_width: Some(120.0),
            ..Default::default()
        };
        let lines = style.wrap("the quick brown fox jumps over the lazy dog");
        assert!(lines.len() > 1);
        for line in &lines {
            assert!(measure(line, &style).x <= 121.0);
        }
    }

    #[test]
    fn alignment_shifts_origin() {
        let mut f = Frame::new(300, 100);
        let style = TextStyle {
            size: 32.0,
            color: Color::WHITE,
            align: TextAlign::Center,
            ..Default::default()
        };
        draw(&mut f, "centered", Vec2::new(0.0, 20.0), &style);
        let first_lit = f.data.chunks_exact(4).position(|p| p[3] > 0).unwrap_or(0);
        assert!(first_lit > 300, "text did not start after x=75");
    }
}
