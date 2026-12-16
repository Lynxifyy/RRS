//! Scene transitions: cut, fade, slide, wipe and stinger.

use crate::frame::Frame;
use crate::math::{Color, Easing};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TransitionKind {
    Cut,
    Fade,
    Slide {
        #[serde(default)]
        direction: Direction,
    },
    Wipe {
        #[serde(default)]
        direction: Direction,
        #[serde(default = "default_softness")]
        softness: f32,
    },
    Stinger {
        #[serde(default = "default_zoom")]
        zoom: f32,
        #[serde(default)]
        flash: Option<Color>,
    },
}

fn default_softness() -> f32 {
    0.04
}

fn default_zoom() -> f32 {
    0.75
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transition {
    pub name: String,
    pub kind: TransitionKind,
    #[serde(default = "default_duration")]
    pub duration_ms: u32,
    #[serde(default)]
    pub easing: Easing,
}

fn default_duration() -> u32 {
    300
}

impl Transition {
    pub fn new(name: impl Into<String>, kind: TransitionKind, duration_ms: u32) -> Self {
        Transition {
            name: name.into(),
            kind,
            duration_ms,
            easing: Easing::EaseInOut,
        }
    }

    pub fn cut() -> Self {
        Transition::new("Cut", TransitionKind::Cut, 0)
    }

    pub fn fade(ms: u32) -> Self {
        Transition::new("Fade", TransitionKind::Fade, ms)
    }
}

/// Blend two rendered scenes. `progress` is 0 (all `from`) to 1 (all `to`).
pub fn blend(from: &Frame, to: &Frame, transition: &Transition, progress: f32) -> Frame {
    let p = transition.easing.apply(progress.clamp(0.0, 1.0));
    let (w, h) = (from.width.max(to.width), from.height.max(to.height));
    match &transition.kind {
        TransitionKind::Cut => to.clone(),
        TransitionKind::Fade => {
            let mut out = Frame::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    let a = from.sample_bilinear(x as f32 + 0.5, y as f32 + 0.5);
                    let b = to.sample_bilinear(x as f32 + 0.5, y as f32 + 0.5);
                    out.set_pixel(x, y, a.lerp(b, p));
                }
            }
            out
        }
        TransitionKind::Slide { direction } => {
            // The outgoing frame slides away and the incoming one follows it.
            let (fx, fy, tx, ty) = match direction {
                Direction::Left => (-(w as f32) * p, 0.0, (1.0 - p) * w as f32, 0.0),
                Direction::Right => (w as f32 * p, 0.0, -(1.0 - p) * w as f32, 0.0),
                Direction::Up => (0.0, -(h as f32) * p, 0.0, (1.0 - p) * h as f32),
                Direction::Down => (0.0, h as f32 * p, 0.0, -(1.0 - p) * h as f32),
            };
            let mut out = Frame::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    let ax = x as f32 - fx;
                    let ay = y as f32 - fy;
                    let a = if ax >= 0.0
                        && ax < from.width as f32
                        && ay >= 0.0
                        && ay < from.height as f32
                    {
                        from.sample_bilinear(ax + 0.5, ay + 0.5)
                    } else {
                        Color::TRANSPARENT
                    };
                    let bx = x as f32 - tx;
                    let by = y as f32 - ty;
                    let b = if bx >= 0.0
                        && bx < to.width as f32
                        && by >= 0.0
                        && by < to.height as f32
                    {
                        to.sample_bilinear(bx + 0.5, by + 0.5)
                    } else {
                        Color::TRANSPARENT
                    };
                    // Incoming frame wins wherever it covers the canvas.
                    let px = if b.a > 0 { b } else { a };
                    out.set_pixel(x, y, px);
                }
            }
            out
        }
        TransitionKind::Wipe {
            direction,
            softness,
        } => {
            let mut out = Frame::new(w, h);
            let soft = softness.clamp(0.001, 0.5);
            for y in 0..h {
                for x in 0..w {
                    let pos = match direction {
                        Direction::Left => 1.0 - x as f32 / w as f32,
                        Direction::Right => x as f32 / w as f32,
                        Direction::Up => 1.0 - y as f32 / h as f32,
                        Direction::Down => y as f32 / h as f32,
                    };
                    let edge = p * (1.0 + soft);
                    let t = ((edge - pos) / soft).clamp(0.0, 1.0);
                    let a = from.sample_bilinear(x as f32 + 0.5, y as f32 + 0.5);
                    let b = to.sample_bilinear(x as f32 + 0.5, y as f32 + 0.5);
                    out.set_pixel(x, y, a.lerp(b, t));
                }
            }
            out
        }
        TransitionKind::Stinger { zoom, flash } => {
            let mut out = Frame::new(w, h);
            let scale = 1.0 + (zoom - 1.0) * (1.0 - p);
            let alpha = p.min(1.0);
            for y in 0..h {
                for x in 0..w {
                    let cx = (x as f32 - w as f32 * 0.5) / scale + w as f32 * 0.5;
                    let cy = (y as f32 - h as f32 * 0.5) / scale + h as f32 * 0.5;
                    let a = from.sample_bilinear(cx + 0.5, cy + 0.5);
                    let b = to.sample_bilinear(x as f32 + 0.5, y as f32 + 0.5);
                    let mut c = a.lerp(b, alpha);
                    if let Some(flash) = flash {
                        let peak = 1.0 - (2.0 * p - 1.0).abs();
                        c = c.lerp(*flash, peak * 0.85);
                    }
                    out.set_pixel(x, y, c);
                }
            }
            out
        }
    }
}

