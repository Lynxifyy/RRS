//! The demo collection: three scenes that exercise every source type.
//!
//! `rrs scenes --demo` writes it out, the desktop studio opens it on first run,
//! and the tests render it. It is deliberately built only from sources that do
//! not need a display server, so it renders identically everywhere.

use crate::compositor::Compositor;
use crate::config::{Canvas, OutputConfig, Profile, SceneCollection};
use crate::filters::Filter;
use crate::frame::BlendMode;
use crate::math::{Color, Vec2};
use crate::scene::{Align as _Align, Bounds, Scene, SceneItem, Transform};
use crate::source::{Source, SourceKind, TestPatternProvider};
use crate::text::{Background, FontFace, Outline, TextAlign, TextStyle};

const INK: Color = Color::rgb(11, 16, 32);
const VIOLET: Color = Color::rgb(64, 28, 110);
const ACCENT: Color = Color::rgb(255, 122, 26);
const CYAN: Color = Color::rgb(86, 214, 255);
const PANEL: Color = Color::rgb(18, 22, 38);

#[allow(clippy::too_many_arguments)]
fn text_source(
    id: &str,
    name: &str,
    text: &str,
    size: f32,
    face: FontFace,
    color: Color,
    align: TextAlign,
    dynamic: bool,
) -> Source {
    Source::new(
        id,
        name,
        SourceKind::Text {
            text: text.into(),
            style: TextStyle {
                size,
                color,
                face,
                align,
                line_spacing: 1.12,
                outline: Some(Outline {
                    width: size * 0.045,
                    color: Color::rgba(0, 0, 0, 200),
                }),
                shadow: Some(Vec2::new(0.0, size * 0.05)),
                shadow_color: Color::rgba(0, 0, 0, 120),
                background: None,
                max_width: None,
                letter_spacing: 0.0,
            },
            file: None,
            dynamic,
            width: None,
            height: None,
        },
    )
}

