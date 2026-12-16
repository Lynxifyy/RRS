//! The compositor: a deterministic software rasteriser.
//!
//! Rendering a scene walks the item list bottom-up, asks each source for a
//! frame, runs the filter chains, then inverse-maps the result through the
//! item transform and blends it onto the canvas. There is no GPU, no window
//! system and no global state, so the same call produces the same bytes on the
//! host, in CI and on an Android emulator.

use crate::config::SceneCollection;
use crate::filters::{apply_chain, delay_of, FilterCache};
use crate::frame::{blend_over, BlendMode, Frame, ScaleMode};
use crate::math::{Color, Mat2x3, Rect, Vec2};
use crate::scene::{Scene, SceneItem};
use crate::source::{clip_frame, FrameProvider, Source, SourceKind};
use crate::text::{self, TextStyle};
use crate::{Error, Result};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct RenderStats {
    pub frames: u64,
    pub last_items: usize,
    pub last_micros: u128,
    pub last_bytes: usize,
}

#[derive(Default)]
struct SourceRuntime {
    cache_key: String,
    cached: Option<Arc<Frame>>,
    delay: VecDeque<Frame>,
}

pub struct Compositor {
    pub width: u32,
    pub height: u32,
    /// Uniform output scale, used by previews: 0.5 renders a 1920x1080 scene
    /// into a 960x540 frame with every transform scaled to match.
    pub scale: f32,
    pub stats: RenderStats,
    max_depth: u32,
    providers: HashMap<String, Box<dyn FrameProvider>>,
    runtimes: HashMap<String, SourceRuntime>,
    filter_cache: FilterCache,
}

impl Compositor {
    pub fn new(width: u32, height: u32) -> Self {
        Compositor {
            width: width.max(16),
            height: height.max(16),
            scale: 1.0,
            stats: RenderStats::default(),
            max_depth: 8,
            providers: HashMap::new(),
            runtimes: HashMap::new(),
            filter_cache: FilterCache::default(),
        }
    }

    pub fn out_width(&self) -> u32 {
        ((self.width as f32 * self.scale).round() as u32).max(16)
    }

    pub fn out_height(&self) -> u32 {
        ((self.height as f32 * self.scale).round() as u32).max(9)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width.max(16);
        self.height = height.max(16);
    }

    pub fn register_provider(
        &mut self,
        device: impl Into<String>,
        provider: Box<dyn FrameProvider>,
    ) {
        self.providers.insert(device.into(), provider);
    }

    pub fn has_provider(&self, device: &str) -> bool {
        self.providers.contains_key(device)
    }

    pub fn provider_labels(&self) -> Vec<(String, String, (u32, u32))> {
        self.providers
            .iter()
            .map(|(k, v)| (k.clone(), v.label(), v.size()))
            .collect()
    }

    /// Drop every cached frame; call after editing a source.
    pub fn invalidate(&mut self) {
        self.runtimes.clear();
        self.filter_cache.clear();
    }

    /// Render a scene by name onto a fresh canvas.
    pub fn render(&mut self, coll: &SceneCollection, scene: &str, t: f64) -> Result<Frame> {
        // The target size follows `scale`, so previews and full renders share
        // one code path.
        let started = std::time::Instant::now();
        let sc = coll
            .scene(scene)
            .ok_or_else(|| Error::Missing(format!("scene {scene:?} does not exist")))?;
        let mut target = Frame::new(self.out_width(), self.out_height());
        match sc.background {
            Some(bg) => target.clear(bg),
            None => target.clear(Color::TRANSPARENT),
        }
        let mut items = 0;
        self.render_scene_into(coll, sc, t, 0.0, &mut target, 0, &mut items)?;
        self.stats.frames += 1;
        self.stats.last_items = items;
        self.stats.last_micros = started.elapsed().as_micros();
        self.stats.last_bytes = target.bytes();
        Ok(target)
    }

    /// The rendered size of a source at time `t`.
    ///
    /// The preview needs it to hit-test and drag items on the canvas, which is
    /// the only place the source's intrinsic size matters to the UI.
    pub fn source_size(
        &mut self,
        coll: &SceneCollection,
        source_id: &str,
        t: f64,
    ) -> Option<(u32, u32)> {
        let source = coll.source(source_id)?;
        let frame = self.source_frame(coll, source, t, 0.0, 0).ok()??;
        Some((frame.width, frame.height))
    }

