//! `rrs doctor`: what this host can and cannot do.

use rrs_core::encode::find_ffmpeg;
use rrs_core::Result;
use std::process::Command;

struct Check {
    name: &'static str,
    ok: bool,
    detail: String,
}

pub fn run(json: bool) -> Result<()> {
    let mut checks = Vec::new();

    checks.push(Check {
        name: "rrs",
        ok: true,
        detail: format!("v{}", rrs_core::version()),
    });
    checks.push(Check {
        name: "host",
        ok: true,
        detail: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    });
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    checks.push(Check {
        name: "cpu",
        ok: true,
        detail: format!("{cores} logical cores"),
    });

    let ffmpeg = find_ffmpeg(None);
    let ffmpeg_version = ffmpeg.as_ref().and_then(|bin| {
        Command::new(bin)
            .arg("-version")
            .output()
            .ok()
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .map(|l| l.to_string())
            })
    });
    checks.push(Check {
        name: "ffmpeg",
        ok: ffmpeg.is_some(),
        detail: ffmpeg_version
            .clone()
            .unwrap_or_else(|| "not found (use --encoder null or install ffmpeg)".into()),
    });

    let libx264 = Command::new(ffmpeg.clone().unwrap_or_else(|| "ffmpeg".into()))
        .args(["-hide_banner", "-h", "encoder=libx264"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("libx264"))
        .unwrap_or(false);
    checks.push(Check {
        name: "libx264",
        ok: libx264,
        detail: if libx264 {
            "H.264 encoder available".into()
        } else {
            "not listed by ffmpeg -h encoder=libx264".into()
        },
    });

    let config = rrs_core::config::config_dir();
    let writable = std::fs::create_dir_all(&config)
        .and_then(|_| {
            let probe = config.join(".doctor");
            std::fs::write(&probe, b"ok")?;
            std::fs::remove_file(&probe)
        })
        .is_ok();
    checks.push(Check {
        name: "config",
        ok: writable,
        detail: format!(
            "{} ({})",
            config.display(),
            if writable { "writable" } else { "read-only" }
        ),
    });

    let tmp_ok = std::env::temp_dir().is_dir();
    checks.push(Check {
        name: "temp",
        ok: tmp_ok,
        detail: std::env::temp_dir().display().to_string(),
    });

    let demo_ok = rrs_core::demo::demo_collection().validate().is_empty();
    checks.push(Check {
        name: "demo",
        ok: demo_ok,
        detail: "built-in collection validates".into(),
    });

    if json {
        let v = serde_json::json!({
            "checks": checks.iter().map(|c| serde_json::json!({
                "name": c.name, "ok": c.ok, "detail": c.detail
            })).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }

    println!("RRS doctor");
    for c in &checks {
        println!(
            "  [{}] {:<8} {}",
            if c.ok { "ok" } else { "--" },
            c.name,
            c.detail
        );
    }
    if ffmpeg.is_none() {
        println!();
        println!("  ffmpeg is required to encode H.264. Install it, or render with --encoder null");
        println!("  to exercise the compositor without producing a file.");
    }
    Ok(())
}
