//! The OBS "Yami" colour palette, and the egui style derived from it.
//!
//! Values are taken from `frontend/data/themes/Yami.obt` in obs-studio so the
//! app reads as the same product: the same greys for window/base/preview, the
//! same blue for selection and the same accent set for status colours.

use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};

pub const BG_WINDOW: Color32 = Color32::from_rgb(0x1D, 0x1F, 0x26);
pub const BG_BASE: Color32 = Color32::from_rgb(0x27, 0x2A, 0x33);
pub const BG_PREVIEW: Color32 = Color32::from_rgb(0x13, 0x14, 0x1A);
pub const BG_DOCK: Color32 = Color32::from_rgb(0x23, 0x26, 0x2E);
pub const BG_HEADER: Color32 = Color32::from_rgb(0x32, 0x35, 0x40);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x2C, 0x2F, 0x39);

pub const GREY1: Color32 = Color32::from_rgb(0x5B, 0x62, 0x73);
pub const GREY2: Color32 = Color32::from_rgb(0x4E, 0x55, 0x66);
pub const GREY3: Color32 = Color32::from_rgb(0x46, 0x4B, 0x59);
pub const GREY4: Color32 = Color32::from_rgb(0x3C, 0x40, 0x4D);
pub const GREY5: Color32 = Color32::from_rgb(0x32, 0x35, 0x40);

pub const PRIMARY: Color32 = Color32::from_rgb(0x28, 0x4C, 0xB8);
pub const PRIMARY_LIGHT: Color32 = Color32::from_rgb(0x47, 0x6B, 0xD7);
pub const PRIMARY_LIGHTER: Color32 = Color32::from_rgb(0x71, 0x8C, 0xDC);

pub const TEXT: Color32 = Color32::WHITE;
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x96, 0x96, 0x96);

pub const RED: Color32 = Color32::from_rgb(0xE8, 0x5E, 0x75);
pub const GREEN: Color32 = Color32::from_rgb(0x59, 0xD9, 0x66);
pub const YELLOW: Color32 = Color32::from_rgb(0xEA, 0xBC, 0x48);
pub const TEAL: Color32 = Color32::from_rgb(0x3D, 0xBE, 0xF5);
pub const PURPLE: Color32 = Color32::from_rgb(0x99, 0x7F, 0xDC);
pub const PINK: Color32 = Color32::from_rgb(0xE5, 0x61, 0x9A);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.window_fill = BG_WINDOW;
    v.panel_fill = BG_WINDOW;
    v.extreme_bg_color = BG_PREVIEW;
    v.faint_bg_color = BG_BASE;
    v.override_text_color = Some(TEXT);
    v.window_stroke = Stroke::new(1.0, GREY4);
    v.window_rounding = egui::Rounding::same(4.0);
    v.menu_rounding = egui::Rounding::same(4.0);
    v.selection.bg_fill = PRIMARY;
    v.selection.stroke = Stroke::new(1.0, PRIMARY_LIGHTER);
    v.hyperlink_color = PRIMARY_LIGHTER;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG_BASE;
    w.noninteractive.weak_bg_fill = BG_BASE;
    w.noninteractive.bg_stroke = Stroke::new(1.0, GREY4);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.rounding = egui::Rounding::same(3.0);

    w.inactive.bg_fill = GREY5;
    w.inactive.weak_bg_fill = GREY5;
    w.inactive.bg_stroke = Stroke::new(1.0, GREY4);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.rounding = egui::Rounding::same(3.0);

    w.hovered.bg_fill = GREY3;
    w.hovered.weak_bg_fill = GREY3;
    w.hovered.bg_stroke = Stroke::new(1.0, GREY1);
    w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.rounding = egui::Rounding::same(3.0);

    w.active.bg_fill = PRIMARY;
    w.active.weak_bg_fill = PRIMARY;
    w.active.bg_stroke = Stroke::new(1.0, PRIMARY_LIGHTER);
    w.active.fg_stroke = Stroke::new(1.0, TEXT);
    w.active.rounding = egui::Rounding::same(3.0);

    w.open.bg_fill = GREY4;
    w.open.weak_bg_fill = GREY4;
    w.open.fg_stroke = Stroke::new(1.0, TEXT);

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.spacing.interact_size.y = 22.0;
    style.spacing.slider_width = 120.0;
    style.spacing.indent = 14.0;
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.0, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(16.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style(style);
}

/// A dock header: the title, a hairline, and room for the dock's own buttons.
pub fn dock_header(ui: &mut egui::Ui, title: &str) -> egui::Response {
    let resp = egui::Frame::none()
        .fill(BG_HEADER)
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .size(12.0)
                        .strong()
                        .color(TEXT),
                );
            });
        })
        .response;
    resp
}

/// A small square button used by the dock toolbars.
pub fn icon_button(ui: &mut egui::Ui, glyph: &str, tip: &str) -> egui::Response {
    let resp = ui.add(
        egui::Button::new(egui::RichText::new(glyph).size(13.0))
            .min_size(egui::vec2(22.0, 20.0))
            .frame(true),
    );
    resp.on_hover_text(tip)
}

/// The label shown in the status bar: dim, small, with a value in white.
pub fn status_item(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    ui.label(
        egui::RichText::new(format!("{label} {value}"))
            .size(11.5)
            .color(color),
    );
}