    /// Render at a reduced size for previews; the aspect ratio is preserved.
    pub fn render_preview(
        &mut self,
        coll: &SceneCollection,
        scene: &str,
        t: f64,
        max_width: u32,
    ) -> Result<Frame> {
        let previous = self.scale;
        self.scale = (max_width as f32 / self.width as f32).clamp(0.05, 1.0);
        let frame = self.render(coll, scene, t);
        self.scale = previous;
        frame
    }

    #[allow(clippy::too_many_arguments)]
    fn render_scene_into(
        &mut self,
        coll: &SceneCollection,
        scene: &Scene,
        t: f64,
        elapsed: f64,
        target: &mut Frame,
        depth: u32,
        items_drawn: &mut usize,
    ) -> Result<()> {
        if depth > self.max_depth {
            return Err(Error::Config("scene nesting is too deep".into()));
        }
        for item in &scene.items {
            if !item.visible || item.opacity <= 0.0 {
                continue;
            }
            let Some(source) = coll.source(&item.source) else {
                continue;
            };
            if source.is_audio() {
                continue;
            }
            let Some(mut frame) = self.source_frame(coll, source, t, elapsed, depth)? else {
                continue;
            };

            let mut chain: Vec<crate::filters::Filter> = Vec::new();
            chain.extend(source.filters.iter().cloned());
            chain.extend(item.filters.iter().cloned());

            if let Some(delay) = delay_of(&chain) {
                // Render Delay holds the newest frames and serves the oldest one
                // still inside the window, exactly like OBS' filter.
                let runtime = self.runtimes.entry(source.id.clone()).or_default();
                runtime.delay.push_back((*frame).clone());
                while runtime.delay.len() > delay as usize + 1 {
                    runtime.delay.pop_front();
                }
                if let Some(f) = runtime.delay.front() {
                    frame = Arc::new(f.clone());
                }
            }

            if !chain.is_empty() {
                let mut owned = (*frame).clone();
                apply_chain(&chain, &mut owned, t, &mut self.filter_cache)?;
                frame = Arc::new(owned);
            }

            let source_size = (frame.width, frame.height);
            let src_rect = item.transform.source_rect(source_size);
            let mut matrix = item
                .transform
                .matrix(source_size, (self.width, self.height));
            if self.scale != 1.0 {
                matrix = Mat2x3::scale(self.scale, self.scale).mul(&matrix);
            }
            draw_transformed(
                target,
                &frame,
                &matrix,
                src_rect,
                item.blend,
                item.opacity,
                ScaleMode::Bilinear,
            );
            *items_drawn += 1;
        }
        Ok(())
    }

    fn source_frame(
        &mut self,
        coll: &SceneCollection,
        source: &Source,
        t: f64,
        elapsed: f64,
        depth: u32,
    ) -> Result<Option<Arc<Frame>>> {
        match &source.kind {
            SourceKind::Color { color } => {
                let (w, h) = (self.width, self.height);
                Ok(Some(self.cached(source, "color", || {
                    Ok(Frame::filled(w, h, *color))
                })?))
            }
            SourceKind::Gradient {
                from,
                to,
                angle,
                width,
                height,
            } => {
                let (from, to, angle, width, height) = (*from, *to, *angle, *width, *height);
                Ok(Some(self.cached(source, "gradient", || {
                    Ok(render_gradient(width, height, from, to, angle))
                })?))
            }
            SourceKind::Image {
                path,
                width,
                height,
                mode,
            } => {
                let key = format!("image:{}", path.display());
                let (path, width, height, mode) = (path.clone(), *width, *height, *mode);
                let frame = self.cached(source, &key, || {
                    let mut f = Frame::load_png(&path)?;
                    if let (Some(w), Some(h)) = (width, height) {
                        f = f.resize(w, h, mode);
                    }
                    Ok(f)
                })?;
                Ok(Some(frame))
            }
            SourceKind::Text {
                style,
                width,
                height,
                ..
            } => {
                let Some(content) = source.expanded_text(t, elapsed) else {
                    return Ok(None);
                };
                let key = format!("text:{content}:{}", style.size);
                let (style, width, height) = (style.clone(), *width, *height);
                let frame = self.cached(source, &key, || {
                    Ok(rasterise_text(&content, &style, width, height))
                })?;
                Ok(Some(frame))
            }
            SourceKind::Scene { scene } => {
                let nested = coll
                    .scene(scene)
                    .ok_or_else(|| Error::Missing(format!("nested scene {scene:?} missing")))?;
                let mut target = Frame::new(self.out_width(), self.out_height());
                match nested.background {
                    Some(bg) => target.clear(bg),
                    None => target.clear(Color::TRANSPARENT),
                }
                let mut items = 0;
                self.render_scene_into(
                    coll,
                    nested,
                    t,
                    elapsed,
                    &mut target,
                    depth + 1,
                    &mut items,
                )?;
                Ok(Some(Arc::new(target)))
            }
            SourceKind::Clip { path, fps } => {
                let idx = (t.max(0.0) * *fps as f64) as usize;
                let frame = clip_frame(path, idx)?;
                Ok(Some(Arc::new(frame)))
            }
            SourceKind::Capture { device, .. } => {
                if let Some(provider) = self.providers.get_mut(device) {
                    Ok(provider.latest(t).map(Arc::new))
                } else {
                    Ok(None)
                }
            }
            SourceKind::Audio { .. } => Ok(None),
        }
    }

