//! Screen, window and camera capture by decoding an FFmpeg capture stream.
//!
//! The engine only needs a `FrameProvider`; this module supplies one that runs
//! `ffmpeg -f x11grab` (screen), `-f v4l2` (camera) or `-f lavfi` (test
//! pattern) and decodes the raw RGBA stream on a reader thread. Keeping the
//! platform call in FFmpeg means the same provider works on every desktop
//! without linking X11, PipeWire, DXGI or AVFoundation.

use crate::frame::Frame;
use crate::source::FrameProvider;
use crate::{Error, Result};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// A capture device backed by an FFmpeg input.
pub struct FfmpegCapture {
    label: String,
    width: u32,
    height: u32,
    latest: Arc<Mutex<Option<Frame>>>,
    stop: Arc<AtomicBool>,
    child: Child,
    reader: Option<JoinHandle<()>>,
}

impl FfmpegCapture {
    fn spawn(label: String, width: u32, height: u32, input: Vec<String>) -> Result<Self> {
        let mut args = input;
        args.extend([
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "rgba".into(),
            "-".into(),
        ]);
        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error"])
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Platform(format!("cannot start ffmpeg capture: {e}")))?;

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Platform("ffmpeg capture has no stdout".into()))?;
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let frame_bytes = (width as usize) * (height as usize) * 4;
        let reader_latest = Arc::clone(&latest);
        let reader_stop = Arc::clone(&stop);
        let reader = std::thread::spawn(move || {
            let mut buf = vec![0u8; frame_bytes];
            while !reader_stop.load(Ordering::Relaxed) {
                match stdout.read_exact(&mut buf) {
                    Ok(()) => {
                        let frame = Frame {
                            width,
                            height,
                            data: buf.clone(),
                        };
                        if let Ok(mut slot) = reader_latest.lock() {
                            *slot = Some(frame);
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(FfmpegCapture {
            label,
            width,
            height,
            latest,
            stop,
            child,
            reader: Some(reader),
        })
    }

    /// A display grab. `display` is an X11 display such as `:0.0`.
    pub fn screen(display: &str, width: u32, height: u32, fps: u32) -> Result<Self> {
        let size = format!("{width}x{height}");
        let input = vec![
            "-video_size".to_string(),
            size,
            "-f".to_string(),
            "x11grab".to_string(),
            "-framerate".to_string(),
            fps.to_string(),
            "-i".to_string(),
            format!("{display}+0,0"),
        ];
        FfmpegCapture::spawn(format!("Screen {display}"), width, height, input)
    }

    /// A camera or capture card exposed as a V4L2 device.
    pub fn camera(device: &str, width: u32, height: u32, fps: u32) -> Result<Self> {
        let size = format!("{width}x{height}");
        let input = vec![
            "-video_size".to_string(),
            size,
            "-f".to_string(),
            "v4l2".to_string(),
            "-framerate".to_string(),
            fps.to_string(),
            "-i".to_string(),
            device.to_string(),
        ];
        FfmpegCapture::spawn(format!("Camera {device}"), width, height, input)
    }

    /// A synthetic source. Used by tests and as a stand-in on machines with no
    /// display server, so a capture source is never a black hole.
    pub fn lavfi(width: u32, height: u32, fps: u32) -> Result<Self> {
        let input = vec![
            "-f".to_string(),
            "lavfi".to_string(),
            "-i".to_string(),
            format!("testsrc=size={width}x{height}:rate={fps}"),
        ];
        FfmpegCapture::spawn("Test Pattern (FFmpeg)".into(), width, height, input)
    }
}

impl FrameProvider for FfmpegCapture {
    fn label(&self) -> String {
        self.label.clone()
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn latest(&mut self, _t: f64) -> Option<Frame> {
        self.latest.lock().ok()?.clone()
    }
}

impl Drop for FfmpegCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Devices that can be offered in the "Add Source" dialog.
pub fn camera_devices() -> Vec<String> {
    let mut out = Vec::new();
    for n in 0..8 {
        let path = format!("/dev/video{n}");
        if std::path::Path::new(&path).exists() {
            out.push(path);
        }
    }
    out
}

/// The X11 display a screen grab would use, if any.
pub fn display_name() -> Option<String> {
    std::env::var("DISPLAY").ok().filter(|d| !d.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[test]
    fn lavfi_capture_delivers_frames() {
        if !ffmpeg_available() {
            return;
        }
        let mut cap = FfmpegCapture::lavfi(64, 36, 15).expect("capture starts");
        assert_eq!(cap.size(), (64, 36));
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut frame = None;
        while Instant::now() < deadline {
            frame = cap.latest(0.0);
            if frame.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let frame = frame.expect("a frame arrived");
        assert_eq!(frame.width, 64);
        assert_eq!(frame.height, 36);
        assert!(frame.data.iter().any(|b| *b > 8), "frame is not black");
    }

    #[test]
    fn display_detection_is_optional() {
        let _ = display_name();
    }
}
