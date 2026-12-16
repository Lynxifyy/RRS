//! RRS core: the platform-independent half of Rust Recording Studio.
//!
//! The crate owns everything that does not need an operating system:
//!
//! * [`scene`] — scenes, scene items, transforms, alignment and bounds
//! * [`source`] — colour, gradient, image, text, nested scene, clip, capture
//! * [`capture`] — screen/camera capture providers decoded from FFmpeg
//! * [`stream`] — RTMP/SRT output through an FFmpeg child process
//! * [`compositor`] — the deterministic software rasteriser
//! * [`filters`] — video filter chain (colour correction, keys, crop, scroll, …)
//! * [`transition`] — cut / fade / slide / wipe / stinger
//! * [`audio`] — mixer, resampler, meters and audio filters
//! * [`mux`] — an MP4 writer written from scratch (avc1 + mp4a)
//! * [`encode`] — encoder trait plus the FFmpeg and null backends
//! * [`pipeline`] — clocked recording and deterministic offline rendering
//! * [`config`] — scene collections and profiles as JSON
//!
//! Nothing in here links a window system, a capture API or a codec library, so
//! the same code builds for the desktop, for Android (`aarch64-linux-android`,
//! `x86_64-linux-android`) and for the host test runner.

pub mod audio;
pub mod capture;
pub mod compositor;
pub mod config;
pub mod demo;
pub mod encode;
pub mod filters;
pub mod frame;
pub mod math;
pub mod mux;
pub mod pipeline;
pub mod scene;
pub mod source;
pub mod stream;
pub mod text;
pub mod transition;

use std::fmt;

/// Everything that can go wrong inside RRS.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Png(String),
    Json(serde_json::Error),
    Encode(String),
    Mux(String),
    Config(String),
    Missing(String),
    Platform(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Png(e) => write!(f, "png: {e}"),
            Error::Json(e) => write!(f, "json: {e}"),
            Error::Encode(e) => write!(f, "encode: {e}"),
            Error::Mux(e) => write!(f, "mux: {e}"),
            Error::Config(e) => write!(f, "config: {e}"),
            Error::Missing(e) => write!(f, "missing: {e}"),
            Error::Platform(e) => write!(f, "platform: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            Error::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Crate version, shown by `rrs --version` and the About box.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