    fn cached<F>(&mut self, source: &Source, key: &str, build: F) -> Result<Arc<Frame>>
    where
        F: FnOnce() -> Result<Frame>,
    {
        if let Some(rt) = self.runtimes.get(&source.id) {
            if rt.cache_key == key {
                if let Some(f) = &rt.cached {
                    return Ok(f.clone());
                }
            }
        }
        let frame = Arc::new(build()?);
        let rt = self.runtimes.entry(source.id.clone()).or_default();
        rt.cache_key = key.to_string();
        rt.cached = Some(frame.clone());
        Ok(frame)
    }
}

/// Frames per second assumed for RRS raw clips.
pub const CLIP_FPS: u32 = 30;

fn rasterise_text(
    content: &str,
    style: &TextStyle,
    width: Option<u32>,
    height: Option<u32>,
) -> Frame {
    let measured = text::measure_block(content, style);
    let pad = style
        .background
        .as_ref()
        .map(|b| b.padding + 2.0)
        .unwrap_or(2.0);
    let outline = style.outline.as_ref().map(|o| o.width + 1.0).unwrap_or(0.0);
    let w = width
        .unwrap_or((measured.x + pad * 2.0 + outline * 2.0).ceil() as u32)
        .max(1);
    let h = height
        .unwrap_or((measured.y + pad * 2.0 + outline * 2.0).ceil() as u32)
        .max(1);
    let mut f = Frame::new(w, h);
    text::draw(
        &mut f,
        content,
        Vec2::new(pad + outline, pad + outline),
        style,
    );
    f
}

/// Linear gradient with an arbitrary angle, rasterised per pixel.
pub fn render_gradient(width: u32, height: u32, from: Color, to: Color, angle_deg: f32) -> Frame {
    let mut f = Frame::new(width.max(1), height.max(1));
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let w = f.width as f32;
    let h = f.height as f32;
    // Projection range of the rotated unit square so the gradient fills it.
    let extent = (w * cos.abs() + h * sin.abs()).max(1.0);
    for y in 0..f.height {
        for x in 0..f.width {
            let px = x as f32 + 0.5 - w * 0.5;
            let py = y as f32 + 0.5 - h * 0.5;
            let proj = px * cos + py * sin;
            let t = ((proj + extent * 0.5) / extent).clamp(0.0, 1.0);
            f.set_pixel(x, y, from.lerp(to, t));
        }
    }
    f
}

