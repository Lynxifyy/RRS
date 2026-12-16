//! `rrs` — the RRS command line interface.
//!
//! Subcommands: `render`, `record`, `probe`, `scenes`, `doctor`, `bench`, `init`.

mod doctor;
mod render;
mod report;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "rrs",
    version,
    about = "Rust Recording Studio — scenes, sources, filters and recording from the terminal",
    long_about = "RRS is a from-scratch Rust rebuild of the OBS Studio core model.\n\n\
        `rrs render` produces a deterministic MP4 with no display server,\n\
        `rrs record` runs a clocked capture, `rrs probe` inspects a file,\n\
        `rrs scenes` validates a collection, `rrs doctor` checks the host and\n\
        `rrs bench` measures the software compositor."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render a scene to MP4 (or a raw RRS clip) as fast as possible.
    Render(RenderArgs),
    /// Record in real time and print live statistics.
    Record(RenderArgs),
    /// Inspect an MP4: tracks, resolution, frame rate, duration.
    Probe {
        /// File to inspect.
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// List scenes and sources, and validate a collection.
    Scenes {
        /// Scene collection JSON.
        #[arg(long, default_value = "collection.json")]
        collection: PathBuf,
        /// Use the built-in demo collection instead of a file.
        #[arg(long)]
        demo: bool,
        #[arg(long)]
        json: bool,
    },
    /// Report the host environment: RRS, Rust, FFmpeg, config paths.
    Doctor {
        #[arg(long)]
        json: bool,
    },
    /// Measure compositor throughput at several resolutions.
    Bench {
        /// Seconds of frames to render per resolution.
        #[arg(long, default_value_t = 2.0)]
        seconds: f64,
        #[arg(long)]
        json: bool,
    },
    /// Write the demo collection and profile into a directory.
    Init {
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
}

#[derive(clap::Args, Clone)]
pub struct RenderArgs {
    /// Scene collection JSON. Omit with --demo to use the built-in demo.
    #[arg(long, default_value = "collection.json")]
    pub collection: PathBuf,
    /// Use the built-in demo collection.
    #[arg(long)]
    pub demo: bool,
    /// Scene to render.
    #[arg(long)]
    pub scene: Option<String>,
    /// Seconds to render.
    #[arg(long, default_value_t = 5.0)]
    pub seconds: f64,
    /// Output file.
    #[arg(long, short)]
    pub out: Option<PathBuf>,
    #[arg(long)]
    pub width: Option<u32>,
    #[arg(long)]
    pub height: Option<u32>,
    #[arg(long)]
    pub fps: Option<u32>,
    #[arg(long)]
    pub bitrate: Option<u32>,
    #[arg(long)]
    pub preset: Option<String>,
    /// `ffmpeg` or `null`.
    #[arg(long)]
    pub encoder: Option<String>,
    /// `mp4` or `clip`.
    #[arg(long)]
    pub format: Option<String>,
    /// Write a single PNG frame instead of a video.
    #[arg(long)]
    pub png: Option<PathBuf>,
    /// Timestamp (seconds) used by --png.
    #[arg(long, default_value_t = 1.0)]
    pub at: f64,
    #[arg(long)]
    pub json: bool,
}

fn main() {
    let cli = Cli::parse();
    let code = match run(cli) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("rrs: {e}");
            1
        }
    };
    std::process::exit(code);
}

fn run(cli: Cli) -> rrs_core::Result<()> {
    match cli.command {
        Command::Render(args) => render::run(args, false),
        Command::Record(args) => render::run(args, true),
        Command::Probe { file, json } => report::probe(&file, json),
        Command::Scenes {
            collection,
            demo,
            json,
        } => report::scenes(&collection, demo, json),
        Command::Doctor { json } => doctor::run(json),
        Command::Bench { seconds, json } => report::bench(seconds, json),
        Command::Init { dir } => {
            rrs_core::demo::write_demo_files(&dir)?;
            println!(
                "wrote {}/collection.json and {}/profile.json",
                dir.display(),
                dir.display()
            );
            Ok(())
        }
    }
}
