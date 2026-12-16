//! Scenes, scene items, transforms and alignment.

use crate::filters::Filter;
use crate::frame::BlendMode;
use crate::math::{Color, Mat2x3, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// OBS-style 3x3 alignment grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Align {
    pub fn factors(self) -> (f32, f32) {
        let fx = match self {
            Align::TopLeft | Align::CenterLeft | Align::BottomLeft => 0.0,
            Align::TopCenter | Align::Center | Align::BottomCenter => 0.5,
            Align::TopRight | Align::CenterRight | Align::BottomRight => 1.0,
        };
        let fy = match self {
            Align::TopLeft | Align::TopCenter | Align::TopRight => 0.0,
            Align::CenterLeft | Align::Center | Align::CenterRight => 0.5,
            Align::BottomLeft | Align::BottomCenter | Align::BottomRight => 1.0,
        };
        (fx, fy)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    #[serde(default)]
    pub left: f32,
    #[serde(default)]
    pub top: f32,
    #[serde(default)]
    pub right: f32,
    #[serde(default)]
    pub bottom: f32,
}

impl Crop {
    pub fn is_zero(&self) -> bool {
        self.left == 0.0 && self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0
    }
}

/// How a source is fitted when it does not match the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bounds {
    /// Use the transform exactly as authored.
    #[default]
    None,
    /// Scale to fit inside the canvas, preserving aspect.
    Fit,
    /// Scale to fill the canvas, preserving aspect (crops the overflow).
    Fill,
    /// Stretch to the canvas, ignoring aspect.
    Stretch,
    /// Scale to the canvas' largest dimension but keep the original size when
    /// the source already fits.
    Center,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default)]
    pub pos: Vec2,
    #[serde(default = "one")]
    pub scale: Vec2,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub crop: Crop,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub bounds: Bounds,
}

fn one() -> Vec2 {
    Vec2::new(1.0, 1.0)
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            pos: Vec2::ZERO,
            scale: one(),
            rotation: 0.0,
            crop: Crop::default(),
            align: Align::default(),
            bounds: Bounds::default(),
        }
    }
}

impl Transform {
    /// Build a transform that places a `w x h` source at `(x, y)` with an exact
    /// pixel size, using top-left alignment.
    pub fn at(x: f32, y: f32) -> Self {
        Transform {
            pos: Vec2::new(x, y),
            align: Align::TopLeft,
            ..Default::default()
        }
    }

    /// Source rectangle after cropping, in source pixels.
    pub fn source_rect(&self, source: (u32, u32)) -> Rect {
        let w = (source.0 as f32 - self.crop.left - self.crop.right).max(1.0);
        let h = (source.1 as f32 - self.crop.top - self.crop.bottom).max(1.0);
        Rect::new(self.crop.left, self.crop.top, w, h)
    }

    /// Map source pixels to canvas pixels for a `source`-sized frame on a
    /// `canvas`-sized target.
    pub fn matrix(&self, source: (u32, u32), canvas: (u32, u32)) -> Mat2x3 {
        let src = self.source_rect(source);
        let (mut sx, mut sy) = (self.scale.x, self.scale.y);

        match self.bounds {
            Bounds::None => {}
            Bounds::Fit | Bounds::Fill | Bounds::Center => {
                let cw = canvas.0 as f32;
                let ch = canvas.1 as f32;
                let fit = (cw / src.w).min(ch / src.h);
                let fill = (cw / src.w).max(ch / src.h);
                let factor = match self.bounds {
                    Bounds::Fit => fit,
                    Bounds::Fill => fill,
                    Bounds::Center => 1.0,
                    _ => 1.0,
                };
                sx *= factor;
                sy *= factor;
            }
            Bounds::Stretch => {
                sx = canvas.0 as f32 / src.w;
                sy = canvas.1 as f32 / src.h;
            }
        }

        let (ax, ay) = self.align.factors();
        let anchor = Vec2::new(src.w * ax, src.h * ay);

        let mut m = Mat2x3::translation(self.pos.x, self.pos.y);
        if self.rotation != 0.0 {
            m = m.mul(&Mat2x3::rotation(self.rotation.to_radians()));
        }
        m = m.mul(&Mat2x3::scale(sx, sy));
        m.mul(&Mat2x3::translation(-anchor.x, -anchor.y))
    }

