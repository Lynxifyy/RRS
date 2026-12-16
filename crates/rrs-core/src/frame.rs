//! RGBA8 frame buffer: storage, sampling, scaling, blending, PNG and I420.

use crate::math::{Color, Rect};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A non-premultiplied RGBA8 image. Row-major, tightly packed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Frame {
        Frame {
            width: width.max(1),
            height: height.max(1),
            data: vec![0; (width.max(1) * height.max(1) * 4) as usize],
        }
    }

    pub fn from_rgba(width: u32, height: u32, data: Vec<u8>) -> Result<Frame> {
        let need = (width as usize) * (height as usize) * 4;
        if data.len() != need {
            return Err(Error::Platform(format!(
                "frame buffer is {} bytes, expected {need} for {width}x{height}",
                data.len()
            )));
        }
        Ok(Frame {
            width,
            height,
            data,
        })
    }

    pub fn filled(width: u32, height: u32, color: Color) -> Frame {
        let mut f = Frame::new(width, height);
        f.clear(color);
        f
    }

    pub fn clear(&mut self, color: Color) {
        let px = color.to_array();
        for chunk in self.data.chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
    }

    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    #[inline]
    pub fn index(&self, x: u32, y: u32) -> usize {
        ((y * self.width + x) * 4) as usize
    }

    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> Color {
        if x >= self.width || y >= self.height {
            return Color::TRANSPARENT;
        }
        let i = self.index(x, y);
        Color::rgba(
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        )
    }

    #[inline]
    pub fn set_pixel(&mut self, x: u32, y: u32, c: Color) {
        if x >= self.width || y >= self.height {
            return;
        }
        let i = self.index(x, y);
        self.data[i] = c.r;
        self.data[i + 1] = c.g;
        self.data[i + 2] = c.b;
        self.data[i + 3] = c.a;
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        if let Some((x0, y0, x1, y1)) = rect.pixel_bounds(self.width, self.height) {
            for y in y0..y1 {
                for x in x0..x1 {
                    self.set_pixel(x as u32, y as u32, color);
                }
            }
        }
    }

    /// Draw a 1px rectangle outline, clipped to the frame.
    pub fn stroke_rect(&mut self, rect: Rect, color: Color, thickness: u32) {
        let t = thickness.max(1) as f32;
        self.fill_rect(Rect::new(rect.x, rect.y, rect.w, t), color);
        self.fill_rect(Rect::new(rect.x, rect.bottom() - t, rect.w, t), color);
        self.fill_rect(Rect::new(rect.x, rect.y, t, rect.h), color);
        self.fill_rect(Rect::new(rect.right() - t, rect.y, t, rect.h), color);
    }

    /// Sample with clamping at the edges. Coordinates are in pixels; the centre
    /// of the top-left pixel is `(0.5, 0.5)`.
    pub fn sample_bilinear(&self, x: f32, y: f32) -> Color {
        let fx = x - 0.5;
        let fy = y - 0.5;
        let x0 = fx.floor();
        let y0 = fy.floor();
        let tx = fx - x0;
        let ty = fy - y0;
        let cx = |v: f32| v.clamp(0.0, self.width as f32 - 1.0) as u32;
        let cy = |v: f32| v.clamp(0.0, self.height as f32 - 1.0) as u32;
        let p00 = self.pixel(cx(x0), cy(y0));
        let p10 = self.pixel(cx(x0 + 1.0), cy(y0));
        let p01 = self.pixel(cx(x0), cy(y0 + 1.0));
        let p11 = self.pixel(cx(x0 + 1.0), cy(y0 + 1.0));
        let mix = |a: u8, b: u8, c: u8, d: u8| {
            let top = a as f32 + (b as f32 - a as f32) * tx;
            let bot = c as f32 + (d as f32 - c as f32) * tx;
            (top + (bot - top) * ty).round().clamp(0.0, 255.0) as u8
        };
        Color::rgba(
            mix(p00.r, p10.r, p01.r, p11.r),
            mix(p00.g, p10.g, p01.g, p11.g),
            mix(p00.b, p10.b, p01.b, p11.b),
            mix(p00.a, p10.a, p01.a, p11.a),
        )
    }

    pub fn sample_nearest(&self, x: f32, y: f32) -> Color {
        let px = x.floor().clamp(0.0, self.width as f32 - 1.0) as u32;
        let py = y.floor().clamp(0.0, self.height as f32 - 1.0) as u32;
        self.pixel(px, py)
    }

    pub fn resize(&self, width: u32, height: u32, mode: ScaleMode) -> Frame {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.width && height == self.height {
            return self.clone();
        }
        let mut out = Frame::new(width, height);
        let sx = self.width as f32 / width as f32;
        let sy = self.height as f32 / height as f32;
        for y in 0..height {
            for x in 0..width {
                let src_x = (x as f32 + 0.5) * sx;
                let src_y = (y as f32 + 0.5) * sy;
                let c = match mode {
                    ScaleMode::Nearest => self.sample_nearest(src_x, src_y),
                    ScaleMode::Bilinear => self.sample_bilinear(src_x, src_y),
                };
                out.set_pixel(x, y, c);
            }
        }
        out
    }

    pub fn save_png<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = std::fs::File::create(path)?;
        let w = std::io::BufWriter::new(file);
        let mut encoder = png::Encoder::new(w, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| Error::Png(e.to_string()))?;
        writer
            .write_image_data(&self.data)
            .map_err(|e| Error::Png(e.to_string()))?;
        Ok(())
    }

    pub fn load_png<P: AsRef<Path>>(path: P) -> Result<Frame> {
        let file = std::fs::File::open(path)?;
        let decoder = png::Decoder::new(std::io::BufReader::new(file));
        let mut reader = decoder.read_info().map_err(|e| Error::Png(e.to_string()))?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buf)
            .map_err(|e| Error::Png(e.to_string()))?;
        let (w, h) = (info.width, info.height);
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        match info.color_type {
            png::ColorType::Rgba => data.extend_from_slice(&buf[..info.buffer_size()]),
            png::ColorType::Rgb => {
                for px in buf[..info.buffer_size()].chunks_exact(3) {
                    data.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            png::ColorType::Grayscale => {
                for v in buf[..info.buffer_size()].iter() {
                    data.extend_from_slice(&[*v, *v, *v, 255]);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for px in buf[..info.buffer_size()].chunks_exact(2) {
                    data.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            png::ColorType::Indexed => {
                return Err(Error::Png("indexed PNG is not supported".into()));
            }
        }
        Frame::from_rgba(w, h, data)
    }

    /// BT.601 limited-range planar 4:2:0, the layout MediaCodec expects for
    /// `COLOR_FormatYUV420Planar`.
    pub fn to_i420(&self) -> Vec<u8> {
        let w = self.width as usize;
        let h = self.height as usize;
        let y_size = w * h;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        let mut out = vec![0u8; y_size + cw * ch * 2];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let (r, g, b) = (
                    self.data[i] as f32,
                    self.data[i + 1] as f32,
                    self.data[i + 2] as f32,
                );
                let luma = 0.257 * r + 0.504 * g + 0.098 * b + 16.0;
                out[y * w + x] = luma.clamp(0.0, 255.0) as u8;
            }
        }
        for cy in 0..ch {
            for cx in 0..cw {
                let mut u = 0.0;
                let mut v = 0.0;
                let mut n = 0.0;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let x = cx * 2 + dx;
                        let y = cy * 2 + dy;
                        if x >= w || y >= h {
                            continue;
                        }
                        let i = (y * w + x) * 4;
                        let (r, g, b) = (
                            self.data[i] as f32,
                            self.data[i + 1] as f32,
                            self.data[i + 2] as f32,
                        );
                        u += -0.148 * r - 0.291 * g + 0.439 * b + 128.0;
                        v += 0.439 * r - 0.368 * g - 0.071 * b + 128.0;
                        n += 1.0;
                    }
                }
                out[y_size + cy * cw + cx] = (u / n).clamp(0.0, 255.0) as u8;
                out[y_size + cw * ch + cy * cw + cx] = (v / n).clamp(0.0, 255.0) as u8;
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaleMode {
    Nearest,
    #[default]
    Bilinear,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Add,
    Multiply,
    Screen,
    Lighten,
    Darken,
}

#[inline]
fn blend_channel(mode: BlendMode, dst: f32, src: f32) -> f32 {
    let d = dst / 255.0;
    let s = src / 255.0;
    let v = match mode {
        BlendMode::Normal => s,
        BlendMode::Add => d + s,
        BlendMode::Multiply => d * s,
        BlendMode::Screen => 1.0 - (1.0 - d) * (1.0 - s),
        BlendMode::Lighten => d.max(s),
        BlendMode::Darken => d.min(s),
    };
    (v * 255.0).clamp(0.0, 255.0)
}

/// Composite `src` over the pixel at `dst` (RGBA8 slice) with `opacity`.
#[inline]
pub fn blend_over(dst: &mut [u8], src: Color, mode: BlendMode, opacity: f32) {
    let a = (src.a as f32 / 255.0) * opacity.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    if a >= 1.0 && mode == BlendMode::Normal {
        dst[0] = src.r;
        dst[1] = src.g;
        dst[2] = src.b;
        dst[3] = 255;
        return;
    }
    let src_rgb = src.to_array();
    for (i, channel) in dst.iter_mut().take(3).enumerate() {
        let d = *channel as f32;
        let s = src_rgb[i] as f32;
        let blended = blend_channel(mode, d, s);
        *channel = (d + (blended - d) * a).round().clamp(0.0, 255.0) as u8;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = a + da * (1.0 - a);
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_keeps_colors() {
        let f = Frame::filled(4, 4, Color::rgb(10, 20, 30));
        let big = f.resize(16, 16, ScaleMode::Bilinear);
        assert_eq!(big.pixel(8, 8), Color::rgb(10, 20, 30));
    }

    #[test]
    fn blend_normal_opaque_replaces() {
        let mut dst = [1u8, 2, 3, 255];
        blend_over(&mut dst, Color::rgb(200, 100, 50), BlendMode::Normal, 1.0);
        assert_eq!(dst, [200, 100, 50, 255]);
    }

    #[test]
    fn blend_half_opacity_midpoint() {
        let mut dst = [0u8, 0, 0, 255];
        blend_over(&mut dst, Color::rgb(200, 200, 200), BlendMode::Normal, 0.5);
        assert_eq!(dst[0], 100);
    }

    #[test]
    fn blend_add_clamps() {
        let mut dst = [200u8, 0, 0, 255];
        blend_over(&mut dst, Color::rgb(200, 0, 0), BlendMode::Add, 1.0);
        assert_eq!(dst[0], 255);
    }

    #[test]
    fn png_roundtrip() {
        let dir = std::env::temp_dir().join("rrs-test-png");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("frame.png");
        let f = Frame::filled(7, 5, Color::rgba(1, 2, 3, 4));
        f.save_png(&path).unwrap();
        let back = Frame::load_png(&path).unwrap();
        assert_eq!(back, f);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn i420_planar_sizes() {
        let f = Frame::filled(5, 3, Color::rgb(255, 255, 255));
        let yuv = f.to_i420();
        // 5x3 luma + two 3x2 chroma planes
        assert_eq!(yuv.len(), 15 + 6 * 2);
        assert!(yuv[0] > 200);
    }
}
