//! RRS Studio — the desktop front end.
//!
//! Layout mirrors OBS: menu bar, scenes and sources docks on the left,
//! preview/program in the middle, properties, filters and the audio mixer on
//! the right, and a stats bar along the bottom. Everything is drawn with egui
//! and rendered by `rrs-core`, so the preview is the same compositor that
//! writes the MP4.

mod panels;
mod state;

use eframe::egui;
use state::Studio;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1680.0, 1000.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_title("RRS Studio — Rust Recording Studio"),
        ..Default::default()
    };
    eframe::run_native(
        "RRS Studio",
        options,
        Box::new(|cc| Ok(Box::new(Studio::new(cc)))),
    )
}
