//! Scene collections and profiles, stored as JSON.
//!
//! The shape follows OBS: a *scene collection* holds sources and scenes (the
//! layout), a *profile* holds canvas, output and audio settings. Both are plain
//! JSON so they can be versioned, diffed and hand-edited.

use crate::audio::AudioFilter;
use crate::config::serde_defaults::*;
use crate::encode::{EncoderKind, VideoSettings};
use crate::scene::Scene;
use crate::source::Source;
use crate::transition::{Transition, TransitionKind};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) mod serde_defaults {
    pub fn version() -> u32 {
        1
    }
    pub fn bitrate() -> u32 {
        6000
    }
    pub fn keyint() -> u32 {
        2
    }
    pub fn preset() -> String {
        "veryfast".into()
    }
    pub fn sample_rate() -> u32 {
        48_000
    }
    pub fn channels() -> u16 {
        2
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas {
            width: 1920,
            height: 1080,
            fps: 60,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SceneCollection {
    #[serde(default = "version")]
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub canvas: Canvas,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub transitions: Vec<Transition>,
    /// Scene shown when the collection is opened.
    #[serde(default)]
    pub active_scene: String,
}

impl SceneCollection {
    pub fn new(name: impl Into<String>) -> Self {
        SceneCollection {
            version: version(),
            name: name.into(),
            canvas: Canvas::default(),
            sources: Vec::new(),
            scenes: Vec::new(),
            transitions: vec![
                Transition::cut(),
                Transition::fade(300),
                Transition::new(
                    "Slide Left",
                    TransitionKind::Slide {
                        direction: crate::transition::Direction::Left,
                    },
                    400,
                ),
                Transition::new(
                    "Wipe Right",
                    TransitionKind::Wipe {
                        direction: crate::transition::Direction::Right,
                        softness: 0.06,
                    },
                    400,
                ),
            ],
            active_scene: String::new(),
        }
    }

    pub fn scene(&self, name: &str) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.name == name)
    }

    pub fn scene_mut(&mut self, name: &str) -> Option<&mut Scene> {
        self.scenes.iter_mut().find(|s| s.name == name)
    }

    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    pub fn source_mut(&mut self, id: &str) -> Option<&mut Source> {
        self.sources.iter_mut().find(|s| s.id == id)
    }

    pub fn add_source(&mut self, source: Source) {
        self.sources.push(source);
    }

    pub fn add_scene(&mut self, scene: Scene) {
        if self.active_scene.is_empty() {
            self.active_scene = scene.name.clone();
        }
        self.scenes.push(scene);
    }

    pub fn transition(&self, name: &str) -> Option<&Transition> {
        self.transitions.iter().find(|t| t.name == name)
    }

    /// Sources referenced by a scene but not defined, or scenes that are empty.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for scene in &self.scenes {
            if scene.items.is_empty() {
                problems.push(format!("scene {:?} has no items", scene.name));
            }
            for item in &scene.items {
                if self.source(&item.source).is_none() {
                    problems.push(format!(
                        "scene {:?} item {:?} references missing source {:?}",
                        scene.name, item.id, item.source
                    ));
                }
            }
            if let Some(t) = &scene.transition {
                if self.transition(t).is_none() {
                    problems.push(format!(
                        "scene {:?} uses unknown transition {t:?}",
                        scene.name
                    ));
                }
            }
        }
        for source in &self.sources {
            if let crate::source::SourceKind::Image { path, .. } = &source.kind {
                if !path.exists() {
                    problems.push(format!(
                        "source {:?} image {} does not exist",
                        source.name,
                        path.display()
                    ));
                }
            }
        }
        if self.scenes.is_empty() {
            problems.push("collection has no scenes".into());
        }
        problems
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(text: &str) -> Result<Self> {
        Ok(serde_json::from_str(text)?)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|e| Error::Config(format!("cannot read {}: {e}", path.as_ref().display())))?;
        Self::from_json(&text)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path.as_ref(), self.to_json()?)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    #[default]
    Mp4,
    Clip,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutputConfig {
    #[serde(default = "default_directory")]
    pub directory: PathBuf,
    #[serde(default = "default_filename")]
    pub filename: String,
    #[serde(default)]
    pub format: OutputFormat,
    #[serde(default)]
    pub encoder: EncoderKind,
    #[serde(default = "bitrate")]
    pub bitrate_kbps: u32,
    #[serde(default = "keyint")]
    pub keyint_secs: u32,
    #[serde(default = "preset")]
    pub preset: String,
    #[serde(default)]
    pub ffmpeg: Option<String>,
    /// RTMP/SRT ingest, e.g. `rtmp://live.twitch.tv/app`.
    #[serde(default = "default_stream_url")]
    pub stream_url: String,
    /// Stream key, appended to `stream_url`.
    #[serde(default)]
    pub stream_key: String,
}

fn default_stream_url() -> String {
    "rtmp://localhost/live".into()
}

fn default_directory() -> PathBuf {
    PathBuf::from("recordings")
}