/// Composite a transformed source onto the canvas.
pub fn draw_transformed(
    dst: &mut Frame,
    src: &Frame,
    matrix: &Mat2x3,
    src_rect: Rect,
    blend: BlendMode,
    opacity: f32,
    mode: ScaleMode,
) {
    if src_rect.is_empty() {
        return;
    }
    let Some(inv) = matrix.inverse() else {
        return;
    };
    let corners = [
        Vec2::new(0.0, 0.0),
        Vec2::new(src_rect.w, 0.0),
        Vec2::new(0.0, src_rect.h),
        Vec2::new(src_rect.w, src_rect.h),
    ];
    let mut min = Vec2::new(f32::MAX, f32::MAX);
    let mut max = Vec2::new(f32::MIN, f32::MIN);
    for c in corners {
        let p = matrix.transform_point(c);
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    let bbox = Rect::new(min.x, min.y, max.x - min.x, max.y - min.y);
    let Some((x0, y0, x1, y1)) = bbox.pixel_bounds(dst.width, dst.height) else {
        return;
    };

    for y in y0..y1 {
        for x in x0..x1 {
            let p = inv.transform_point(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            if p.x < 0.0 || p.y < 0.0 || p.x >= src_rect.w || p.y >= src_rect.h {
                continue;
            }
            let sx = p.x + src_rect.x;
            let sy = p.y + src_rect.y;
            let c = match mode {
                ScaleMode::Nearest => src.sample_nearest(sx, sy),
                ScaleMode::Bilinear => src.sample_bilinear(sx, sy),
            };
            if c.a == 0 {
                continue;
            }
            let i = dst.index(x as u32, y as u32);
            blend_over(&mut dst.data[i..i + 4], c, blend, opacity);
        }
    }
}

/// Convenience: draw one source item into a frame (used by tests and the
/// Android overlay path, which composites overlays over a captured frame).
pub fn draw_item(
    dst: &mut Frame,
    coll: &SceneCollection,
    item: &SceneItem,
    t: f64,
    compositor: &mut Compositor,
) -> Result<()> {
    let Some(source) = coll.source(&item.source) else {
        return Ok(());
    };
    let Some(frame) = compositor.source_frame(coll, source, t, 0.0, 0)? else {
        return Ok(());
    };
    let src_rect = item.transform.source_rect((frame.width, frame.height));
    let matrix = item
        .transform
        .matrix((frame.width, frame.height), (dst.width, dst.height));
    draw_transformed(
        dst,
        &frame,
        &matrix,
        src_rect,
        item.blend,
        item.opacity,
        ScaleMode::Bilinear,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Align, Transform};
    use crate::source::SourceKind;

    fn collection() -> SceneCollection {
        let mut coll = SceneCollection::new("test");
        coll.sources.push(Source::new(
            "bg",
            "Background",
            SourceKind::Color {
                color: Color::rgb(10, 20, 30),
            },
        ));
        coll.sources.push(Source::new(
            "box",
            "Box",
            SourceKind::Color {
                color: Color::rgb(200, 0, 0),
            },
        ));
        let mut scene = Scene::new("Main");
        scene.add(SceneItem::new("i1", "bg", Transform::default()));
        let mut t = Transform::at(0.0, 0.0);
        t.scale = Vec2::new(0.5, 0.5);
        scene.add(SceneItem::new("i2", "box", t).with_opacity(1.0));
        coll.scenes.push(scene);
        coll
    }

    #[test]
    fn renders_layers_in_order() {
        let coll = collection();
        let mut c = Compositor::new(100, 100);
        let frame = c.render(&coll, "Main", 0.0).unwrap();
        assert_eq!(frame.pixel(5, 5), Color::rgb(200, 0, 0));
        assert_eq!(frame.pixel(90, 90), Color::rgb(10, 20, 30));
    }

    #[test]
    fn hidden_items_are_skipped() {
        let mut coll = collection();
        coll.scenes[0].items[1].visible = false;
        let mut c = Compositor::new(100, 100);
        let frame = c.render(&coll, "Main", 0.0).unwrap();
        assert_eq!(frame.pixel(5, 5), Color::rgb(10, 20, 30));
    }

    #[test]
    fn opacity_mixes_with_background() {
        let mut coll = collection();
        coll.scenes[0].items[1].opacity = 0.5;
        let mut c = Compositor::new(100, 100);
        let frame = c.render(&coll, "Main", 0.0).unwrap();
        let px = frame.pixel(5, 5);
        assert!(px.r > 100 && px.r < 200, "{px:?}");
    }

    #[test]
    fn rotation_moves_corners() {
        let mut coll = SceneCollection::new("rot");
        coll.sources.push(Source::new(
            "box",
            "Box",
            SourceKind::Color {
                color: Color::WHITE,
            },
        ));
        let mut scene = Scene::new("Main");
        scene.background = Some(Color::BLACK);
        let mut t = Transform::at(50.0, 50.0);
        t.align = Align::Center;
        t.rotation = 45.0;
        t.scale = Vec2::new(0.2, 0.2);
        scene.add(SceneItem::new("i", "box", t));
        coll.scenes.push(scene);
        let mut c = Compositor::new(100, 100);
        let frame = c.render(&coll, "Main", 0.0).unwrap();
        // Centre of the rotated square is still the centre.
        assert_eq!(frame.pixel(50, 50), Color::WHITE);
    }

    #[test]
    fn nested_scene_renders() {
        let mut coll = SceneCollection::new("nest");
        coll.sources.push(Source::new(
            "inner",
            "Inner",
            SourceKind::Scene {
                scene: "Inner".into(),
            },
        ));
        let mut inner = Scene::new("Inner");
        inner.background = Some(Color::rgb(0, 200, 0));
        coll.scenes.push(inner);
        let mut outer = Scene::new("Outer");
        outer.background = Some(Color::BLACK);
        outer.add(SceneItem::new("i", "inner", {
            let mut t = Transform::at(0.0, 0.0);
            t.scale = Vec2::new(0.5, 0.5);
            t
        }));
        coll.scenes.push(outer);
        let mut c = Compositor::new(80, 80);
        let frame = c.render(&coll, "Outer", 0.0).unwrap();
        assert_eq!(frame.pixel(5, 5), Color::rgb(0, 200, 0));
        assert_eq!(frame.pixel(70, 70), Color::BLACK);
    }

    #[test]
    fn gradient_is_smooth() {
        let f = render_gradient(64, 8, Color::rgb(0, 0, 0), Color::rgb(255, 255, 255), 0.0);
        let left = f.pixel(0, 4).r;
        let right = f.pixel(63, 4).r;
        assert!(left < 30, "{left}");
        assert!(right > 220, "{right}");
    }

    #[test]
    fn provider_frames_are_used() {
        let mut coll = SceneCollection::new("cap");
        coll.sources.push(Source::new(
            "screen",
            "Screen",
            SourceKind::Capture {
                device: "test".into(),
                label: "Test".into(),
            },
        ));
        let mut scene = Scene::new("Main");
        let mut t = Transform::at(0.0, 0.0);
        t.scale = Vec2::new(0.5, 0.5);
        scene.add(SceneItem::new("i", "screen", t));
        coll.scenes.push(scene);
        let mut c = Compositor::new(100, 100);
        c.register_provider(
            "test",
            Box::new(crate::source::StaticProvider::new(
                "Test",
                Frame::filled(100, 100, Color::rgb(1, 2, 3)),
            )),
        );
        let frame = c.render(&coll, "Main", 0.0).unwrap();
        assert_eq!(frame.pixel(10, 10), Color::rgb(1, 2, 3));
    }

    #[test]
    fn missing_scene_is_an_error() {
        let coll = SceneCollection::new("x");
        let mut c = Compositor::new(10, 10);
        assert!(c.render(&coll, "nope", 0.0).is_err());
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    use crate::demo;
    use crate::frame::ScaleMode;
    use crate::math::Color;

    #[test]
    fn report_scaled_render_timing() {
        let coll = demo::demo_collection();
        let mut c = Compositor::new(coll.canvas.width, coll.canvas.height);
        c.scale = 640.0 / coll.canvas.width as f32;
        demo::register_fallback_providers(&mut c, &coll);
        let t0 = std::time::Instant::now();
        for i in 0..20 {
            c.render(&coll, "Main", i as f64 * 0.033).unwrap();
        }
        let per = t0.elapsed().as_secs_f64() * 1000.0 / 20.0;
        println!("scaled 640x360 render: {per:.2} ms/frame");
        // Debug builds run the filters with no optimisation; release is ~40x
        // faster, so the budget depends on the profile.
        let budget = if cfg!(debug_assertions) { 2000.0 } else { 200.0 };
        assert!(per < budget, "{per:.1} ms/frame");
    }

    #[test]
    fn preview_scale_matches_downscaled_full_render() {
        let coll = demo::demo_collection();
        let mut full = Compositor::new(coll.canvas.width, coll.canvas.height);
        demo::register_fallback_providers(&mut full, &coll);
        let a = full.render(&coll, "Main", 2.0).unwrap();
        let reference = a.resize(640, 360, ScaleMode::Bilinear);
        let mut small = Compositor::new(coll.canvas.width, coll.canvas.height);
        demo::register_fallback_providers(&mut small, &coll);
        let b = small.render_preview(&coll, "Main", 2.0, 640).unwrap();
        assert_eq!((b.width, b.height), (640, 360));
        // The footer bar occupies the bottom 84 px of the 1080 px canvas.
        let footer_a = reference.pixel(320, 350);
        let footer_b = b.pixel(320, 350);
        let delta = (footer_a.r as i32 - footer_b.r as i32).abs()
            + (footer_a.g as i32 - footer_b.g as i32).abs()
            + (footer_a.b as i32 - footer_b.b as i32).abs();
        assert!(delta < 90, "footer {footer_a:?} vs {footer_b:?}");
        // And the very bottom row must not be the wallpaper gradient.
        let bottom = b.pixel(320, 359);
        assert!(bottom.r < 40, "bottom row {bottom:?}");
        let _ = Color::BLACK;
    }
}