    /// Axis-aligned bounds of the transformed source on the canvas.
    pub fn dest_rect(&self, source: (u32, u32), canvas: (u32, u32)) -> Rect {
        let src = self.source_rect(source);
        let m = self.matrix(source, canvas);
        let corners = [
            Vec2::new(0.0, 0.0),
            Vec2::new(src.w, 0.0),
            Vec2::new(0.0, src.h),
            Vec2::new(src.w, src.h),
        ];
        let mut min = Vec2::new(f32::MAX, f32::MAX);
        let mut max = Vec2::new(f32::MIN, f32::MIN);
        for c in corners {
            let p = m.transform_point(c);
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        Rect::new(min.x, min.y, max.x - min.x, max.y - min.y)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SceneItem {
    pub id: String,
    /// Id of the source in [`crate::config::SceneCollection::sources`].
    pub source: String,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "one_f32")]
    pub opacity: f32,
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default)]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub name: String,
}

fn yes() -> bool {
    true
}

fn one_f32() -> f32 {
    1.0
}

impl SceneItem {
    pub fn new(id: impl Into<String>, source: impl Into<String>, transform: Transform) -> Self {
        SceneItem {
            id: id.into(),
            source: source.into(),
            transform,
            visible: true,
            locked: false,
            opacity: 1.0,
            blend: BlendMode::Normal,
            filters: Vec::new(),
            name: String::new(),
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn with_blend(mut self, blend: BlendMode) -> Self {
        self.blend = blend;
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    /// Bottom-most item first; the last item is drawn on top (the UI shows this
    /// list reversed, exactly like OBS' sources dock).
    #[serde(default)]
    pub items: Vec<SceneItem>,
    #[serde(default)]
    pub transition: Option<String>,
    #[serde(default = "default_transition_ms")]
    pub transition_ms: u32,
    #[serde(default)]
    pub background: Option<Color>,
}

fn default_transition_ms() -> u32 {
    300
}

impl Scene {
    pub fn new(name: impl Into<String>) -> Self {
        Scene {
            name: name.into(),
            items: Vec::new(),
            transition: None,
            transition_ms: default_transition_ms(),
            background: None,
        }
    }

    pub fn with_background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    pub fn add(&mut self, item: SceneItem) -> &mut Self {
        self.items.push(item);
        self
    }

    pub fn item(&self, id: &str) -> Option<&SceneItem> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_mut(&mut self, id: &str) -> Option<&mut SceneItem> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != before
    }

    /// Move an item up (`delta > 0`) or down (`delta < 0`) in z-order.
    pub fn reorder(&mut self, id: &str, delta: i32) -> bool {
        let Some(idx) = self.items.iter().position(|i| i.id == id) else {
            return false;
        };
        let target = (idx as i32 + delta).clamp(0, self.items.len() as i32 - 1) as usize;
        if target == idx {
            return false;
        }
        let item = self.items.remove(idx);
        self.items.insert(target, item);
        true
    }

    /// Top-most first, the order the sources dock displays.
    pub fn items_top_down(&self) -> impl Iterator<Item = &SceneItem> {
        self.items.iter().rev()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_transform_places_source_at_origin() {
        let t = Transform::default();
        let r = t.dest_rect((100, 50), (1920, 1080));
        assert_eq!((r.x, r.y), (0.0, 0.0));
        assert_eq!((r.w, r.h), (100.0, 50.0));
    }

    #[test]
    fn scale_and_position_apply() {
        let mut t = Transform::at(100.0, 50.0);
        t.scale = Vec2::new(2.0, 2.0);
        let r = t.dest_rect((100, 50), (1920, 1080));
        assert_eq!((r.x, r.y), (100.0, 50.0));
        assert_eq!((r.w, r.h), (200.0, 100.0));
    }

    #[test]
    fn fit_bounds_preserves_aspect() {
        let mut t = Transform::default();
        t.bounds = Bounds::Fit;
        let r = t.dest_rect((1920, 1080), (1000, 1000));
        assert!((r.w - 1000.0).abs() < 1.0);
        assert!((r.h - 562.5).abs() < 1.0);
    }

    #[test]
    fn crop_reduces_source_rect() {
        let mut t = Transform::default();
        t.crop = Crop {
            left: 10.0,
            top: 20.0,
            right: 30.0,
            bottom: 40.0,
        };
        let r = t.source_rect((200, 100));
        assert_eq!((r.x, r.y), (10.0, 20.0));
        assert_eq!((r.w, r.h), (160.0, 40.0));
    }

    #[test]
    fn reorder_moves_items() {
        let mut s = Scene::new("S");
        s.add(SceneItem::new("a", "src", Transform::default()));
        s.add(SceneItem::new("b", "src", Transform::default()));
        s.add(SceneItem::new("c", "src", Transform::default()));
        assert!(s.reorder("a", 2));
        assert_eq!(s.items[2].id, "a");
        assert!(!s.reorder("a", 5));
        assert_eq!(s.items_top_down().next().unwrap().id, "a");
    }
}
