//! The recording pipeline: offline rendering and clocked live recording.

use crate::compositor::Compositor;
use crate::config::SceneCollection;
use crate::encode::{Encoder, EncoderKind, FfmpegEncoder, NullEncoder, VideoSettings};
use crate::frame::Frame;
use crate::mux::{inspect, Mp4Info, Mp4Writer};
use crate::source::write_clip;
use crate::stream::{LiveStreamer, StreamOptions};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    /// H.264 in an MP4 container written by [`crate::mux::Mp4Writer`].
    #[default]
    Mp4,
    /// Raw RGBA clip (`RRSR`), playable back as a Clip source.
    Clip,
    /// Encode nothing, just measure.
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordOptions {
    pub video: VideoSettings,
    pub output: PathBuf,
    #[serde(default)]
    pub encoder: EncoderKind,
    #[serde(default)]
    pub container: Container,
    #[serde(default)]
    pub ffmpeg: Option<String>,
}

impl RecordOptions {
    pub fn new(video: VideoSettings, output: impl Into<PathBuf>) -> Self {
        RecordOptions {
            video,
            output: output.into(),
            encoder: EncoderKind::Ffmpeg,
            container: Container::Mp4,
            ffmpeg: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RecordReport {
    pub frames: usize,
    pub duration_ms: u64,
    pub bytes: u64,
    pub path: Option<PathBuf>,
    pub render_ms: u128,
    pub encode_ms: u128,
    pub mux_ms: u128,
    pub dropped: u64,
    pub info: Option<Mp4Info>,
}

impl RecordReport {
    pub fn fps(&self) -> f32 {
        if self.duration_ms == 0 {
            return 0.0;
        }
        self.frames as f32 * 1000.0 / self.duration_ms as f32
    }

    pub fn bitrate_kbps(&self) -> f32 {
        if self.duration_ms == 0 {
            return 0.0;
        }
        self.bytes as f32 * 8.0 / (self.duration_ms as f32 / 1000.0) / 1000.0
    }
}

fn make_encoder(opts: &RecordOptions) -> Result<Box<dyn Encoder>> {
    match (opts.encoder, opts.container) {
        (_, Container::Clip) | (_, Container::None) | (EncoderKind::Null, _) => {
            Ok(Box::new(NullEncoder::new()))
        }
        (EncoderKind::Ffmpeg, Container::Mp4) => Ok(Box::new(FfmpegEncoder::new(
            opts.video.clone(),
            opts.ffmpeg.as_deref(),
        )?)),
    }
}

/// Render `seconds` of a scene as fast as possible and write the result.
pub fn render_offline(
    coll: &SceneCollection,
    scene: &str,
    seconds: f64,
    opts: &RecordOptions,
) -> Result<RecordReport> {
    opts.video.validate()?;
    if seconds <= 0.0 {
        return Err(Error::Config("duration must be positive".into()));
    }
    let mut compositor = Compositor::new(opts.video.width, opts.video.height);
    crate::demo::register_fallback_providers(&mut compositor, coll);
    let mut encoder = make_encoder(opts)?;
    let total = ((seconds * opts.video.fps as f64).round() as usize).max(1);
    let mut report = RecordReport::default();
    let mut clip_frames: Vec<Frame> = Vec::new();

    let start = Instant::now();
    for i in 0..total {
        let t = i as f64 / opts.video.fps as f64;
        let frame = compositor.render(coll, scene, t)?;
        match opts.container {
            Container::Clip => clip_frames.push(frame),
            _ => {
                let enc_start = Instant::now();
                encoder.push(&frame)?;
                report.encode_ms += enc_start.elapsed().as_millis();
            }
        }
    }
    report.frames = total;
    report.render_ms = start.elapsed().as_millis();
    report.duration_ms = (total as u64) * 1000 / opts.video.fps as u64;

    match opts.container {
        Container::Mp4 => {
            let mux_start = Instant::now();
            let units = encoder.finish()?;
            let mut writer = Mp4Writer::new(opts.video.width, opts.video.height, opts.video.fps);
            for unit in &units {
                writer.add_h264(unit)?;
            }
            let bytes = writer.finish()?;
            write_file(&opts.output, &bytes)?;
            report.mux_ms = mux_start.elapsed().as_millis();
            report.bytes = bytes.len() as u64;
            report.path = Some(opts.output.clone());
            report.info = inspect(&bytes).ok();
        }
        Container::Clip => {
            write_clip(&opts.output, &clip_frames)?;
            report.bytes = std::fs::metadata(&opts.output)
                .map(|m| m.len())
                .unwrap_or(0);
            report.path = Some(opts.output.clone());
        }
        Container::None => {
            encoder.finish()?;
        }
    }
    Ok(report)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Render a single frame to PNG.
pub fn render_png(coll: &SceneCollection, scene: &str, t: f64, out: &Path) -> Result<Frame> {
    let mut compositor = Compositor::new(coll.canvas.width, coll.canvas.height);
    crate::demo::register_fallback_providers(&mut compositor, coll);
    let frame = compositor.render(coll, scene, t)?;
    frame.save_png(out)?;
    Ok(frame)
}

#[derive(Clone, Debug, Default)]
pub struct LiveStats {
    pub frames: u64,
    pub dropped: u64,
    pub elapsed_ms: u128,
    pub bytes: u64,
    pub last_render_ms: u128,
    pub running: bool,
}

impl LiveStats {
    pub fn fps(&self) -> f32 {
        if self.elapsed_ms == 0 {
            return 0.0;
        }
        self.frames as f32 * 1000.0 / self.elapsed_ms as f32
    }
}

/// Real-time recorder for the desktop studio and the CLI's `record` command.
pub struct LiveRecorder {
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<LiveStats>>,
    scene: std::sync::Arc<std::sync::Mutex<String>>,
    handle: Option<std::thread::JoinHandle<Result<RecordReport>>>,
    output: PathBuf,
}

impl LiveRecorder {
    pub fn start(
        coll: SceneCollection,
        scene: String,
        opts: RecordOptions,
    ) -> Result<LiveRecorder> {
        opts.video.validate()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(Mutex::new(LiveStats {
            running: true,
            ..Default::default()
        }));
        let stop_flag = stop.clone();
        let stats_handle = stats.clone();
        let scene = std::sync::Arc::new(std::sync::Mutex::new(scene));
        let scene_handle = scene.clone();
        let output = opts.output.clone();
        let handle = std::thread::spawn(move || {
            let mut compositor = Compositor::new(opts.video.width, opts.video.height);
            crate::demo::register_fallback_providers(&mut compositor, &coll);
            let mut encoder = make_encoder(&opts)?;
            let frame_time = Duration::from_secs_f64(1.0 / opts.video.fps as f64);
            let fps = opts.video.fps.max(1) as f64;
            let start = Instant::now();
            let mut next = start;
            let mut frames = 0usize;
            let mut written = 0u64;
            let mut dropped = 0u64;
            loop {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let now = Instant::now();
                if now < next {
                    std::thread::sleep(next - now);
                }
                let t = start.elapsed().as_secs_f64();
                let render_start = Instant::now();
                let current = scene_handle
                    .lock()
                    .map(|s| s.clone())
                    .unwrap_or_default();
                let frame = compositor.render(&coll, &current, t)?;
                let render_ms = render_start.elapsed().as_millis();
                // The pipe has no timestamps, so keep the output real-time by
                // repeating the newest frame into every slot that has elapsed.
                let due = (start.elapsed().as_secs_f64() * fps).floor() as u64;
                let need = due.saturating_sub(written).clamp(1, 4);
                for _ in 0..need {
                    encoder.push(&frame)?;
                    frames += 1;
                    written += 1;
                }
                if render_ms as u64 > frame_time.as_millis() as u64 {
                    dropped += 1;
                }
                if let Ok(mut s) = stats_handle.lock() {
                    s.frames = frames as u64;
                    s.dropped = dropped;
                    s.elapsed_ms = start.elapsed().as_millis();
                    s.last_render_ms = render_ms;
                }
                next += frame_time;
                if Instant::now() > next + frame_time {
                    next = Instant::now();
                }
            }
            let elapsed_ms = start.elapsed().as_millis() as u64;
            let units = encoder.finish()?;
            let mut report = RecordReport {
                frames,
                duration_ms: elapsed_ms,
                dropped,
                ..Default::default()
            };
            match opts.container {
                Container::Mp4 => {
                    let mut writer =
                        Mp4Writer::new(opts.video.width, opts.video.height, opts.video.fps);
                    for unit in &units {
                        writer.add_h264(unit)?;
                    }
                    let bytes = writer.finish()?;
                    write_file(&opts.output, &bytes)?;
                    report.bytes = bytes.len() as u64;
                    report.info = inspect(&bytes).ok();
                    report.path = Some(opts.output.clone());
                }
                Container::Clip | Container::None => {}
            }
            if let Ok(mut s) = stats_handle.lock() {
                s.running = false;
                s.bytes = report.bytes;
            }
            Ok(report)
        });
        Ok(LiveRecorder {
            stop,
            stats,
            scene,
            handle: Some(handle),
            output,
        })
    }

    /// Change the scene being recorded, as the studio does on a scene switch.
    pub fn set_scene(&self, name: impl Into<String>) {
        if let Ok(mut s) = self.scene.lock() {
            *s = name.into();
        }
    }

    pub fn stats(&self) -> LiveStats {
        self.stats.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn output(&self) -> &Path {
        &self.output
    }

    pub fn stop(mut self) -> Result<RecordReport> {
        self.stop.store(true, Ordering::Relaxed);
        match self.handle.take() {
            Some(h) => h
                .join()
                .map_err(|_| Error::Platform("recorder thread panicked".into()))?,
            None => Err(Error::Platform("recorder already stopped".into())),
        }
    }
}

/// Real-time stream: renders the collection on its own clock and pushes the
/// frames into FFmpeg. Same shape as [`LiveRecorder`] so the studio can treat
/// recording and streaming identically.
pub struct StreamSession {
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<LiveStats>>,
    scene: Arc<Mutex<String>>,
    handle: Option<std::thread::JoinHandle<Result<u64>>>,
}

impl StreamSession {
    pub fn start(coll: SceneCollection, scene: String, opts: StreamOptions) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(Mutex::new(LiveStats {
            running: true,
            ..Default::default()
        }));
        let scene = Arc::new(Mutex::new(scene));
        let stop_flag = stop.clone();
        let stats_handle = stats.clone();
        let scene_handle = scene.clone();
        let handle = std::thread::spawn(move || {
            let mut compositor = Compositor::new(opts.width, opts.height);
            crate::demo::register_fallback_providers(&mut compositor, &coll);
            let mut stream = LiveStreamer::start(&opts)?;
            let frame_time = Duration::from_secs_f64(1.0 / opts.fps.max(1) as f64);
            let fps = opts.fps.max(1) as f64;
            let start = Instant::now();
            let mut next = start;
            let mut frames = 0u64;
            let mut written = 0u64;
            let mut dropped = 0u64;
            loop {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let now = Instant::now();
                if now < next {
                    std::thread::sleep(next - now);
                }
                let t = start.elapsed().as_secs_f64();
                let current = scene_handle.lock().map(|s| s.clone()).unwrap_or_default();
                let render_start = Instant::now();
                let frame = compositor.render(&coll, &current, t)?;
                let render_ms = render_start.elapsed().as_millis();
                let due = (start.elapsed().as_secs_f64() * fps).floor() as u64;
                let need = due.saturating_sub(written).clamp(1, 4);
                for _ in 0..need {
                    stream.push(&frame)?;
                    frames += 1;
                    written += 1;
                }
                if render_ms as u64 > frame_time.as_millis() as u64 {
                    dropped += 1;
                }
                if let Ok(mut s) = stats_handle.lock() {
                    s.frames = frames;
                    s.dropped = dropped;
                    s.elapsed_ms = start.elapsed().as_millis();
                    s.last_render_ms = render_ms;
                    s.bytes = stream.bytes();
                }
                next += frame_time;
                if Instant::now() > next + frame_time {
                    next = Instant::now();
                }
            }
            if let Ok(mut s) = stats_handle.lock() {
                s.running = false;
            }
            stream.stop()
        });
        Ok(StreamSession {
            stop,
            stats,
            scene,
            handle: Some(handle),
        })
    }

    pub fn set_scene(&self, name: impl Into<String>) {
        if let Ok(mut s) = self.scene.lock() {
            *s = name.into();
        }
    }

    pub fn stats(&self) -> LiveStats {
        self.stats.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn stop(mut self) -> Result<u64> {
        self.stop.store(true, Ordering::Relaxed);
        match self.handle.take() {
            Some(h) => h
                .join()
                .map_err(|_| Error::Platform("stream thread panicked".into()))?,
            None => Err(Error::Platform("stream already stopped".into())),
        }
    }
}

impl Drop for StreamSession {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("rrs-pipeline-tests").join(name);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn offline_render_writes_mp4() {
        let coll = demo::demo_collection();
        let dir = temp_dir("mp4");
        let out = dir.join("out.mp4");
        let opts = RecordOptions::new(
            VideoSettings {
                width: 320,
                height: 180,
                fps: 15,
                bitrate_kbps: 800,
                ..Default::default()
            },
            &out,
        );
        let report = render_offline(&coll, "Main", 0.5, &opts).unwrap();
        assert!(report.frames >= 7);
        assert!(report.bytes > 1000);
        let info = report.info.expect("mp4 info");
        let video = info.video.expect("video track");
        assert_eq!((video.width, video.height), (320, 180));
        assert_eq!(video.timescale, 15);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn clip_container_roundtrips() {
        let coll = demo::demo_collection();
        let dir = temp_dir("clip");
        let out = dir.join("out.rrsr");
        let mut opts = RecordOptions::new(
            VideoSettings {
                width: 160,
                height: 90,
                fps: 10,
                ..Default::default()
            },
            &out,
        );
        opts.container = Container::Clip;
        let report = render_offline(&coll, "Main", 0.3, &opts).unwrap();
        assert!(report.bytes > 0);
        let frame = crate::source::clip_frame(&out, 0).unwrap();
        assert_eq!((frame.width, frame.height), (160, 90));
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn null_container_measures_without_output() {
        let coll = demo::demo_collection();
        let mut opts = RecordOptions::new(VideoSettings::default(), "/dev/null");
        opts.container = Container::None;
        opts.video.width = 128;
        opts.video.height = 72;
        opts.video.fps = 10;
        let report = render_offline(&coll, "Main", 0.2, &opts).unwrap();
        assert!(report.frames >= 2);
        assert!(report.path.is_none());
    }

    #[test]
    fn live_recorder_stops_and_reports() {
        let coll = demo::demo_collection();
        let dir = temp_dir("live");
        let out = dir.join("live.mp4");
        let opts = RecordOptions::new(
            VideoSettings {
                width: 160,
                height: 90,
                fps: 20,
                ..Default::default()
            },
            &out,
        );
        // Filters are irrelevant here and dominate the debug-build frame time.
        let mut coll = coll;
        for source in &mut coll.sources {
            source.filters.clear();
        }
        let rec = LiveRecorder::start(coll, "Main".into(), opts).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        let report = rec.stop().unwrap();
        assert!(report.frames >= 3, "frames {}", report.frames);
        assert!(out.exists());
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn render_png_writes_a_file() {
        let coll = demo::demo_collection();
        let dir = temp_dir("png");
        let out = dir.join("frame.png");
        let frame = render_png(&coll, "Main", 1.0, &out).unwrap();
        assert!(out.exists());
        assert_eq!(
            (frame.width, frame.height),
            (coll.canvas.width, coll.canvas.height)
        );
        let _ = std::fs::remove_file(&out);
    }
}
