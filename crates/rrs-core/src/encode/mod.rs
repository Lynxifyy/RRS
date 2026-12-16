//! Encoding: a small trait plus the FFmpeg and null backends.
//!
//! The encoder owns the codec, the muxer owns the container. `rrs` pipes raw
//! RGBA frames to FFmpeg and reads back an Annex-B H.264 elementary stream,
//! which [`crate::mux::Mp4Writer`] then muxes itself. On Android the same trait
//! is implemented by a MediaCodec bridge, so the pipeline code is identical.

use crate::frame::Frame;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    #[serde(default = "default_bitrate")]
    pub bitrate_kbps: u32,
    #[serde(default = "default_keyint")]
    pub keyint_secs: u32,
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default = "default_profile")]
    pub profile: String,
}

fn default_bitrate() -> u32 {
    6000
}
fn default_keyint() -> u32 {
    2
}
fn default_preset() -> String {
    "veryfast".into()
}
fn default_profile() -> String {
    "high".into()
}

impl Default for VideoSettings {
    fn default() -> Self {
        VideoSettings {
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: default_bitrate(),
            keyint_secs: default_keyint(),
            preset: default_preset(),
            profile: default_profile(),
        }
    }
}

impl VideoSettings {
    pub fn gop(&self) -> u32 {
        (self.fps * self.keyint_secs.max(1)).max(1)
    }

    pub fn validate(&self) -> Result<()> {
        if self.width < 16 || self.height < 16 || self.width > 7680 || self.height > 4320 {
            return Err(Error::Config(format!(
                "unsupported resolution {}x{}",
                self.width, self.height
            )));
        }
        if self.fps == 0 || self.fps > 240 {
            return Err(Error::Config(format!("unsupported fps {}", self.fps)));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncoderKind {
    /// Raw frames to the system `ffmpeg`, Annex-B H.264 back.
    #[default]
    Ffmpeg,
    /// Counts frames and encodes nothing; used by tests and `rrs bench`.
    Null,
}

pub trait Encoder: Send {
    fn push(&mut self, frame: &Frame) -> Result<()>;
    /// Flush and return one Annex-B access unit per frame.
    fn finish(&mut self) -> Result<Vec<Vec<u8>>>;
    fn frames(&self) -> usize;
}

/// Discards frames; useful for benchmarks and for `--encoder null`.
pub struct NullEncoder {
    frames: usize,
}

impl NullEncoder {
    pub fn new() -> Self {
        NullEncoder { frames: 0 }
    }
}

impl Default for NullEncoder {
    fn default() -> Self {
        NullEncoder::new()
    }
}

impl Encoder for NullEncoder {
    fn push(&mut self, _frame: &Frame) -> Result<()> {
        self.frames += 1;
        Ok(())
    }
    fn finish(&mut self) -> Result<Vec<Vec<u8>>> {
        Ok(Vec::new())
    }
    fn frames(&self) -> usize {
        self.frames
    }
}

/// Locate an `ffmpeg` binary: explicit path, `RRS_FFMPEG`, then `PATH`.
pub fn find_ffmpeg(explicit: Option<&str>) -> Option<String> {
    if let Some(p) = explicit {
        if !p.is_empty() {
            return Some(p.to_string());
        }
    }
    if let Ok(p) = std::env::var("RRS_FFMPEG") {
        if !p.is_empty() {
            return Some(p);
        }
    }
    let probe = |bin: &str| {
        Command::new(bin)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    for candidate in ["ffmpeg", "/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"] {
        if probe(candidate) {
            return Some(candidate.to_string());
        }
    }
    None
}

/// H.264 encoder driven through the FFmpeg CLI.
pub struct FfmpegEncoder {
    child: Child,
    stdin: Option<std::process::ChildStdin>,
    reader: Option<std::thread::JoinHandle<std::io::Result<Vec<u8>>>>,
    stderr: Option<std::thread::JoinHandle<String>>,
    frames: usize,
    settings: VideoSettings,
    binary: String,
}

impl FfmpegEncoder {
    pub fn new(settings: VideoSettings, ffmpeg: Option<&str>) -> Result<Self> {
        settings.validate()?;
        let binary = find_ffmpeg(ffmpeg).ok_or_else(|| {
            Error::Encode("ffmpeg was not found; install ffmpeg or pass --encoder null".to_string())
        })?;
        let gop = settings.gop().to_string();
        let mut cmd = Command::new(&binary);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{}x{}", settings.width, settings.height),
            "-r",
            &settings.fps.to_string(),
            "-i",
            "-",
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            &settings.preset,
            "-profile:v",
            &settings.profile,
            "-b:v",
            &format!("{}k", settings.bitrate_kbps),
            "-maxrate",
            &format!("{}k", settings.bitrate_kbps * 3 / 2),
            "-bufsize",
            &format!("{}k", settings.bitrate_kbps * 2),
            "-g",
            &gop,
            "-keyint_min",
            &gop,
            "-sc_threshold",
            "0",
            "-bf",
            "0",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "h264",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| Error::Encode(format!("failed to start {binary}: {e}")))?;
        let mut stdout = child.stdout.take().expect("stdout piped");
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            stdout.read_to_end(&mut buf).map(|_| buf)
        });
        let mut stderr = child.stderr.take().expect("stderr piped");
        let stderr_reader = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = stderr.read_to_string(&mut s);
            s
        });
        let stdin = child.stdin.take();
        Ok(FfmpegEncoder {
            child,
            stdin,
            reader: Some(reader),
            stderr: Some(stderr_reader),
            frames: 0,
            settings,
            binary,
        })
    }

    pub fn settings(&self) -> &VideoSettings {
        &self.settings
    }
}