/// Progress in `0..=1` for a transition that started `elapsed_ms` ago.
pub fn progress(elapsed_ms: u32, duration_ms: u32) -> f32 {
    if duration_ms == 0 {
        return 1.0;
    }
    (elapsed_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red() -> Frame {
        Frame::filled(16, 16, Color::rgb(255, 0, 0))
    }
    fn blue() -> Frame {
        Frame::filled(16, 16, Color::rgb(0, 0, 255))
    }

    #[test]
    fn cut_returns_destination() {
        let t = Transition::cut();
        let out = blend(&red(), &blue(), &t, 0.0);
        assert_eq!(out.pixel(8, 8), Color::rgb(0, 0, 255));
    }

    #[test]
    fn fade_midpoint_is_mixed() {
        let mut t = Transition::fade(200);
        t.easing = Easing::Linear;
        let out = blend(&red(), &blue(), &t, 0.5);
        let px = out.pixel(8, 8);
        assert!((px.r as i32 - 128).abs() <= 2, "{px:?}");
        assert!((px.b as i32 - 128).abs() <= 2, "{px:?}");
    }

    #[test]
    fn fade_ends_are_pure() {
        let mut t = Transition::fade(200);
        t.easing = Easing::Linear;
        assert_eq!(
            blend(&red(), &blue(), &t, 0.0).pixel(8, 8),
            Color::rgb(255, 0, 0)
        );
        assert_eq!(
            blend(&red(), &blue(), &t, 1.0).pixel(8, 8),
            Color::rgb(0, 0, 255)
        );
    }

    #[test]
    fn wipe_reveals_from_one_edge() {
        let mut t = Transition::new(
            "W",
            TransitionKind::Wipe {
                direction: Direction::Right,
                softness: 0.01,
            },
            100,
        );
        t.easing = Easing::Linear;
        let out = blend(&red(), &blue(), &t, 0.5);
        assert_eq!(out.pixel(1, 8), Color::rgb(0, 0, 255));
        assert_eq!(out.pixel(14, 8), Color::rgb(255, 0, 0));
    }

    #[test]
    fn slide_moves_frames() {
        let mut t = Transition::new(
            "S",
            TransitionKind::Slide {
                direction: Direction::Left,
            },
            100,
        );
        t.easing = Easing::Linear;
        let out = blend(&red(), &blue(), &t, 0.5);
        // The incoming frame enters from the right, the old one leaves to the left.
        assert_eq!(out.pixel(2, 8), Color::rgb(255, 0, 0));
        assert_eq!(out.pixel(14, 8), Color::rgb(0, 0, 255));
    }

    #[test]
    fn progress_clamps() {
        assert_eq!(progress(0, 0), 1.0);
        assert_eq!(progress(500, 100), 1.0);
        assert!((progress(50, 100) - 0.5).abs() < 1e-6);
    }
}
