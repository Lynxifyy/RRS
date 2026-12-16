//! Video filters.
//!
//! The set mirrors OBS' effect filters that make sense in a software pipeline:
//! colour correction, chroma/luma/colour key, crop & pad, scaling, scroll,
//! sharpen, image mask and render delay. Audio filters live in [`crate::audio`].

use crate::frame::{Frame, ScaleMode};
use crate::math::{Color, Rect};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct FilterCache {
    images: HashMap<PathBuf, Arc<Frame>>,
}

impl FilterCache {
    pub fn image(&mut self, path: &PathBuf) -> Result<Arc<Frame>> {
        if let Some(f) = self.images.get(path) {
            return Ok(f.clone());
        }
        let frame = Arc::new(Frame::load_png(path)?);
        self.images.insert(path.clone(), frame.clone());
        Ok(frame)
    }

    pub fn clear(&mut self) {
        self.images.clear();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Filter {
    /// Brightness/contrast/saturation/gamma/hue/opacity, the workhorse grade.
    ColorCorrection {
        #[serde(default)]
        brightness: f32,
        #[serde(default = "one")]
        contrast: f32,
        #[serde(default = "one")]
        saturation: f32,
        #[serde(default = "one")]
        gamma: f32,
        #[serde(default)]
        hue_shift: f32,
        #[serde(default = "one")]
        opacity: f32,
    },
    ChromaKey {
        #[serde(default = "green")]
        key: Color,
        #[serde(default = "default_similarity")]
        similarity: f32,
        #[serde(default = "default_smoothness")]
        smoothness: f32,
        #[serde(default = "default_spill")]
        spill: f32,
    },
    LumaKey {
        #[serde(default)]
        min: f32,
        #[serde(default = "one")]
        max: f32,
        #[serde(default = "default_smoothness")]
        smoothness: f32,
    },
    ColorKey {
        #[serde(default = "black")]
        color: Color,
        #[serde(default = "default_similarity")]
        similarity: f32,
    },
    CropPad {
        #[serde(default)]
        left: i32,
        #[serde(default)]
        top: i32,
        #[serde(default)]
        right: i32,
        #[serde(default)]
        bottom: i32,
        #[serde(default = "black")]
        color: Color,
    },
    Scale {
        width: u32,
        height: u32,
        #[serde(default)]
        mode: ScaleMode,
    },
    Scroll {
        #[serde(default = "default_scroll_speed")]
        speed_x: f32,
        #[serde(default)]
        speed_y: f32,
    },
    Sharpen {
        #[serde(default = "default_sharpen")]
        amount: f32,
    },
    ImageMask {
        path: PathBuf,
        #[serde(default)]
        invert: bool,
        /// Keep the source alpha instead of replacing it.
        #[serde(default)]
        keep_alpha: bool,
    },
    /// Holds the last `frames` frames; the compositor owns the queue.
    RenderDelay {
        #[serde(default = "default_delay")]
        frames: u32,
    },
}

fn one() -> f32 {
    1.0
}
fn green() -> Color {
    Color::rgb(0, 255, 0)
}
fn black() -> Color {
    Color::BLACK
}
fn default_similarity() -> f32 {
    0.4
}
fn default_smoothness() -> f32 {
    0.08
}
fn default_spill() -> f32 {
    0.1
}
fn default_scroll_speed() -> f32 {
    50.0
}
fn default_sharpen() -> f32 {
    0.5
}
fn default_delay() -> u32 {
    5
}

impl Filter {
    pub fn name(&self) -> &'static str {
        match self {
            Filter::ColorCorrection { .. } => "Color Correction",
            Filter::ChromaKey { .. } => "Chroma Key",
            Filter::LumaKey { .. } => "Luma Key",
            Filter::ColorKey { .. } => "Color Key",
            Filter::CropPad { .. } => "Crop/Pad",
            Filter::Scale { .. } => "Scaling/Aspect Ratio",
            Filter::Scroll { .. } => "Scroll",
            Filter::Sharpen { .. } => "Sharpen",
            Filter::ImageMask { .. } => "Image Mask/Blend",
            Filter::RenderDelay { .. } => "Render Delay",
        }
    }

    pub fn delay_frames(&self) -> Option<u32> {
        match self {
            Filter::RenderDelay { frames } => Some(*frames),
            _ => None,
        }
    }

    pub fn apply(&self, frame: &mut Frame, t: f64, cache: &mut FilterCache) -> Result<()> {
        match self {
            Filter::ColorCorrection {
                brightness,
                contrast,
                saturation,
                gamma,
                hue_shift,
                opacity,
            } => {
                color_correction(
                    frame,
                    *brightness,
                    *contrast,
                    *saturation,
                    *gamma,
                    *hue_shift,
                    *opacity,
                );
                Ok(())
            }
            Filter::ChromaKey {
                key,
                similarity,
                smoothness,
                spill,
            } => {
                chroma_key(frame, *key, *similarity, *smoothness, *spill);
                Ok(())
            }
            Filter::LumaKey {
                min,
                max,
                smoothness,
            } => {
                luma_key(frame, *min, *max, *smoothness);
                Ok(())
            }
            Filter::ColorKey { color, similarity } => {
                color_key(frame, *color, *similarity);
                Ok(())
            }
            Filter::CropPad {
                left,
                top,
                right,
                bottom,
                color,
            } => {
                *frame = crop_pad(frame, *left, *top, *right, *bottom, *color);
                Ok(())
            }
            Filter::Scale {
                width,
                height,
                mode,
            } => {
                *frame = frame.resize(*width, *height, *mode);
                Ok(())
            }
            Filter::Scroll { speed_x, speed_y } => {
                scroll(frame, *speed_x, *speed_y, t);
                Ok(())
            }
            Filter::Sharpen { amount } => {
                sharpen(frame, *amount);
                Ok(())
            }
            Filter::ImageMask {
                path,
                invert,
                keep_alpha,
            } => {
                let mask = cache.image(path)?;
                apply_mask(frame, &mask, *invert, *keep_alpha);
                Ok(())
            }
            // Handled by the compositor's delay queue.
            Filter::RenderDelay { .. } => Ok(()),
        }
    }
}

fn color_correction(
    frame: &mut Frame,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    gamma: f32,
    hue_shift: f32,
    opacity: f32,
) {
    let gamma = if gamma <= 0.001 { 1.0 } else { gamma };
    let inv_gamma = 1.0 / gamma;
    let do_gamma = (gamma - 1.0).abs() > 1e-3;
    let hue = hue_shift / 360.0;
    let do_hue = hue.abs() > 1e-4;
    let do_sat = (saturation - 1.0).abs() > 1e-4;
    let alpha = opacity.clamp(0.0, 1.0);
    for px in frame.data.chunks_exact_mut(4) {
        let mut r = px[0] as f32 / 255.0;
        let mut g = px[1] as f32 / 255.0;
        let mut b = px[2] as f32 / 255.0;
        r = ((r + brightness).clamp(0.0, 1.0) - 0.5) * contrast + 0.5;
        g = ((g + brightness).clamp(0.0, 1.0) - 0.5) * contrast + 0.5;
        b = ((b + brightness).clamp(0.0, 1.0) - 0.5) * contrast + 0.5;
        if do_sat {
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            r = luma + (r - luma) * saturation;
            g = luma + (g - luma) * saturation;
            b = luma + (b - luma) * saturation;
        }
        if do_gamma {
            r = r.clamp(0.0, 1.0).powf(inv_gamma);
            g = g.clamp(0.0, 1.0).powf(inv_gamma);
            b = b.clamp(0.0, 1.0).powf(inv_gamma);
        }
        if do_hue {
            let c = Color::rgba(
                (r.clamp(0.0, 1.0) * 255.0) as u8,
                (g.clamp(0.0, 1.0) * 255.0) as u8,
                (b.clamp(0.0, 1.0) * 255.0) as u8,
                255,
            );
            let (h, s, v) = c.to_hsv();
            let shifted = Color::from_hsv(h + hue, s, v, 255);
            r = shifted.r as f32 / 255.0;
            g = shifted.g as f32 / 255.0;
            b = shifted.b as f32 / 255.0;
        }
        px[0] = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[1] = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[2] = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[3] = (px[3] as f32 * alpha + 0.5) as u8;
    }
}

fn yuv(c: Color) -> (f32, f32) {
    let r = c.r as f32;
    let g = c.g as f32;
    let b = c.b as f32;
    let u = -0.14713 * r - 0.28886 * g + 0.436 * b;
    let v = 0.615 * r - 0.51499 * g - 0.10001 * b;
    (u, v)
}

fn chroma_key(frame: &mut Frame, key: Color, similarity: f32, smoothness: f32, spill: f32) {
    let (ku, kv) = yuv(key);
    let low = similarity * 320.0;
    let high = low + smoothness.max(0.001) * 320.0;
    for px in frame.data.chunks_exact_mut(4) {
        let c = Color::rgba(px[0], px[1], px[2], px[3]);
        let (u, v) = yuv(c);
        let dist = ((u - ku).powi(2) + (v - kv).powi(2)).sqrt();
        let a = if dist <= low {
            0.0
        } else if dist >= high {
            1.0
        } else {
            let t = (dist - low) / (high - low);
            t * t * (3.0 - 2.0 * t)
        };
        px[3] = (px[3] as f32 * a).round() as u8;
        if spill > 0.0 && a < 1.0 {
            let avg = ((px[0] as f32) + (px[2] as f32)) / 2.0;
            let amount = (1.0 - a) * spill;
            px[1] = (px[1] as f32 * (1.0 - amount) + avg * amount).round() as u8;
        }
    }
}

fn luma_key(frame: &mut Frame, min: f32, max: f32, smoothness: f32) {
    let s = smoothness.max(0.001);
    for px in frame.data.chunks_exact_mut(4) {
        let l = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
        let lo = smoothstep(min - s, min + s, l);
        let hi = 1.0 - smoothstep(max - s, max + s, l);
        let a = lo.min(hi).clamp(0.0, 1.0);
        px[3] = (px[3] as f32 * a).round() as u8;
    }
}

fn color_key(frame: &mut Frame, key: Color, similarity: f32) {
    let limit = similarity * 441.67;
    for px in frame.data.chunks_exact_mut(4) {
        let dr = px[0] as f32 - key.r as f32;
        let dg = px[1] as f32 - key.g as f32;
        let db = px[2] as f32 - key.b as f32;
        let dist = (dr * dr + dg * dg + db * db).sqrt();
        if dist <= limit {
            px[3] = 0;
        }
    }
}

fn crop_pad(frame: &Frame, left: i32, top: i32, right: i32, bottom: i32, color: Color) -> Frame {
    let w = frame.width as i32 - left - right;
    let h = frame.height as i32 - top - bottom;
    let w = w.max(1) as u32;
    let h = h.max(1) as u32;
    let mut out = Frame::filled(w, h, color);
    // Source offset inside the destination.
    let dx = (-left).max(0);
    let dy = (-top).max(0);
    let sx = left.max(0);
    let sy = top.max(0);
    let copy_w = (frame.width as i32 - sx).min(w as i32 - dx).max(0) as u32;
    let copy_h = (frame.height as i32 - sy).min(h as i32 - dy).max(0) as u32;
    for y in 0..copy_h {
        let src_start = frame.index(sx as u32, sy as u32 + y);
        let dst_start = out.index(dx as u32, dy as u32 + y);
        let n = (copy_w * 4) as usize;
        out.data[dst_start..dst_start + n].copy_from_slice(&frame.data[src_start..src_start + n]);
    }
    out
}

fn scroll(frame: &mut Frame, speed_x: f32, speed_y: f32, t: f64) {
    let src = frame.clone();
    let ox = (speed_x as f64 * t).rem_euclid(frame.width as f64) as f32;
    let oy = (speed_y as f64 * t).rem_euclid(frame.height as f64) as f32;
    for y in 0..frame.height {
        let sy = (y as f32 + oy).rem_euclid(frame.height as f32);
        for x in 0..frame.width {
            let sx = (x as f32 + ox).rem_euclid(frame.width as f32);
            let c = src.sample_bilinear(sx + 0.5, sy + 0.5);
            frame.set_pixel(x, y, c);
        }
    }
}

fn sharpen(frame: &mut Frame, amount: f32) {
    let amount = amount.clamp(0.0, 1.0);
    if amount <= 0.0 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }
    let src = frame.data.clone();
    let data = &mut frame.data;
    let at = |x: usize, y: usize, c: usize| src[(y * w + x) * 4 + c] as f32;
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y2 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x2 = (x + 1).min(w - 1);
            let base = (y * w + x) * 4;
            for c in 0..3 {
                let sum = at(x0, y0, c)
                    + at(x, y0, c)
                    + at(x2, y0, c)
                    + at(x0, y, c)
                    + at(x2, y, c)
                    + at(x0, y2, c)
                    + at(x, y2, c)
                    + at(x2, y2, c);
                let center = at(x, y, c);
                let sharp = 9.0 * center - sum;
                let orig = src[base + c] as f32;
                data[base + c] = (orig + (sharp - orig) * amount).clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn apply_mask(frame: &mut Frame, mask: &Frame, invert: bool, keep_alpha: bool) {
    for y in 0..frame.height {
        for x in 0..frame.width {
            let m = mask.sample_bilinear(
                (x as f32 + 0.5) * mask.width as f32 / frame.width as f32,
                (y as f32 + 0.5) * mask.height as f32 / frame.height as f32,
            );
            let mut a = m.luma();
            if invert {
                a = 1.0 - a;
            }
            let i = frame.index(x, y);
            let alpha = if keep_alpha {
                frame.data[i + 3] as f32 / 255.0 * a
            } else {
                a
            };
            frame.data[i + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Run a chain of filters over a frame.
pub fn apply_chain(
    filters: &[Filter],
    frame: &mut Frame,
    t: f64,
    cache: &mut FilterCache,
) -> Result<()> {
    for f in filters {
        f.apply(frame, t, cache)?;
    }
    Ok(())
}

/// Find the render-delay filter in a chain, if any.
pub fn delay_of(filters: &[Filter]) -> Option<u32> {
    filters.iter().find_map(|f| f.delay_frames())
}

/// Parse a `#rrggbb` colour from user input.
pub fn parse_color(text: &str) -> Result<Color> {
    Color::from_hex(text).ok_or_else(|| Error::Config(format!("bad colour {text:?}")))
}

/// Helper used by the UI: a frame's average colour, for thumbnails.
pub fn average_color(frame: &Frame) -> Color {
    let mut acc = [0u64; 4];
    for px in frame.data.chunks_exact(4) {
        for i in 0..4 {
            acc[i] += px[i] as u64;
        }
    }
    let n = (frame.width as u64 * frame.height as u64).max(1);
    Color::rgba(
        (acc[0] / n) as u8,
        (acc[1] / n) as u8,
        (acc[2] / n) as u8,
        (acc[3] / n) as u8,
    )
}

/// Scale a frame to fit inside `bounds` preserving aspect ratio.
pub fn fit_into(frame: &Frame, bounds: Rect) -> Rect {
    let sx = bounds.w / frame.width as f32;
    let sy = bounds.h / frame.height as f32;
    let s = sx.min(sy);
    let w = frame.width as f32 * s;
    let h = frame.height as f32 * s;
    Rect::new(
        bounds.x + (bounds.w - w) / 2.0,
        bounds.y + (bounds.h - h) / 2.0,
        w,
        h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_correction_brightness_and_opacity() {
        let mut f = Frame::filled(2, 2, Color::rgb(100, 100, 100));
        Filter::ColorCorrection {
            brightness: 0.2,
            contrast: 1.0,
            saturation: 1.0,
            gamma: 1.0,
            hue_shift: 0.0,
            opacity: 0.5,
        }
        .apply(&mut f, 0.0, &mut FilterCache::default())
        .unwrap();
        let px = f.pixel(0, 0);
        assert_eq!(px.r, 151);
        assert_eq!(px.a, 128);
    }

    #[test]
    fn chroma_key_removes_green() {
        let mut f = Frame::new(2, 1);
        f.set_pixel(0, 0, Color::rgb(0, 255, 0));
        f.set_pixel(1, 0, Color::rgb(255, 0, 0));
        Filter::ChromaKey {
            key: Color::rgb(0, 255, 0),
            similarity: 0.4,
            smoothness: 0.08,
            spill: 0.1,
        }
        .apply(&mut f, 0.0, &mut FilterCache::default())
        .unwrap();
        assert_eq!(f.pixel(0, 0).a, 0);
        assert_eq!(f.pixel(1, 0).a, 255);
    }

    #[test]
    fn luma_key_keeps_bright() {
        let mut f = Frame::new(2, 1);
        f.set_pixel(0, 0, Color::rgb(10, 10, 10));
        f.set_pixel(1, 0, Color::rgb(240, 240, 240));
        Filter::LumaKey {
            min: 0.5,
            max: 1.0,
            smoothness: 0.02,
        }
        .apply(&mut f, 0.0, &mut FilterCache::default())
        .unwrap();
        assert_eq!(f.pixel(0, 0).a, 0);
        assert_eq!(f.pixel(1, 0).a, 255);
    }

    #[test]
    fn crop_pad_changes_dimensions() {
        let f = Frame::filled(100, 50, Color::WHITE);
        let out = crop_pad(&f, 10, 5, 20, 5, Color::BLACK);
        assert_eq!((out.width, out.height), (70, 40));
        let grown = crop_pad(&f, -10, 0, 0, 0, Color::BLACK);
        assert_eq!(grown.width, 110);
        assert_eq!(grown.pixel(0, 0), Color::BLACK);
        assert_eq!(grown.pixel(20, 0), Color::WHITE);
    }

    #[test]
    fn scale_filter_resizes() {
        let mut f = Frame::filled(100, 50, Color::rgb(9, 9, 9));
        Filter::Scale {
            width: 20,
            height: 10,
            mode: ScaleMode::Bilinear,
        }
        .apply(&mut f, 0.0, &mut FilterCache::default())
        .unwrap();
        assert_eq!((f.width, f.height), (20, 10));
    }

    #[test]
    fn delay_filter_is_recognised() {
        let chain = vec![
            Filter::Sharpen { amount: 0.2 },
            Filter::RenderDelay { frames: 3 },
        ];
        assert_eq!(delay_of(&chain), Some(3));
    }

    #[test]
    fn average_color_of_solid_frame() {
        let f = Frame::filled(4, 4, Color::rgb(10, 20, 30));
        assert_eq!(average_color(&f), Color::rgb(10, 20, 30));
    }
}