impl Encoder for FfmpegEncoder {
    fn push(&mut self, frame: &Frame) -> Result<()> {
        if frame.width != self.settings.width || frame.height != self.settings.height {
            return Err(Error::Encode(format!(
                "frame is {}x{} but the encoder is configured for {}x{}",
                frame.width, frame.height, self.settings.width, self.settings.height
            )));
        }
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| Error::Encode("encoder is already finished".into()))?;
        stdin
            .write_all(&frame.data)
            .map_err(|e| Error::Encode(format!("writing to {}: {e}", self.binary)))?;
        self.frames += 1;
        Ok(())
    }

    fn finish(&mut self) -> Result<Vec<Vec<u8>>> {
        drop(self.stdin.take());
        let data = match self.reader.take() {
            Some(h) => h
                .join()
                .map_err(|_| Error::Encode("encoder reader thread panicked".into()))?
                .map_err(|e| Error::Encode(format!("reading encoder output: {e}")))?,
            None => Vec::new(),
        };
        let status = self.child.wait()?;
        let stderr = self
            .stderr
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        if !status.success() && data.is_empty() {
            return Err(Error::Encode(format!(
                "ffmpeg exited with {status}: {}",
                stderr.trim()
            )));
        }
        if data.is_empty() {
            return Err(Error::Encode(format!(
                "ffmpeg produced no output: {}",
                stderr.trim()
            )));
        }
        Ok(crate::mux::split_access_units(&data))
    }

    fn frames(&self) -> usize {
        self.frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Color;

    #[test]
    fn null_encoder_counts() {
        let mut e = NullEncoder::new();
        let f = Frame::filled(32, 32, Color::BLACK);
        e.push(&f).unwrap();
        e.push(&f).unwrap();
        assert_eq!(e.frames(), 2);
        assert!(e.finish().unwrap().is_empty());
    }

    #[test]
    fn settings_validate() {
        let mut s = VideoSettings::default();
        assert!(s.validate().is_ok());
        s.fps = 0;
        assert!(s.validate().is_err());
        s.fps = 60;
        s.width = 4;
        assert!(s.validate().is_err());
    }

    #[test]
    fn gop_from_keyint() {
        let s = VideoSettings {
            fps: 30,
            keyint_secs: 2,
            ..Default::default()
        };
        assert_eq!(s.gop(), 60);
    }

    #[test]
    fn ffmpeg_is_found_on_this_host() {
        // The container ships ffmpeg; the CLI's doctor command reports it too.
        assert!(find_ffmpeg(None).is_some());
    }

    #[test]
    fn ffmpeg_encodes_real_h264() {
        let settings = VideoSettings {
            width: 64,
            height: 48,
            fps: 10,
            bitrate_kbps: 400,
            ..Default::default()
        };
        let mut enc = match FfmpegEncoder::new(settings, None) {
            Ok(e) => e,
            Err(_) => return, // ffmpeg absent: covered by doctor
        };
        for i in 0..10 {
            let mut f = Frame::filled(64, 48, Color::rgb(20, 20, 30));
            f.fill_rect(
                crate::math::Rect::new(i as f32 * 4.0, 10.0, 12.0, 12.0),
                Color::rgb(250, 40, 40),
            );
            enc.push(&f).unwrap();
        }
        let units = enc.finish().unwrap();
        assert_eq!(units.len(), 10, "expected one access unit per frame");
        let first = &units[0];
        assert!(first.windows(4).any(|w| w == [0, 0, 0, 1]));
        let has_idr = crate::mux::split_annexb(first)
            .iter()
            .any(|n| n[0] & 0x1f == 5);
        assert!(has_idr, "first access unit should contain an IDR slice");
    }
}
