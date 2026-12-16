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
use crate::transition::{Direction, Transition, TransitionKind};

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
        "backdrop",
        "Backdrop",
        SourceKind::Gradient {
            from: Color::rgb(16, 20, 38),
            to: Color::rgb(52, 26, 74),
            angle: 30.0,
            width: 1920,
            height: 1080,
        },
    ));
    coll.add_source(Source::new(
        "game",
        "Game Capture",
        SourceKind::Capture {
            device: "display".into(),
            label: "Game Capture".into(),
        },
    ));
    coll.add_source(Source::new(
        "webcam",
        "Video Capture Device",
        SourceKind::Capture {
            device: "camera".into(),
            label: "Cam Link 4K".into(),
        },
    ));
    coll.add_source(text_source(
        "title",
        "Title",
        "Rust Recording Studio",
        74.0,
        FontFace::Bold,
        Color::WHITE,
        TextAlign::Left,
        false,
    ));
    coll.add_source(text_source(
        "subtitle",
        "Subtitle",
        "scenes · sources · filters · transitions · mixer",
        30.0,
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
        "lower_third",
        "Lower Third",
        "LIVE  ·  RRS 1.1",
        34.0,
        FontFace::Bold,
        Color::WHITE,
        TextAlign::Left,
        false,
    ));
    coll.add_source(Source::new(
        "ticker_bar",
        "Ticker Bar",
        SourceKind::Gradient {
            from: Color::rgba(20, 24, 44, 235),
            to: Color::rgba(40, 24, 60, 235),
            angle: 0.0,
            width: 1920,
            height: 74,
        },
    ));
    coll.add_source(Source::new(
        "mic",
        "Microphone",
        SourceKind::Audio {
            device: "default".into(),
            label: "Microphone".into(),
            monitor: false,
        },
    ));
    coll.add_source(Source::new(
        "desktop_audio",
        "Desktop Audio",
        SourceKind::Audio {
            device: "monitor".into(),
            label: "Desktop Audio".into(),
            monitor: false,
        },
    ));

    if let Some(title) = coll.source_mut("title") {
        title.filters.push(Filter::ColorCorrection {
            brightness: 0.02,
            contrast: 1.08,
            saturation: 1.15,
            gamma: 1.0,
            hue_shift: 0.0,
            opacity: 1.0,
        });
    }
    if let Some(webcam) = coll.source_mut("webcam") {
        webcam.filters.push(Filter::Sharpen { amount: 0.25 });
        webcam.filters.push(Filter::ColorCorrection {
            brightness: 0.0,
            contrast: 1.05,
            saturation: 1.1,
            gamma: 1.0,
            hue_shift: 0.0,
            opacity: 1.0,
        });
    }

    // ----------------------------------------------------------------- scene 1
    let mut main = Scene::new("Main").with_background(Color::BLACK);
    main.add(SceneItem::new("m_bg", "backdrop", Transform::default()));
    main.add(SceneItem::new("m_game", "game", {
        let mut t = Transform::at(240.0, 170.0);
        t.scale = Vec2::new(0.95, 0.95);
        t
    }));
    main.add(SceneItem::new("m_cam", "webcam", {
        let mut t = Transform::at(1430.0, 690.0);
        t.scale = Vec2::new(0.31, 0.31);
        t
    }));
    main.add(SceneItem::new("m_ticker", "ticker_bar", {
        let mut t = Transform::at(0.0, 1006.0);
        t
    }));
    main.add(SceneItem::new("m_lower", "lower_third", {
        let mut t = Transform::at(48.0, 1012.0);
        t
    }));
    main.add(SceneItem::new("m_title", "title", {
        let mut t = Transform::at(70.0, 60.0);
        t
    }));
    main.add(SceneItem::new("m_sub", "subtitle", {
        let mut t = Transform::at(74.0, 140.0);
        t
    }));
    main.add(SceneItem::new("m_clock", "clock", {
        let mut t = Transform::at(1850.0, 60.0);
        t.align = _Align::TopRight;
        t
    }));
    main.transition = Some("Fade".into());
    coll.add_scene(main);

    // ----------------------------------------------------------------- scene 2
    let mut gameplay = Scene::new("Gameplay").with_background(Color::BLACK);
    gameplay.add(SceneItem::new("g_bg", "backdrop", Transform::default()));
    gameplay.add(SceneItem::new("g_game", "game", Transform::default()));
    gameplay.add(SceneItem::new("g_cam", "webcam", {
        let mut t = Transform::at(1560.0, 760.0);
        t.scale = Vec2::new(0.24, 0.24);
        t
    }));
    gameplay.transition = Some("Slide".into());
    coll.add_scene(gameplay);

    // ----------------------------------------------------------------- scene 3
    let mut soon = Scene::new("Starting Soon").with_background(Color::rgb(10, 12, 22));
    soon.add(SceneItem::new("s_bg", "backdrop", Transform::default()));
    soon.add(SceneItem::new("s_title", "title", {
        let mut t = Transform::at(960.0, 430.0);
        t.align = _Align::TopCenter;
        t
    }));
    soon.add(SceneItem::new("s_sub", "subtitle", {
        let mut t = Transform::at(960.0, 560.0);
        t.align = _Align::TopCenter;
        t
    }));
    soon.add(SceneItem::new("s_clock", "clock", {
        let mut t = Transform::at(960.0, 660.0);
        t.align = _Align::TopCenter;
        t.scale = Vec2::new(1.6, 1.6);
        t
    }));
    soon.transition = Some("Fade".into());
    coll.add_scene(soon);

    coll.transitions = vec![
        Transition::fade(500),
        Transition::cut(),
        Transition::new(
            "Slide",
            TransitionKind::Slide {
                direction: Direction::Left,
            },
            400,
        ),
        Transition::new(
            "Wipe",
            TransitionKind::Wipe {
                direction: Direction::Right,
                softness: 0.06,
            },
            350,
        ),
    ];
    coll.active_scene = "Main".into();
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

/// The same demo, scaled to a smaller canvas.
///
/// Phones and emulators cannot afford to composite 1080p every frame, so the
/// Android app runs the identical scene graph at half resolution: every
/// transform, gradient and text size is multiplied by `k`.
pub fn scaled_collection(mut coll: SceneCollection, k: f32) -> SceneCollection {
    coll.canvas.width = ((coll.canvas.width as f32 * k) as u32).max(2);
    coll.canvas.height = ((coll.canvas.height as f32 * k) as u32).max(2);
    for source in &mut coll.sources {
        match &mut source.kind {
            SourceKind::Gradient { width, height, .. } => {
                *width = ((*width as f32 * k) as u32).max(1);
                *height = ((*height as f32 * k) as u32).max(1);
            }
            SourceKind::Text { style, .. } => {
                style.size *= k;
            }
            _ => {}
        }
    }
    for scene in &mut coll.scenes {
        for item in &mut scene.items {
            item.transform.pos.x *= k;
            item.transform.pos.y *= k;
            item.transform.crop.left *= k;
            item.transform.crop.right *= k;
            item.transform.crop.top *= k;
            item.transform.crop.bottom *= k;
        }
    }
    coll
}

/// The collection the Android app opens: a 960x540 canvas with the same
/// scenes, sources, filters and audio layout as the desktop demo.
pub fn mobile_collection() -> SceneCollection {
    scaled_collection(demo_collection(), 0.5)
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
        assert_eq!(coll.active_scene, "Main");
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
