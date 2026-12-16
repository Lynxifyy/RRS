//! RRS Studio — the desktop front end.
//!
//! The window is laid out like OBS: menu bar, full-height Scenes/Sources column,
//! Audio Mixer / Scene Transitions / Controls along the bottom, the canvas in
//! the middle and a status bar with CPU, FPS, dropped frames and timers.

mod app;
mod dialogs;
mod docks;
mod icons;
mod theme;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1600.0, 940.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_title("RRS 1.1.0 — Rust Recording Studio"),
        ..Default::default()
    };
    eframe::run_native(
        "RRS Studio",
        options,
        Box::new(|cc| Ok(Box::new(app::Studio::new(cc)))),
    )
}
