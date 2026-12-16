//! `rrs render` and `rrs record`.

use crate::RenderArgs;
use rrs_core::config::SceneCollection;
use rrs_core::encode::{EncoderKind, VideoSettings};
use rrs_core::pipeline::{render_offline, render_png, Container, LiveRecorder, RecordOptions};
use rrs_core::{demo, Error, Result};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn load_collection(args: &RenderArgs) -> Result<SceneCollection> {
    if args.demo || !args.collection.exists() {
        Ok(demo::demo_collection())
    } else {
        SceneCollection::load(&args.collection)
    }
}

fn pick_scene(coll: &SceneCollection, args: &RenderArgs) -> Result<String> {
    if let Some(s) = &args.scene {
        if coll.scene(s).is_none() {
            return Err(Error::Missing(format!(
                "scene {s:?} is not in the collection"
            )));
        }
        return Ok(s.clone());
    }
    if !coll.active_scene.is_empty() && coll.scene(&coll.active_scene).is_some() {
        return Ok(coll.active_scene.clone());
    }
    coll.scenes
        .first()
        .map(|s| s.name.clone())
        .ok_or_else(|| Error::Config("collection has no scenes".into()))
}

pub fn run(args: RenderArgs, live: bool) -> Result<()> {
    let coll = load_collection(&args)?;
    let scene = pick_scene(&coll, &args)?;

    if let Some(png) = &args.png {
        let out = png.clone();
        let frame = render_png(&coll, &scene, args.at, &out)?;
        if args.json {
            let v = serde_json::json!({
                "scene": scene,
                "png": out,
                "width": frame.width,
                "height": frame.height,
                "at": args.at,
            });
            println!("{}", serde_json::to_string_pretty(&v)?);
        } else {
            println!(
                "wrote {} ({}x{} at t={:.2}s)",
                out.display(),
                frame.width,
                frame.height,
                args.at
            );
        }
        return Ok(());
    }

    let container = match args.format.as_deref() {
        Some("clip") => Container::Clip,
        Some("none") => Container::None,
        Some("mp4") | None => Container::Mp4,
        Some(other) => return Err(Error::Config(format!("unknown --format {other:?}"))),
    };
    let encoder = match args.encoder.as_deref() {
        Some("null") => EncoderKind::Null,
        Some("ffmpeg") | None => EncoderKind::Ffmpeg,
        Some(other) => return Err(Error::Config(format!("unknown --encoder {other:?}"))),
    };

    let video = VideoSettings {
        width: args.width.unwrap_or(coll.canvas.width),
        height: args.height.unwrap_or(coll.canvas.height),
        fps: args.fps.unwrap_or(coll.canvas.fps),
        bitrate_kbps: args.bitrate.unwrap_or(6000),
        keyint_secs: 2,
        preset: args.preset.clone().unwrap_or_else(|| "veryfast".into()),
        profile: "high".into(),
    };

    let ext = match container {
        Container::Clip => "rrsr",
        _ => "mp4",
    };
    let out = args.out.clone().unwrap_or_else(|| {
        PathBuf::from(format!(
            "RRS {}.{ext}",
            scene.replace(' ', "_").to_lowercase()
        ))
    });
    let opts = RecordOptions {
        video: video.clone(),
        output: out.clone(),
        encoder,
        container,
        ffmpeg: None,
    };

    if !args.json {
        println!(
            "RRS {}  v{}",
            if live { "record" } else { "render" },
            rrs_core::version()
        );
        println!(
            "  collection  {}",
            if args.demo {
                "<demo>".to_string()
            } else {
                args.collection.display().to_string()
            }
        );
        println!("  scene       {scene}");
        println!(
            "  canvas      {}x{} @ {} fps",
            video.width, video.height, video.fps
        );
        println!(
            "  encoder     {} ({} kbps, {})",
            if encoder == EncoderKind::Null {
                "null"
            } else {
                "libx264"
            },
            video.bitrate_kbps,
            video.preset
        );
        println!("  output      {}", out.display());
    }

    let report = if live {
        let recorder = LiveRecorder::start(coll, scene.clone(), opts)?;
        let deadline = Instant::now() + Duration::from_secs_f64(args.seconds);
        let mut last = Instant::now();
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(500));
            if !args.json && last.elapsed() >= Duration::from_millis(500) {
                let s = recorder.stats();
                println!(
                    "  {:>6.1}s  frames {:>5}  {:.1} fps  dropped {}  render {:.1} ms",
                    s.elapsed_ms as f64 / 1000.0,
                    s.frames,
                    s.fps(),
                    s.dropped,
                    s.last_render_ms as f64
                );
                last = Instant::now();
            }
        }
        recorder.stop()?
    } else {
        render_offline(&coll, &scene, args.seconds, &opts)?
    };

    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    println!(
        "  frames      {} in {:.2} s ({:.1} fps)",
        report.frames,
        report.render_ms as f64 / 1000.0,
        report.fps()
    );
    if let Some(info) = &report.info {
        if let Some(v) = &info.video {
            println!(
                "  video       h264 {}x{} @ {} fps, {:.2} s",
                v.width,
                v.height,
                v.timescale,
                info.duration_ms as f64 / 1000.0
            );
        }
        if let Some(a) = &info.audio {
            println!(
                "  audio       aac {} Hz, {} ticks",
                a.timescale, a.duration_ticks
            );
        }
    }
    if report.bytes > 0 {
        println!(
            "  size        {:.2} MiB ({:.0} kbps)",
            report.bytes as f64 / (1024.0 * 1024.0),
            report.bitrate_kbps()
        );
    }
    if let Some(path) = &report.path {
        println!("  wrote       {}", path.display());
    }
    Ok(())
}