/// The collection the CLI, the tests and the studio start from.
pub fn demo_collection() -> SceneCollection {
    let mut coll = SceneCollection::new("RRS Demo");
    coll.canvas = Canvas {
        width: 1920,
        height: 1080,
        fps: 60,
    };

    // ---------------------------------------------------------------- sources
    coll.add_source(Source::new(
        "bg",
        "Wallpaper",
        SourceKind::Gradient {
            from: INK,
            to: VIOLET,
            angle: 35.0,
            width: 1920,
            height: 1080,
        },
    ));
    coll.add_source(Source::new(
        "display",
        "Display Capture",
        SourceKind::Capture {
            device: "display".into(),
            label: "Display Capture".into(),
        },
    ));
    coll.add_source(Source::new(
        "frame",
        "Display Frame",
        SourceKind::Gradient {
            from: Color::rgb(38, 44, 66),
            to: Color::rgb(28, 32, 52),
            angle: 90.0,
            width: 1544,
            height: 879,
        },
    ));
    coll.add_source(Source::new(
        "header",
        "Header Bar",
        SourceKind::Gradient {
            from: Color::rgba(10, 12, 22, 235),
            to: Color::rgba(30, 18, 52, 235),
            angle: 0.0,
            width: 1920,
            height: 96,
        },
    ));
    coll.add_source(Source::new(
        "footer",
        "Footer Bar",
        SourceKind::Gradient {
            from: Color::rgba(12, 14, 26, 235),
            to: Color::rgba(28, 20, 44, 235),
            angle: 0.0,
            width: 1920,
            height: 84,
        },
    ));
    coll.add_source(text_source(
        "title",
        "Studio Title",
        "Rust Recording Studio",
        52.0,
        FontFace::Bold,
        Color::WHITE,
        TextAlign::Left,
        false,
    ));
    coll.add_source(text_source(
        "tagline",
        "Tagline",
        "scenes · sources · filters · transitions",
        24.0,
        FontFace::Mono,
        CYAN,
        TextAlign::Left,
        false,
    ));
    coll.add_source(text_source(
        "clock",
        "Clock",
        "{time}",
        40.0,
        FontFace::Mono,
        Color::rgb(226, 232, 245),
        TextAlign::Right,
        true,
    ));
    coll.add_source(text_source(
        "stats",
        "Output Stats",
        "1920x1080 · 60 fps · H.264 · 6 Mbps",
        22.0,
        FontFace::Mono,
        Color::rgb(170, 180, 200),
        TextAlign::Left,
        false,
    ));
    coll.add_source(text_source(
        "live",
        "Live Badge",
        "● LIVE",
        26.0,
        FontFace::Bold,
        Color::rgb(255, 90, 90),
        TextAlign::Left,
        false,
    ));
    coll.add_source(text_source(
        "elapsed",
        "Elapsed",
        "{elapsed}",
        26.0,
        FontFace::Mono,
        Color::rgb(220, 226, 240),
        TextAlign::Right,
        true,
    ));
    coll.add_source(text_source(
        "watermark",
        "Watermark",
        "RRS",
        220.0,
        FontFace::Bold,
        Color::rgba(255, 255, 255, 255),
        TextAlign::Center,
        false,
    ));
    coll.add_source(Source::new(
        "mic",
        "Microphone",
        SourceKind::Audio {
            device: "default_mic".into(),
            label: "Microphone (default)".into(),
            monitor: true,
        },
    ));
    coll.add_source(Source::new(
        "desktop_audio",
        "Desktop Audio",
        SourceKind::Audio {
            device: "default_output".into(),
            label: "Desktop Audio".into(),
            monitor: false,
        },
    ));

    // --------------------------------------------------------------- scene one
    let mut studio = Scene::new("Studio").with_background(INK);
    studio.add(SceneItem::new("s_bg", "bg", Transform::default()));
    studio.add(SceneItem::new(
        "s_frame",
        "frame",
        Transform::at(188.0, 118.0),
    ));
    studio.add(SceneItem::new(
        "s_display",
        "display",
        Transform::at(200.0, 130.0),
    ));
    studio.add(SceneItem::new(
        "s_header",
        "header",
        Transform::at(0.0, 0.0),
    ));
    studio.add(SceneItem::new(
        "s_title",
        "title",
        Transform::at(48.0, 16.0),
    ));
    studio.add(SceneItem::new(
        "s_tagline",
        "tagline",
        Transform::at(50.0, 66.0),
    ));
    studio.add(SceneItem::new("s_clock", "clock", {
        let mut t = Transform::at(1872.0, 26.0);
        t.align = _Align::TopRight;
        t
    }));
    studio.add(SceneItem::new(
        "s_footer",
        "footer",
        Transform::at(0.0, 996.0),
    ));
    studio.add(SceneItem::new(
        "s_live",
        "live",
        Transform::at(48.0, 1014.0),
    ));
    studio.add(SceneItem::new(
        "s_stats",
        "stats",
        Transform::at(220.0, 1018.0),
    ));
    studio.add(SceneItem::new("s_elapsed", "elapsed", {
        let mut t = Transform::at(1872.0, 1018.0);
        t.align = _Align::TopRight;
        t
    }));
    let mut wm = SceneItem::new("s_watermark", "watermark", {
        let mut t = Transform::at(1690.0, 760.0);
        t.scale = Vec2::new(0.28, 0.28);
        t.align = _Align::TopRight;
        t
    });
    wm = wm.with_opacity(0.16).with_blend(BlendMode::Screen);
    studio.add(wm);
    coll.add_scene(studio);

    // --------------------------------------------------------------- scene two
    let mut gameplay = Scene::new("Gameplay").with_background(Color::BLACK);
    gameplay.add(SceneItem::new("g_bg", "bg", Transform::default()));
    gameplay.add(SceneItem::new(
        "g_display",
        "display",
        Transform {
            bounds: Bounds::Fill,
            ..Default::default()
        },
    ));
    let mut vignette = SceneItem::new("g_live", "live", Transform::at(40.0, 40.0));
    vignette.filters.push(Filter::ColorCorrection {
        brightness: 0.05,
        contrast: 1.1,
        saturation: 1.2,
        gamma: 1.0,
        hue_shift: 0.0,
        opacity: 1.0,
    });
    gameplay.add(vignette);
    gameplay.add(SceneItem::new("g_elapsed", "elapsed", {
        let mut t = Transform::at(1880.0, 40.0);
        t.align = _Align::TopRight;
        t
    }));
    coll.add_scene(gameplay);

    // ------------------------------------------------------------- scene three
    let mut soon = Scene::new("Starting Soon").with_background(INK);
    soon.add(SceneItem::new("b_bg", "bg", Transform::default()));
    let mut logo = SceneItem::new("b_watermark", "watermark", {
        let mut t = Transform::at(960.0, 380.0);
        t.align = _Align::Center;
        t.scale = Vec2::new(0.5, 0.5);
        t
    });
    logo = logo.with_opacity(0.9);
    soon.add(logo);
    soon.add(SceneItem::new("b_title", "title", {
        let mut t = Transform::at(960.0, 600.0);
        t.align = _Align::TopCenter;
        t
    }));
    soon.add(SceneItem::new("b_tagline", "tagline", {
        let mut t = Transform::at(960.0, 680.0);
        t.align = _Align::TopCenter;
        t
    }));
    soon.add(SceneItem::new("b_clock", "clock", {
        let mut t = Transform::at(960.0, 780.0);
        t.align = _Align::TopCenter;
        t
    }));
    coll.add_scene(soon);

    coll.active_scene = "Studio".into();
    coll
}

