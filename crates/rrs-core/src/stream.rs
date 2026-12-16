//! Live streaming through an FFmpeg child process.
//!
//! The compositor produces RGBA frames; they are piped as `rawvideo` into
//! FFmpeg, which encodes H.264 and muxes FLV. That covers RTMP (`rtmp://`),
//! SRT (`srt://`) and writing a playable `.flv` file (`file:/path/out.flv`),
//! which is how the streaming path is tested without a server.

use crate::frame::Frame;
use crate::{Error, Result};
use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Instant;

/// Where the stream goes and how it is encoded.
#[derive(Clone, Debug)]
pub struct StreamOptions {
    /// `rtmp://host/app`, `srt://host:port` or `file:/path/out.flv`.
    pub url: String,
    /// Stream key, appended to `url` with a `/` unless empty.
    pub key: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub preset: String,
    pub ffmpeg: Option<String>,
}

impl StreamOptions {
    pub fn new(url: impl Into<String>, width: u32, height: u32, fps: u32) -> Self {
        StreamOptions {
            url: url.into(),
            key: String::new(),
            width,
            height,
            fps,
            bitrate_kbps: 4500,
            preset: "veryfast".into(),
            ffmpeg: None,
        }
    }

    /// The value handed to FFmpeg as the output URL.
    pub fn target(&self) -> String {
        if let Some(path) = self.url.strip_prefix("file:") {
            return path.to_string();
        }
        let url = self.url.trim_end_matches('/');
        if self.key.is_empty() {
            url.to_string()
        } else {
            format!("{url}/{}", self.key.trim_start_matches('/'))
        }
    }

    /// `true` when the target is a local file rather than a network endpoint.
    pub fn is_file(&self) -> bool {
        self.url.starts_with("file:")
    }
}

/// A running stream: push composited frames, then stop.
pub struct LiveStreamer {
    child: Child,
    stdin: Option<ChildStdin>,
    width: u32,
    height: u32,
    frames: u64,
    bytes: u64,
    target: String,
    started: Instant,
}

impl LiveStreamer {
    pub fn start(opts: &StreamOptions) -> Result<Self> {
        let target = opts.target();
        if opts.is_file() {
            if let Some(parent) = std::path::Path::new(&target).parent() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let ffmpeg = opts.ffmpeg.clone().unwrap_or_else(|| "ffmpeg".into());
        let size = format!("{}x{}", opts.width, opts.height);
        let rate = opts.fps.to_string();
        let bitrate = format!("{}k", opts.bitrate_kbps);
        let gop = (opts.fps * 2).to_string();
        let mut child = Command::new(&ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
                &size,
                "-framerate",
                &rate,
                "-i",
                "-",
                "-c:v",
                "libx264",
                "-preset",
                &opts.preset,
                "-tune",
                "zerolatency",
                "-b:v",
                &bitrate,
                "-maxrate",
                &bitrate,
                "-bufsize",
                &bitrate,
                "-pix_fmt",
                "yuv420p",
                "-g",
                &gop,
                "-f",
                "flv",
                &target,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Encode(format!("cannot start {ffmpeg}: {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Encode("ffmpeg has no stdin".into()))?;
        Ok(LiveStreamer {
            child,
            stdin: Some(stdin),
            width: opts.width,
            height: opts.height,
            frames: 0,
            bytes: 0,
            target,
            started: Instant::now(),
        })
    }

    pub fn push(&mut self, frame: &Frame) -> Result<()> {
        if frame.width != self.width || frame.height != self.height {
            return Err(Error::Encode(format!(
                "stream expects {}x{}, got {}x{}",
                self.width, self.height, frame.width, frame.height
            )));
        }
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| Error::Encode("stream already closed".into()))?;
        stdin.write_all(&frame.data)?;
        self.frames += 1;
        self.bytes += frame.data.len() as u64;
        Ok(())
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    pub fn elapsed_secs(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// Average bitrate actually pushed into the encoder, in kbps.
    pub fn kbps(&self) -> f64 {
        let secs = self.elapsed_secs().max(0.001);
        (self.bytes as f64 * 8.0) / 1000.0 / secs
    }

    pub fn stop(mut self) -> Result<u64> {
        self.stdin.take();
        let status = self.child.wait()?;
        if !status.success() {
            let mut msg = String::new();
            if let Some(mut err) = self.child.stderr.take() {
                use std::io::Read;
                let _ = err.read_to_string(&mut msg);
            }
            return Err(Error::Encode(format!(
                "ffmpeg exited with {status}: {}",
                msg.trim()
            )));
        }
        Ok(self.frames)
    }
}

impl Drop for LiveStreamer {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_joins_url_and_key() {
        let mut o = StreamOptions::new("rtmp://live.example.com/app", 640, 360, 30);
        assert_eq!(o.target(), "rtmp://live.example.com/app");
        o.key = "abc-123".into();
        assert_eq!(o.target(), "rtmp://live.example.com/app/abc-123");
        o.key = "/abc".into();
        assert_eq!(o.target(), "rtmp://live.example.com/app/abc");
    }

    #[test]
    fn file_targets_are_local() {
        let o = StreamOptions::new("file:/tmp/x.flv", 320, 180, 10);
        assert!(o.is_file());
        assert_eq!(o.target(), "/tmp/x.flv");
        assert!(!StreamOptions::new("rtmp://h/a", 1, 1, 1).is_file());
    }

    #[test]
    fn streams_frames_to_a_file() {
        if std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_err()
        {
            return;
        }
        let path = std::env::temp_dir().join("rrs-stream-test.flv");
        let _ = std::fs::remove_file(&path);
        let mut opts = StreamOptions::new(format!("file:{}", path.display()), 64, 36, 10);
        opts.bitrate_kbps = 400;
        let mut s = LiveStreamer::start(&opts).expect("stream starts");
        for i in 0..10u8 {
            let mut f = Frame::new(64, 36);
            f.data.fill(i.wrapping_mul(20));
            s.push(&f).expect("frame pushed");
        }
        let frames = s.stop().expect("stream stops cleanly");
        assert_eq!(frames, 10);
        let len = std::fs::metadata(&path).expect("flv exists").len();
        assert!(len > 0, "flv is empty");
    }

    #[test]
    fn rejects_mismatched_frames() {
        let opts = StreamOptions::new("file:/tmp/rrs-never.flv", 32, 32, 10);
        if let Ok(mut s) = LiveStreamer::start(&opts) {
            assert!(s.push(&Frame::new(16, 16)).is_err());
        }
    }
}
