//! `rrs probe`, `rrs scenes` and `rrs bench`.

use rrs_core::compositor::Compositor;
use rrs_core::config::SceneCollection;
use rrs_core::encode::Encoder;
use rrs_core::encode::NullEncoder;
use rrs_core::mux::{inspect, Mp4Info};
use rrs_core::{demo, Error, Result};
use std::path::Path;
use std::process::Command;
use std::time::Instant;

pub fn probe(file: &Path, json: bool) -> Result<()> {
    let data = std::fs::read(file)
        .map_err(|e| Error::Config(format!("cannot read {}: {e}", file.display())))?;
    let info: Mp4Info = inspect(&data)?;
    let ffprobe = ffprobe_summary(file);

    if json {
        let v = serde_json::json!({
            "file": file,
            "bytes": data.len(),
            "duration_ms": info.duration_ms,
            "video": info.video,
            "audio": info.audio,
            "ffprobe": ffprobe,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }

    println!("RRS probe  {}", file.display());
    println!(
        "  size        {:.2} MiB ({} bytes)",
        data.len() as f64 / 1048576.0,
        data.len()
    );
    println!("  duration    {:.2} s", info.duration_ms as f64 / 1000.0);
    if let Some(v) = &info.video {
        println!(
            "  video       {}x{}  timescale {}  {} ticks  ({:.2} fps)",
            v.width, v.height, v.timescale, v.duration_ticks, v.timescale as f64
        );
    }
    if let Some(a) = &info.audio {
        println!(
            "  audio       {} Hz  {} ticks  ({:.2} s)",
            a.timescale,
            a.duration_ticks,
            a.duration_ticks as f64 / a.timescale.max(1) as f64
        );
    }
    if let Some(ff) = ffprobe {
        println!("  ffprobe     {ff}");
    }
    Ok(())
}

fn ffprobe_summary(file: &Path) -> Option<String> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height,r_frame_rate,nb_frames",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(file)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = Vec::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if !v.is_empty() && v != "N/A" {
                parts.push(format!("{k}={v}"));
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

pub fn scenes(collection: &Path, use_demo: bool, json: bool) -> Result<()> {
    let coll = if use_demo || !collection.exists() {
        demo::demo_collection()
    } else {
        SceneCollection::load(collection)?
    };
    let problems = coll.validate();

    if json {
        let v = serde_json::json!({
            "name": coll.name,
            "canvas": {"width": coll.canvas.width, "height": coll.canvas.height, "fps": coll.canvas.fps},
            "active_scene": coll.active_scene,
            "scenes": coll.scenes.iter().map(|s| serde_json::json!({
                "name": s.name,
                "items": s.items.len(),
                "transition": s.transition,
            })).collect::<Vec<_>>(),
            "sources": coll.sources.iter().map(|s| serde_json::json!({
                "id": s.id,
                "name": s.name,
                "type": s.type_name(),
                "muted": s.muted,
                "volume_db": s.volume_db,
                "filters": s.filters.len(),
            })).collect::<Vec<_>>(),
            "transitions": coll.transitions.iter().map(|t| &t.name).collect::<Vec<_>>(),
            "problems": problems,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }

    println!(
        "RRS scenes  {}  ({}x{} @ {} fps)",
        coll.name, coll.canvas.width, coll.canvas.height, coll.canvas.fps
    );
    println!("  active scene  {}", coll.active_scene);
    println!();
    for scene in &coll.scenes {
        println!("  ● {}", scene.name);
        for item in scene.items_top_down() {
            let source = coll.source(&item.source);
            let kind = source.map(|s| s.type_name()).unwrap_or("MISSING");
            let name = source.map(|s| s.name.as_str()).unwrap_or(&item.source);
            let vis = if item.visible { " " } else { "hidden" };
            println!(
                "      {:<28} {:<10} {:<8} {}",
                truncate(name, 28),
                kind,
                vis,
                if item.opacity < 1.0 {
                    format!("{:.0}%", item.opacity * 100.0)
                } else {
                    String::new()
                }
            );
        }
    }
    println!();
    println!("  sources ({})", coll.sources.len());
    for s in &coll.sources {
        let audio = if s.is_audio() {
            format!(
                "  {} {:.1} dB{}",
                if s.muted { "muted" } else { "vol" },
                s.volume_db,
                if s.filters.is_empty() {
                    String::new()
                } else {
                    format!(", {} filters", s.filters.len())
                }
            )
        } else if s.filters.is_empty() {
            String::new()
        } else {
            format!("  {} filters", s.filters.len())
        };
        println!(
            "      {:<10} {:<28}{audio}",
            s.type_name(),
            truncate(&s.name, 28)
        );
    }
    println!();
    println!(
        "  transitions: {}",
        coll.transitions
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    if problems.is_empty() {
        println!("  validation: OK");
        Ok(())
    } else {
        for p in &problems {
            println!("  validation: {p}");
        }
        Err(Error::Config(format!("{} problems found", problems.len())))
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn bench(seconds: f64, json: bool) -> Result<()> {
    let coll = demo::demo_collection();
    let resolutions = [(640, 360), (1280, 720), (1920, 1080), (2560, 1440)];
    let mut rows = Vec::new();

    for (w, h) in resolutions {
        let mut compositor = Compositor::new(w, h);
        demo::register_fallback_providers(&mut compositor, &coll);
        let mut encoder = NullEncoder::new();
        let frames = ((seconds * 60.0) as usize).max(1);
        let start = Instant::now();
        for i in 0..frames {
            let t = i as f64 / 60.0;
            let frame = compositor.render(&coll, "Studio", t)?;
            encoder.push(&frame)?;
        }
        let elapsed = start.elapsed().as_secs_f64();
        let fps = frames as f64 / elapsed;
        let ms = elapsed * 1000.0 / frames as f64;
        rows.push((w, h, fps, ms));
        if !json {
            println!(
                "  {}x{}  {:>8.1} fps  {:>6.2} ms/frame  ({:.1} MPx/s)",
                w,
                h,
                fps,
                ms,
                (w as f64 * h as f64 * fps) / 1e6
            );
        }
    }

    if json {
        let v = serde_json::json!({
            "scene": "Studio",
            "results": rows.iter().map(|(w,h,fps,ms)| serde_json::json!({
                "width": w, "height": h, "fps": fps, "ms_per_frame": ms
            })).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
    }
    Ok(())
}