/// A profile that matches the demo collection.
pub fn demo_profile() -> Profile {
    Profile {
        name: "RRS Demo".into(),
        canvas: Canvas {
            width: 1920,
            height: 1080,
            fps: 60,
        },
        output: OutputConfig {
            directory: std::path::PathBuf::from("recordings"),
            filename: "RRS %Y-%m-%d %H-%M-%S".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Write `collection.json` and `profile.json` into `dir`.
pub fn write_demo_files(dir: impl AsRef<std::path::Path>) -> crate::Result<()> {
    let dir = dir.as_ref();
    std::fs::create_dir_all(dir)?;
    demo_collection().save(dir.join("collection.json"))?;
    demo_profile().save(dir.join("profile.json"))?;
    Ok(())
}

/// Register a synthetic capture for every Capture source that has no real
/// backend. On a headless host, in CI and on the emulator this is what makes
/// `Display Capture` render something instead of nothing.
pub fn register_fallback_providers(compositor: &mut Compositor, coll: &SceneCollection) {
    for source in &coll.sources {
        if let SourceKind::Capture { device, label } = &source.kind {
            if !compositor.has_provider(device) {
                let title = if label.is_empty() {
                    device.as_str()
                } else {
                    label.as_str()
                };
                compositor.register_provider(
                    device,
                    Box::new(TestPatternProvider::new(1520, 855, title)),
                );
            }
        }
    }
}

/// Make a text source with a solid background box, used by overlays.
pub fn badge_source(id: &str, name: &str, text: &str, color: Color, bg: Color) -> Source {
    Source::new(
        id,
        name,
        SourceKind::Text {
            text: text.into(),
            style: TextStyle {
                size: 34.0,
                color,
                face: FontFace::Bold,
                align: TextAlign::Center,
                line_spacing: 1.1,
                outline: None,
                shadow: None,
                shadow_color: Color::TRANSPARENT,
                background: Some(Background {
                    color: bg,
                    padding: 16.0,
                    radius: 8.0,
                }),
                max_width: None,
                letter_spacing: 0.0,
            },
            file: None,
            dynamic: false,
            width: None,
            height: None,
        },
    )
}

/// Colour used for the accent in generated thumbnails.
pub fn accent() -> Color {
    ACCENT
}

/// Panel colour shared by generated UI previews.
pub fn panel() -> Color {
    PANEL
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compositor::Compositor;

    #[test]
    fn demo_has_three_scenes() {
        let coll = demo_collection();
        assert_eq!(coll.scenes.len(), 3);
        assert_eq!(coll.active_scene, "Studio");
    }

    #[test]
    fn every_scene_renders() {
        let coll = demo_collection();
        let mut c = Compositor::new(320, 180);
        for scene in &coll.scenes {
            let frame = c.render(&coll, &scene.name, 1.5).unwrap();
            assert_eq!((frame.width, frame.height), (320, 180));
        }
    }

    #[test]
    fn demo_files_are_written() {
        let dir = std::env::temp_dir().join("rrs-demo-files");
        write_demo_files(&dir).unwrap();
        assert!(dir.join("collection.json").exists());
        assert!(dir.join("profile.json").exists());
        let coll = SceneCollection::load(dir.join("collection.json")).unwrap();
        assert_eq!(coll.scenes.len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn badge_source_is_text() {
        let s = badge_source("b", "Badge", "REC", Color::WHITE, Color::BLACK);
        assert_eq!(s.type_name(), "Text");
    }
}
