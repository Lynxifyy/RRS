//! Vector icons drawn with the painter.
//!
//! Text glyphs are not reliable across the default font stack (arrows and
//! geometric shapes fall back to tofu), so every dock icon is drawn from lines
//! and rectangles instead.

use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Plus,
    Minus,
    Up,
    Down,
    Duplicate,
    Gear,
    Filter,
    Grid,
    List,
    Chevron,
}

pub fn button(ui: &mut egui::Ui, icon: Icon, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        theme::PRIMARY
    } else if resp.hovered() {
        theme::GREY3
    } else {
        theme::GREY5
    };
    ui.painter().rect_filled(rect, 3.0, bg);
    paint(ui, rect, icon, theme::TEXT);
    resp.on_hover_text(tip)
}

pub fn paint(ui: &egui::Ui, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = 4.0;
    let stroke = Stroke::new(1.6, color);
    let p = ui.painter();
    match icon {
        Icon::Plus => {
            p.line_segment([Pos2::new(c.x - s, c.y), Pos2::new(c.x + s, c.y)], stroke);
            p.line_segment([Pos2::new(c.x, c.y - s), Pos2::new(c.x, c.y + s)], stroke);
        }
        Icon::Minus => {
            p.line_segment([Pos2::new(c.x - s, c.y), Pos2::new(c.x + s, c.y)], stroke);
        }
        Icon::Up => {
            p.line_segment([Pos2::new(c.x - s, c.y + 2.0), Pos2::new(c.x, c.y - 3.0)], stroke);
            p.line_segment([Pos2::new(c.x, c.y - 3.0), Pos2::new(c.x + s, c.y + 2.0)], stroke);
        }
        Icon::Down => {
            p.line_segment([Pos2::new(c.x - s, c.y - 2.0), Pos2::new(c.x, c.y + 3.0)], stroke);
            p.line_segment([Pos2::new(c.x, c.y + 3.0), Pos2::new(c.x + s, c.y - 2.0)], stroke);
        }
        Icon::Duplicate => {
            p.rect_stroke(
                Rect::from_min_size(Pos2::new(c.x - 5.0, c.y - 5.0), egui::vec2(7.0, 7.0)),
                1.0,
                stroke,
            );
            p.rect_stroke(
                Rect::from_min_size(Pos2::new(c.x - 2.0, c.y - 2.0), egui::vec2(7.0, 7.0)),
                1.0,
                stroke,
            );
        }
        Icon::Gear => {
            p.circle_stroke(c, 3.2, stroke);
            for i in 0..4 {
                let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.6;
                p.line_segment(
                    [
                        Pos2::new(c.x + a.cos() * 3.4, c.y + a.sin() * 3.4),
                        Pos2::new(c.x + a.cos() * 5.6, c.y + a.sin() * 5.6),
                    ],
                    stroke,
                );
            }
        }
        Icon::Filter => {
            p.line_segment([Pos2::new(c.x - 5.0, c.y - 4.0), Pos2::new(c.x + 5.0, c.y - 4.0)], stroke);
            p.line_segment([Pos2::new(c.x - 5.0, c.y - 4.0), Pos2::new(c.x - 1.0, c.y + 1.0)], stroke);
            p.line_segment([Pos2::new(c.x + 5.0, c.y - 4.0), Pos2::new(c.x + 1.0, c.y + 1.0)], stroke);
            p.line_segment([Pos2::new(c.x - 1.0, c.y + 1.0), Pos2::new(c.x + 1.0, c.y + 1.0)], stroke);
            p.line_segment([Pos2::new(c.x, c.y + 1.0), Pos2::new(c.x, c.y + 5.0)], stroke);
        }
        Icon::Grid => {
            for (dx, dy) in [(-4.0, -4.0), (1.0, -4.0), (-4.0, 1.0), (1.0, 1.0)] {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(c.x + dx, c.y + dy), egui::vec2(3.0, 3.0)),
                    0.5,
                    color,
                );
            }
        }
        Icon::List => {
            for dy in [-4.0, 0.0, 4.0] {
                p.line_segment(
                    [Pos2::new(c.x - 5.0, c.y + dy), Pos2::new(c.x + 5.0, c.y + dy)],
                    stroke,
                );
            }
        }
        Icon::Chevron => {
            p.line_segment([Pos2::new(c.x - 3.0, c.y - 1.5), Pos2::new(c.x, c.y + 1.5)], stroke);
            p.line_segment([Pos2::new(c.x, c.y + 1.5), Pos2::new(c.x + 3.0, c.y - 1.5)], stroke);
        }
    }
}

/// The eye in front of every source row: filled when visible.
pub fn eye(ui: &egui::Ui, rect: Rect, visible: bool) {
    let c = rect.center();
    let color = if visible { theme::TEXT } else { theme::TEXT_MUTED };
    let p = ui.painter();
    p.circle_stroke(c, 4.0, Stroke::new(1.2, color));
    if visible {
        p.circle_filled(c, 1.8, color);
    }
}

/// The padlock in front of every source row.
pub fn lock(ui: &egui::Ui, rect: Rect, locked: bool) {
    let c = rect.center();
    let color = if locked { theme::YELLOW } else { theme::TEXT_MUTED };
    let p = ui.painter();
    let body = Rect::from_min_size(Pos2::new(c.x - 3.5, c.y - 0.5), egui::vec2(7.0, 5.0));
    p.rect_stroke(body, 1.0, Stroke::new(1.2, color));
    p.add(egui::Shape::line(
        vec![
            Pos2::new(c.x - 2.5, c.y - 0.5),
            Pos2::new(c.x - 2.5, c.y - 3.0),
            Pos2::new(c.x + 2.5, c.y - 3.0),
            Pos2::new(c.x + 2.5, c.y - 0.5),
        ],
        Stroke::new(1.2, color),
    ));
}