fn default_filename() -> String {
    "RRS %Y-%m-%d %H-%M-%S".into()
}

impl Default for OutputConfig {
    fn default() -> Self {
        OutputConfig {
            directory: default_directory(),
            filename: default_filename(),
            format: OutputFormat::Mp4,
            encoder: EncoderKind::Ffmpeg,
            bitrate_kbps: bitrate(),
            keyint_secs: keyint(),
            preset: preset(),
            ffmpeg: None,
            stream_url: default_stream_url(),
            stream_key: String::new(),
        }
    }
}

impl OutputConfig {
    /// Expand `%Y %m %d %H %M %S` with the current local time (UTC).
    pub fn filename_for_now(&self, ext: &str) -> String {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let (y, mo, d, h, mi, s) = civil_from_unix(secs as i64);
        let name = self
            .filename
            .replace("%Y", &format!("{y:04}"))
            .replace("%m", &format!("{mo:02}"))
            .replace("%d", &format!("{d:02}"))
            .replace("%H", &format!("{h:02}"))
            .replace("%M", &format!("{mi:02}"))
            .replace("%S", &format!("{s:02}"));
        format!("{name}.{ext}")
    }

    pub fn video_settings(&self, canvas: Canvas) -> VideoSettings {
        VideoSettings {
            width: canvas.width,
            height: canvas.height,
            fps: canvas.fps,
            bitrate_kbps: self.bitrate_kbps,
            keyint_secs: self.keyint_secs,
            preset: self.preset.clone(),
            profile: "high".into(),
        }
    }
}

/// Howard Hinnant's `civil_from_days`, no chrono dependency.
fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioConfig {
    #[serde(default = "sample_rate")]
    pub sample_rate: u32,
    #[serde(default = "channels")]
    pub channels: u16,
    #[serde(default)]
    pub master_db: f32,
    #[serde(default = "yes")]
    pub limiter: bool,
    #[serde(default)]
    pub monitor_device: Option<String>,
    #[serde(default)]
    pub filters: Vec<AudioFilter>,
}

fn yes() -> bool {
    true
}

impl Default for AudioConfig {
    fn default() -> Self {
        AudioConfig {
            sample_rate: sample_rate(),
            channels: channels(),
            master_db: 0.0,
            limiter: true,
            monitor_device: None,
            filters: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub canvas: Canvas,
    #[serde(default)]
    pub output: OutputConfig,
    #[serde(default)]
    pub audio: AudioConfig,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: "Untitled".into(),
            canvas: Canvas::default(),
            output: OutputConfig::default(),
            audio: AudioConfig::default(),
        }
    }
}

impl Profile {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let text = std::fs::read_to_string(path.as_ref())?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path.as_ref(), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Where RRS keeps its configuration: `$RRS_CONFIG_DIR`, else
/// `$XDG_CONFIG_HOME/rrs`, else `~/.config/rrs`.
pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("RRS_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(dir).join("rrs");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("rrs");
    }
    PathBuf::from(".rrs")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn json_roundtrip_preserves_everything() {
        let coll = demo::demo_collection();
        let json = coll.to_json().unwrap();
        let back = SceneCollection::from_json(&json).unwrap();
        assert_eq!(back.name, coll.name);
        assert_eq!(back.sources.len(), coll.sources.len());
        assert_eq!(back.scenes.len(), coll.scenes.len());
        assert_eq!(back.canvas.width, coll.canvas.width);
        let json2 = back.to_json().unwrap();
        assert_eq!(json, json2);
    }

    #[test]
    fn demo_collection_validates() {
        let coll = demo::demo_collection();
        let problems = coll.validate();
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn missing_source_is_reported() {
        let mut coll = SceneCollection::new("x");
        let mut scene = Scene::new("S");
        scene.add(crate::scene::SceneItem::new(
            "i",
            "nope",
            crate::scene::Transform::default(),
        ));
        coll.add_scene(scene);
        let problems = coll.validate();
        assert!(problems.iter().any(|p| p.contains("missing source")));
    }

    #[test]
    fn filename_template_expands() {
        let cfg = OutputConfig::default();
        let name = cfg.filename_for_now("mp4");
        assert!(name.ends_with(".mp4"));
        assert!(!name.contains('%'), "{name}");
        assert_eq!(name.matches('-').count() >= 4, true);
    }

    #[test]
    fn civil_date_is_correct() {
        // 2024-02-29T12:34:56Z is a leap day, a good sanity check.
        let (y, m, d, h, mi, s) = civil_from_unix(1_709_210_096);
        assert_eq!((y, m, d), (2024, 2, 29));
        assert_eq!((h, mi, s), (12, 34, 56));
    }

    #[test]
    fn profile_roundtrip() {
        let p = Profile {
            name: "Test".into(),
            ..Default::default()
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: Profile = serde_json::from_str(&json).unwrap();
        assert_eq!(back.name, "Test");
        assert_eq!(back.output.bitrate_kbps, 6000);
        assert_eq!(back.audio.sample_rate, 48_000);
    }
}
