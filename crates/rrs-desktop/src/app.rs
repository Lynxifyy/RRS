//! RRS Studio state, menus and window layout.
//!
//! The arrangement is the one OBS ships with: a menu bar, a full-height dock
//! column on the left holding Scenes above Sources, a bottom row holding the
//! Audio Mixer, Scene Transitions and Controls, the canvas in the middle and a
//! status bar with CPU, frame rate, dropped frames, bitrate and timers.

use crate::{dialogs, docks, theme};
use eframe::egui::{self, RichText};
use rrs_core::audio::{AudioBuffer, AudioFormat, AudioInput, AudioSourceState, Mixer};
use rrs_core::compositor::Compositor;
use rrs_core::config::{Canvas, Profile, SceneCollection};
use rrs_core::frame::Frame;
use rrs_core::pipeline::{LiveRecorder, LiveStats, RecordOptions, StreamSession};
use rrs_core::scene::{Align, Bounds, Scene, SceneItem, Transform};
use rrs_core::source::{Source, SourceKind};
use rrs_core::stream::StreamOptions;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PreviewScale {
    Fit,
    Canvas,
    Output,
    Manual,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Stream,
    Output,
    Audio,
    Video,
    Hotkeys,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SourceType {
    Color,
    Gradient,
    Image,
    Text,
    Scene,
    ScreenCapture,
    Camera,
    TestPattern,
    Audio,
}

/// Which thing a rename dialog is editing.
#[derive(Clone, PartialEq, Eq)]
pub enum RenameTarget {
    Scene(usize),
    Source(String),
}

#[derive(Default)]
pub struct Dialogs {
    pub settings: bool,
    pub settings_tab: SettingsTab,
    pub properties: bool,
    pub filters: bool,
    pub adv_audio: bool,
    pub about: bool,
    pub rename: Option<RenameTarget>,
    pub rename_text: String,
    pub stream_key_visible: bool,
}

pub struct TransitionRun {
    pub from: String,
    pub to: String,
    pub started: Instant,
    pub duration: Duration,
}

pub struct Studio {
    pub coll: SceneCollection,
    pub profile: Profile,
    pub compositor: Compositor,
    /// Scene selected in the Scenes dock (the preview in studio mode).
    pub editing: usize,
    /// Scene on program, i.e. what is being recorded or streamed.
    pub live: String,
    pub item_id: Option<String>,
    pub studio_mode: bool,
    pub transition_run: Option<TransitionRun>,
    pub transition_index: usize,
    pub preview_tex: Option<egui::TextureHandle>,
    pub program_tex: Option<egui::TextureHandle>,
    pub last_preview: Option<Frame>,
    pub last_program: Option<Frame>,
    pub recorder: Option<LiveRecorder>,
    pub streamer: Option<StreamSession>,
    pub mixer: Mixer,
    pub tone: bool,
    pub tone_phase: f32,
    pub meters: Vec<(String, f32)>,
    pub started: Instant,
    pub status: String,
    pub status_at: Instant,
    pub stats: LiveStats,
    pub render_ms: f32,
    pub ui_frames: u64,
    pub ui_fps_window: Vec<Instant>,
    pub ui_fps: f32,
    pub collection_path: PathBuf,
    pub profile_path: PathBuf,
    pub undo: Vec<SceneCollection>,
    pub redo: Vec<SceneCollection>,
    pub dialogs: Dialogs,
    pub show_status_bar: bool,
    pub show_source_toolbar: bool,
    pub lock_preview: bool,
    pub scale: PreviewScale,
    pub zoom: f32,
    pub grid_mode: bool,
    pub scenes_split: f32,
    pub preview_rect: Option<egui::Rect>,
}

impl Studio {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let coll = load_collection();
        let profile = load_profile(&coll);
        let mut compositor = Compositor::new(coll.canvas.width, coll.canvas.height);
        rrs_core::demo::register_fallback_providers(&mut compositor, &coll);
        let editing = coll
            .scenes
            .iter()
            .position(|s| s.name == coll.active_scene)
            .unwrap_or(0);
        let live = coll
            .scenes
            .get(editing)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let mixer = Mixer::new(AudioFormat::new(
            profile.audio.sample_rate,
            profile.audio.channels,
        ));
        Studio {
            coll,
            profile,
            compositor,
            editing,
            live,
            item_id: None,
            studio_mode: false,
            transition_run: None,
            transition_index: 0,
            preview_tex: None,
            program_tex: None,
            last_preview: None,
            last_program: None,
            recorder: None,
            streamer: None,
            mixer,
            tone: true,
            tone_phase: 0.0,
            meters: Vec::new(),
            started: Instant::now(),
            status: "Ready".into(),
            status_at: Instant::now(),
            stats: LiveStats::default(),
            render_ms: 0.0,
            ui_frames: 0,
            ui_fps_window: Vec::new(),
            ui_fps: 0.0,
            collection_path: PathBuf::from("collection.json"),
            profile_path: PathBuf::from("profile.json"),
            undo: Vec::new(),
            redo: Vec::new(),
            dialogs: Dialogs::default(),
            show_status_bar: true,
            show_source_toolbar: true,
            lock_preview: false,
            scale: PreviewScale::Fit,
            zoom: 1.0,
            grid_mode: false,
            scenes_split: 0.55,
            preview_rect: None,
        }
    }

    // ----- queries -------------------------------------------------------

    pub fn scene(&self) -> Option<&Scene> {
        self.coll.scenes.get(self.editing)
    }

    pub fn scene_name(&self) -> String {
        self.scene().map(|s| s.name.clone()).unwrap_or_default()
    }

    pub fn selected_item(&self) -> Option<&SceneItem> {
        let id = self.item_id.as_ref()?;
        self.scene()?.item(id)
    }

    pub fn selected_source(&self) -> Option<&Source> {
        let item = self.selected_item()?;
        self.coll.source(&item.source)
    }

    pub fn transition_name(&self) -> String {
        self.coll
            .transitions
            .get(self.transition_index)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Cut".into())
    }

    pub fn transition_ms(&self) -> u32 {
        self.coll
            .transitions
            .get(self.transition_index)
            .map(|t| t.duration_ms)
            .unwrap_or(0)
    }

    pub fn say(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_at = Instant::now();
    }

    // ----- history -------------------------------------------------------

    pub fn snapshot(&mut self) {
        self.undo.push(self.coll.clone());
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.coll, prev));
            self.clamp_selection();
            self.compositor.invalidate();
            self.say("Undo");
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.coll, next));
            self.clamp_selection();
            self.compositor.invalidate();
            self.say("Redo");
        }
    }

    fn clamp_selection(&mut self) {
        if self.editing >= self.coll.scenes.len() {
            self.editing = self.coll.scenes.len().saturating_sub(1);
        }
        let valid = self
            .item_id
            .as_ref()
            .map(|id| self.scene().map(|s| s.item(id).is_some()).unwrap_or(false))
            .unwrap_or(false);
        if !valid {
            self.item_id = None;
        }
        if self.coll.scene(&self.live).is_none() {
            self.live = self.scene_name();
        }
    }

    // ----- scenes --------------------------------------------------------

    pub fn select_scene(&mut self, index: usize) {
        if index >= self.coll.scenes.len() {
            return;
        }
        self.editing = index;
        let name = self.coll.scenes[index].name.clone();
        self.coll.active_scene = name.clone();
        self.item_id = None;
        if !self.studio_mode {
            self.start_transition_to(&name);
        }
    }

    /// Blend program from its current scene to `to`, then make it live.
    pub fn start_transition_to(&mut self, to: &str) {
        let from = self.live.clone();
        if from == to {
            return;
        }
        let ms = self.transition_ms();
        if ms == 0 {
            self.live = to.to_string();
            self.transition_run = None;
        } else {
            self.transition_run = Some(TransitionRun {
                from,
                to: to.to_string(),
                started: Instant::now(),
                duration: Duration::from_millis(ms as u64),
            });
        }
        if let Some(rec) = &self.recorder {
            rec.set_scene(to);
        }
        if let Some(stream) = &self.streamer {
            stream.set_scene(to);
        }
    }

    /// The Transition button: push preview to program (studio mode).
    pub fn take_transition(&mut self) {
        let to = self.scene_name();
        self.start_transition_to(&to);
    }

    pub fn add_scene(&mut self) {
        self.snapshot();
        let n = self.coll.scenes.len() + 1;
        let mut scene = Scene::new(format!("Scene {n}"));
        scene.transition = Some(self.transition_name());
        self.coll.add_scene(scene);
        self.select_scene(self.coll.scenes.len() - 1);
        self.say(format!("Added Scene {n}"));
    }

    pub fn duplicate_scene(&mut self) {
        let Some(scene) = self.scene().cloned() else {
            return;
        };
        self.snapshot();
        let mut copy = scene.clone();
        copy.name = format!("{} copy", scene.name);
        for item in &mut copy.items {
            item.id = format!("{}-{}", item.id, self.coll.scenes.len());
        }
        self.coll.add_scene(copy);
        self.select_scene(self.coll.scenes.len() - 1);
        self.say("Duplicated scene");
    }

    pub fn remove_scene(&mut self) {
        if self.coll.scenes.len() <= 1 {
            self.say("A collection needs at least one scene");
            return;
        }
        self.snapshot();
        let name = self.scene_name();
        self.coll.scenes.remove(self.editing);
        if self.live == name {
            self.live = self.coll.scenes[self.editing.min(self.coll.scenes.len() - 1)]
                .name
                .clone();
        }
        self.editing = self.editing.min(self.coll.scenes.len() - 1);
        self.item_id = None;
        self.say(format!("Removed scene {name}"));
    }

    pub fn move_scene(&mut self, delta: i32) {
        let to = self.editing as i32 + delta;
        if to < 0 || to as usize >= self.coll.scenes.len() {
            return;
        }
        self.snapshot();
        self.coll.scenes.swap(self.editing, to as usize);
        self.editing = to as usize;
    }

    // ----- sources -------------------------------------------------------

    pub fn add_source(&mut self, kind: SourceType) {
        if self.coll.scenes.is_empty() {
            self.say("Add a scene before adding a source");
            return;
        }
        self.snapshot();
        let n = self.coll.sources.len() + 1;
        let (source, size) = build_source(kind, n, &self.coll);
        let name = source.name.clone();
        let id = source.id.clone();
        self.coll.add_source(source);
        let scene_name = self.scene_name();
        let (cw, ch) = (self.coll.canvas.width as f32, self.coll.canvas.height as f32);
        let (w, h) = (size.0 as f32, size.1 as f32);
        if let Some(scene) = self.coll.scene_mut(&scene_name) {
            let mut transform = Transform::at((cw - w) * 0.5, (ch - h) * 0.5);
            if w > cw || h > ch {
                let s = (cw / w).min(ch / h);
                transform.scale = rrs_core::math::Vec2::new(s, s);
                transform.pos =
                    rrs_core::math::Vec2::new((cw - w * s) * 0.5, (ch - h * s) * 0.5);
            }
            let mut item =
                SceneItem::new(format!("{id}-item"), &id, Transform::default())
                    .with_name(name.clone());
            item.transform = transform;
            scene.add(item);
            self.item_id = Some(format!("{id}-item"));
        }
        self.compositor.invalidate();
        self.say(format!("Added source {name}"));
    }

    pub fn remove_item(&mut self) {
        let Some(id) = self.item_id.clone() else {
            return;
        };
        self.snapshot();
        if let Some(scene) = self.coll.scenes.get_mut(self.editing) {
            scene.remove(&id);
        }
        self.item_id = None;
        self.compositor.invalidate();
        self.say("Removed source");
    }

    pub fn move_item(&mut self, delta: i32) {
        let Some(id) = self.item_id.clone() else {
            return;
        };
        self.snapshot();
        if let Some(scene) = self.coll.scenes.get_mut(self.editing) {
            scene.reorder(&id, delta);
        }
        self.compositor.invalidate();
    }

    pub fn toggle_visible(&mut self, id: &str) {
        if let Some(scene) = self.coll.scenes.get_mut(self.editing) {
            if let Some(item) = scene.item_mut(id) {
                item.visible = !item.visible;
            }
        }
        self.compositor.invalidate();
    }

    pub fn toggle_locked(&mut self, id: &str) {
        if let Some(scene) = self.coll.scenes.get_mut(self.editing) {
            if let Some(item) = scene.item_mut(id) {
                item.locked = !item.locked;
            }
        }
    }

    pub fn with_item<F: FnOnce(&mut SceneItem)>(&mut self, f: F) {
        let Some(id) = self.item_id.clone() else {
            return;
        };
        if let Some(scene) = self.coll.scenes.get_mut(self.editing) {
            if let Some(item) = scene.item_mut(&id) {
                f(item);
            }
        }
        self.compositor.invalidate();
    }

    pub fn transform_op(&mut self, op: TransformOp) {
        self.snapshot();
        let canvas = self.coll.canvas;
        self.with_item(|item| {
            let t = &mut item.transform;
            match op {
                TransformOp::Rotate(deg) => t.rotation = (t.rotation + deg).rem_euclid(360.0),
                TransformOp::FlipH => t.scale.x = -t.scale.x,
                TransformOp::FlipV => t.scale.y = -t.scale.y,
                TransformOp::Reset => *t = Transform::default(),
                TransformOp::Fit => t.bounds = Bounds::Fit,
                TransformOp::Stretch => t.bounds = Bounds::Stretch,
                TransformOp::Center => {
                    t.bounds = Bounds::None;
                    t.align = Align::Center;
                    t.pos = rrs_core::math::Vec2::new(
                        canvas.width as f32 / 2.0,
                        canvas.height as f32 / 2.0,
                    );
                }
            }
        });
    }

    // ----- outputs -------------------------------------------------------

    pub fn start_recording(&mut self) {
        if self.recorder.is_some() {
            return;
        }
        let out_dir = self.profile.output.directory.clone();
        let _ = std::fs::create_dir_all(&out_dir);
        let name = self.profile.output.filename_for_now("mp4");
        let out = out_dir.join(name);
        let opts = RecordOptions {
            video: self.profile.output.video_settings(self.coll.canvas),
            output: out.clone(),
            encoder: self.profile.output.encoder,
            container: rrs_core::pipeline::Container::Mp4,
            ffmpeg: self.profile.output.ffmpeg.clone(),
        };
        match LiveRecorder::start(self.coll.clone(), self.live.clone(), opts) {
            Ok(rec) => {
                self.recorder = Some(rec);
                self.say(format!("Recording to {}", out.display()));
            }
            Err(e) => self.say(format!("Cannot record: {e}")),
        }
    }

    pub fn stop_recording(&mut self) {
        if let Some(rec) = self.recorder.take() {
            match rec.stop() {
                Ok(report) => self.say(format!(
                    "Recording saved to {}",
                    report
                        .path
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "disk".into())
                )),
                Err(e) => self.say(format!("Recording failed: {e}")),
            }
        }
    }

    pub fn start_streaming(&mut self) {
        if self.streamer.is_some() {
            return;
        }
        let mut opts = StreamOptions::new(
            self.profile.output.stream_url.clone(),
            self.coll.canvas.width,
            self.coll.canvas.height,
            self.coll.canvas.fps,
        );
        opts.key = self.profile.output.stream_key.clone();
        opts.bitrate_kbps = self.profile.output.bitrate_kbps;
        opts.preset = self.profile.output.preset.clone();
        opts.ffmpeg = self.profile.output.ffmpeg.clone();
        match StreamSession::start(self.coll.clone(), self.live.clone(), opts) {
            Ok(session) => {
                self.streamer = Some(session);
                self.say("Streaming");
            }
            Err(e) => self.say(format!("Cannot stream: {e}")),
        }
    }

    pub fn stop_streaming(&mut self) {
        if let Some(session) = self.streamer.take() {
            match session.stop() {
                Ok(frames) => self.say(format!("Stream stopped after {frames} frames")),
                Err(e) => self.say(format!("Stream failed: {e}")),
            }
        }
    }

    // ----- clock ---------------------------------------------------------

    pub fn tick(&mut self, ctx: &egui::Context) {
        let t = self.started.elapsed().as_secs_f64();
        let width = (self.preview_rect.map(|r| r.width()).unwrap_or(960.0) as u32).clamp(160, 1920);

        if let Some(run) = &self.transition_run {
            if run.started.elapsed() >= run.duration {
                self.live = run.to.clone();
                self.transition_run = None;
            }
        }

        let preview_scene = if self.studio_mode {
            self.scene_name()
        } else {
            self.live.clone()
        };
        let started = Instant::now();
        let frame = self
            .compositor
            .render_preview(&self.coll, &preview_scene, t, width)
            .ok();
        self.render_ms = started.elapsed().as_secs_f32() * 1000.0;
        if let Some(frame) = &frame {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.data,
            );
            match &mut self.preview_tex {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.preview_tex =
                        Some(ctx.load_texture("preview", image, egui::TextureOptions::LINEAR))
                }
            }
            self.last_preview = Some(frame.clone());
        }

        let program = self.program_frame(t, width);
        if let Some(program) = &program {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [program.width as usize, program.height as usize],
                &program.data,
            );
            match &mut self.program_tex {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.program_tex =
                        Some(ctx.load_texture("program", image, egui::TextureOptions::LINEAR))
                }
            }
            self.last_program = Some(program.clone());
        }

        self.pump_audio();

        self.ui_frames += 1;
        let now = Instant::now();
        self.ui_fps_window.push(now);
        while self
            .ui_fps_window
            .first()
            .map(|t| now.duration_since(*t) > Duration::from_secs(2))
            .unwrap_or(false)
        {
            self.ui_fps_window.remove(0);
        }
        if let Some(first) = self.ui_fps_window.first() {
            let secs = now.duration_since(*first).as_secs_f32().max(0.001);
            self.ui_fps = self.ui_fps_window.len() as f32 / secs;
        }
        self.stats = self
            .recorder
            .as_ref()
            .map(|r| r.stats())
            .or_else(|| self.streamer.as_ref().map(|s| s.stats()))
            .unwrap_or_default();

        ctx.request_repaint_after(Duration::from_millis(16));
    }

    fn program_frame(&mut self, t: f64, width: u32) -> Option<Frame> {
        match &self.transition_run {
            None => {
                if self.studio_mode {
                    self.compositor
                        .render_preview(&self.coll, &self.live.clone(), t, width)
                        .ok()
                } else {
                    self.last_preview.clone()
                }
            }
            Some(run) => {
                let p = (run.started.elapsed().as_secs_f32()
                    / run.duration.as_secs_f32().max(0.001))
                .clamp(0.0, 1.0);
                let from = self
                    .compositor
                    .render_preview(&self.coll, &run.from, t, width)
                    .ok();
                let to = self
                    .compositor
                    .render_preview(&self.coll, &run.to, t, width)
                    .ok();
                match (from, to) {
                    (Some(a), Some(b)) => {
                        let tr = self
                            .coll
                            .transitions
                            .iter()
                            .find(|tr| tr.name == self.transition_name())
                            .cloned()
                            .unwrap_or_else(|| rrs_core::transition::Transition::fade(400));
                        Some(rrs_core::transition::blend(&a, &b, &tr, p))
                    }
                    (_, Some(b)) => Some(b),
                    (a, _) => a,
                }
            }
        }
    }

    fn pump_audio(&mut self) {
        if !self.tone {
            self.meters.clear();
            return;
        }
        let format = AudioFormat::new(self.profile.audio.sample_rate, 2);
        let frames = (format.sample_rate as f64 / 30.0) as usize;
        let mut buffer = AudioBuffer::silence(format, frames);
        for f in 0..frames {
            let v = (self.tone_phase
                + f as f32 / format.sample_rate as f32 * 440.0 * std::f32::consts::TAU)
                .sin()
                * 0.18;
            for c in 0..2 {
                buffer.samples[f * 2 + c] = v;
            }
        }
        self.tone_phase = (self.tone_phase
            + frames as f32 / format.sample_rate as f32 * 440.0 * std::f32::consts::TAU)
            % std::f32::consts::TAU;
        let ids: Vec<String> = self
            .coll
            .sources
            .iter()
            .filter(|s| s.is_audio())
            .map(|s| s.id.clone())
            .collect();
        let inputs: Vec<AudioInput> = ids
            .iter()
            .map(|id| {
                let src = self.coll.source(id);
                AudioInput {
                    id,
                    buffer: &buffer,
                    state: AudioSourceState {
                        volume_db: src.map(|s| s.volume_db).unwrap_or(0.0),
                        muted: src.map(|s| s.muted).unwrap_or(false),
                        pan: src.map(|s| s.pan).unwrap_or(0.0),
                        sync_offset_ms: 0,
                    },
                    filters: src.map(|s| s.audio_filters.as_slice()).unwrap_or(&[]),
                }
            })
            .collect();
        let _ = self.mixer.mix(&inputs);
        self.meters = ids
            .iter()
            .map(|id| {
                let level = self
                    .mixer
                    .meter(id)
                    .map(|m| m.peak[0].max(m.peak[1]))
                    .unwrap_or(0.0);
                (id.clone(), level)
            })
            .collect();
    }

    // ----- files ---------------------------------------------------------

    pub fn save(&mut self) {
        match self.coll.save(&self.collection_path) {
            Ok(()) => self.say(format!("Saved {}", self.collection_path.display())),
            Err(e) => self.say(format!("Save failed: {e}")),
        }
        if let Err(e) = self.profile.save(&self.profile_path) {
            self.say(format!("Profile save failed: {e}"));
        }
    }

    pub fn set_canvas(&mut self, canvas: Canvas) {
        self.coll.canvas = canvas;
        self.compositor.resize(canvas.width, canvas.height);
        self.compositor.invalidate();
    }

    // ----- window --------------------------------------------------------

    fn update(&mut self, ctx: &egui::Context) {
        self.hotkeys(ctx);
        self.tick(ctx);
        self.menu_bar(ctx);
        if self.show_status_bar {
            self.status_bar(ctx);
        }
        self.left_column(ctx);
        self.bottom_row(ctx);
        self.central(ctx);
        dialogs::show(self, ctx);
    }

    fn hotkeys(&mut self, ctx: &egui::Context) {
        let cmd = ctx.input(|i| i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);
        if cmd && ctx.input(|i| i.key_pressed(egui::Key::R)) {
            if shift {
                if self.streamer.is_some() {
                    self.stop_streaming();
                } else {
                    self.start_streaming();
                }
            } else if self.recorder.is_some() {
                self.stop_recording();
            } else {
                self.start_recording();
            }
        }
        if cmd && ctx.input(|i| i.key_pressed(egui::Key::S)) {
            self.save();
        }
        if cmd && shift && ctx.input(|i| i.key_pressed(egui::Key::Z)) {
            self.redo();
        } else if cmd && ctx.input(|i| i.key_pressed(egui::Key::Z)) {
            self.undo();
        }
        if cmd && ctx.input(|i| i.key_pressed(egui::Key::M)) {
            self.studio_mode = !self.studio_mode;
        }
        if cmd && ctx.input(|i| i.key_pressed(egui::Key::T)) && self.studio_mode {
            self.take_transition();
        }
    }

    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu_bar")
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_BASE)
                    .inner_margin(egui::Margin::symmetric(6.0, 3.0)),
            )
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("Export Scene Collection…").clicked() {
                            self.save();
                            ui.close_menu();
                        }
                        if ui.button("Show Recordings").clicked() {
                            self.say(format!(
                                "Recordings live in {}",
                                self.profile.output.directory.display()
                            ));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Settings…").clicked() {
                            self.dialogs.settings = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Exit").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                    ui.menu_button("Edit", |ui| {
                        let can_undo = !self.undo.is_empty();
                        if ui.add_enabled(can_undo, egui::Button::new("Undo")).clicked() {
                            self.undo();
                            ui.close_menu();
                        }
                        let can_redo = !self.redo.is_empty();
                        if ui.add_enabled(can_redo, egui::Button::new("Redo")).clicked() {
                            self.redo();
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.checkbox(&mut self.lock_preview, "Lock Preview");
                        ui.menu_button("Preview Scaling", |ui| {
                            for (mode, label) in [
                                (PreviewScale::Fit, "Scale to Window"),
                                (PreviewScale::Canvas, "Canvas"),
                                (PreviewScale::Output, "Output"),
                                (PreviewScale::Manual, "Manual"),
                            ] {
                                if ui.radio(self.scale == mode, label).clicked() {
                                    self.scale = mode;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            if ui.button("Zoom In").clicked() {
                                self.zoom = (self.zoom * 1.25).min(4.0);
                                self.scale = PreviewScale::Manual;
                            }
                            if ui.button("Zoom Out").clicked() {
                                self.zoom = (self.zoom / 1.25).max(0.1);
                                self.scale = PreviewScale::Manual;
                            }
                            if ui.button("Reset Zoom").clicked() {
                                self.zoom = 1.0;
                                self.scale = PreviewScale::Fit;
                            }
                        });
                        ui.menu_button("Transform", |ui| {
                            let has = self.item_id.is_some();
                            if ui.add_enabled(has, egui::Button::new("Edit Transform…")).clicked() {
                                self.dialogs.properties = true;
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Reset Transform")).clicked() {
                                self.transform_op(TransformOp::Reset);
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Rotate 90° CW")).clicked() {
                                self.transform_op(TransformOp::Rotate(90.0));
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Rotate 90° CCW")).clicked() {
                                self.transform_op(TransformOp::Rotate(-90.0));
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Rotate 180°")).clicked() {
                                self.transform_op(TransformOp::Rotate(180.0));
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Flip Horizontal")).clicked() {
                                self.transform_op(TransformOp::FlipH);
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Flip Vertical")).clicked() {
                                self.transform_op(TransformOp::FlipV);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.add_enabled(has, egui::Button::new("Fit to screen")).clicked() {
                                self.transform_op(TransformOp::Fit);
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(has, egui::Button::new("Stretch to screen"))
                                .clicked()
                            {
                                self.transform_op(TransformOp::Stretch);
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(has, egui::Button::new("Center to screen"))
                                .clicked()
                            {
                                self.transform_op(TransformOp::Center);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Order", |ui| {
                            let has = self.item_id.is_some();
                            if ui.add_enabled(has, egui::Button::new("Move Up")).clicked() {
                                self.move_item(1);
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Move Down")).clicked() {
                                self.move_item(-1);
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Move to Top")).clicked() {
                                self.move_item(99);
                                ui.close_menu();
                            }
                            if ui.add_enabled(has, egui::Button::new("Move to Bottom")).clicked() {
                                self.move_item(-99);
                                ui.close_menu();
                            }
                        });
                        ui.separator();
                        if ui.button("Advanced Audio Properties").clicked() {
                            self.dialogs.adv_audio = true;
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("View", |ui| {
                        ui.checkbox(&mut self.show_source_toolbar, "Source Toolbar");
                        ui.checkbox(&mut self.show_status_bar, "Status Bar");
                        ui.checkbox(&mut self.grid_mode, "Scene Grid Mode");
                        if ui.button("Reset UI").clicked() {
                            self.reset_ui();
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Docks", |ui| {
                        if ui.button("Reset Docks").clicked() {
                            self.reset_ui();
                            ui.close_menu();
                        }
                        if ui.button("Lock Docks").clicked() {
                            self.say("Docks follow the OBS layout");
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Profile", |ui| {
                        ui.label(RichText::new(&self.profile.name).strong());
                        ui.separator();
                        if ui.button("Save Profile").clicked() {
                            self.save();
                            ui.close_menu();
                        }
                        if ui.button("Show Profile Folder").clicked() {
                            self.say(format!("Profile: {}", self.profile_path.display()));
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Scene Collection", |ui| {
                        ui.label(RichText::new(&self.coll.name).strong());
                        ui.separator();
                        if ui.button("Save Scene Collection").clicked() {
                            self.save();
                            ui.close_menu();
                        }
                        if ui.button("New Scene Collection").clicked() {
                            self.snapshot();
                            self.coll = rrs_core::demo::demo_collection();
                            self.editing = 0;
                            self.live = self.scene_name();
                            self.item_id = None;
                            self.compositor.invalidate();
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Tools", |ui| {
                        if ui.button("Stream Settings…").clicked() {
                            self.dialogs.settings = true;
                            self.dialogs.settings_tab = SettingsTab::Stream;
                            ui.close_menu();
                        }
                        if ui.button("Output Settings…").clicked() {
                            self.dialogs.settings = true;
                            self.dialogs.settings_tab = SettingsTab::Output;
                            ui.close_menu();
                        }
                        if ui.button("Capture Devices…").clicked() {
                            self.dialogs.settings = true;
                            self.dialogs.settings_tab = SettingsTab::Video;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Audio Mixer").clicked() {
                            self.dialogs.adv_audio = true;
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Help", |ui| {
                        if ui.button("About RRS").clicked() {
                            self.dialogs.about = true;
                            ui.close_menu();
                        }
                        if ui.button("Documentation").clicked() {
                            self.say("docs/ in the repository has the full manual");
                            ui.close_menu();
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} — {}", self.coll.name, self.profile.name))
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });
            });
    }

    fn reset_ui(&mut self) {
        self.show_status_bar = true;
        self.show_source_toolbar = true;
        self.scale = PreviewScale::Fit;
        self.zoom = 1.0;
        self.scenes_split = 0.55;
        self.say("UI reset to the default layout");
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(24.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_BASE)
                    .inner_margin(egui::Margin::symmetric(8.0, 3.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let rec = self.recorder.as_ref().map(|r| r.stats());
                    let stream = self.streamer.as_ref().map(|s| s.stats());
                    if let Some(rec) = &rec {
                        ui.label(
                            RichText::new(format!("● REC {}", clock(rec.elapsed_ms / 1000)))
                                .size(11.5)
                                .color(theme::RED),
                        );
                    }
                    if let Some(s) = &stream {
                        ui.label(
                            RichText::new(format!("● LIVE {}", clock(s.elapsed_ms / 1000)))
                                .size(11.5)
                                .color(theme::RED),
                        );
                    }
                    ui.label(
                        RichText::new(&self.status)
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::status_item(
                            ui,
                            "CPU",
                            &format!("{:.1}%", cpu_load()),
                            theme::TEXT_MUTED,
                        );
                        ui.separator();
                        theme::status_item(
                            ui,
                            "FPS",
                            &format!("{:.2} / {}", self.ui_fps, self.coll.canvas.fps),
                            theme::TEXT_MUTED,
                        );
                        ui.separator();
                        let dropped = self
                            .recorder
                            .as_ref()
                            .map(|r| r.stats().dropped)
                            .or_else(|| self.streamer.as_ref().map(|s| s.stats().dropped))
                            .unwrap_or(0);
                        let total = self.ui_frames.max(1);
                        theme::status_item(
                            ui,
                            "Dropped",
                            &format!("{dropped} ({:.1}%)", dropped as f32 * 100.0 / total as f32),
                            theme::TEXT_MUTED,
                        );
                        if let Some(s) = &stream {
                            ui.separator();
                            let kbps = if s.elapsed_ms > 0 {
                                s.bytes as f64 * 8.0 / s.elapsed_ms as f64
                            } else {
                                0.0
                            };
                            theme::status_item(ui, "", &format!("{kbps:.0} kbps"), theme::TEXT_MUTED);
                        }
                        if let Some(r) = &rec {
                            ui.separator();
                            theme::status_item(ui, "Rec", &clock(r.elapsed_ms / 1000), theme::TEXT_MUTED);
                        }
                        if let Some(s) = &stream {
                            ui.separator();
                            theme::status_item(
                                ui,
                                "Stream",
                                &clock(s.elapsed_ms / 1000),
                                theme::TEXT_MUTED,
                            );
                        }
                    });
                });
            });
    }

    fn left_column(&mut self, ctx: &egui::Context) {
        let width = (ctx.screen_rect().width() * 0.30).clamp(200.0, 300.0);
        egui::SidePanel::left("left_docks")
            .exact_width(width)
            .resizable(false)
            .frame(egui::Frame::none().fill(theme::BG_DOCK))
            .show(ctx, |ui| {
                let total = ui.available_height();
                let scenes_h = (total * self.scenes_split).clamp(120.0, total - 120.0);
                ui.allocate_ui(egui::vec2(ui.available_width(), scenes_h), |ui| {
                    docks::scenes(self, ui);
                });
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::drag());
                ui.painter().rect_filled(rect, 0.0, theme::BG_HEADER);
                if resp.dragged() {
                    self.scenes_split =
                        (self.scenes_split + resp.drag_delta().y / total).clamp(0.2, 0.8);
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(theme::BG_DOCK))
                    .show_inside(ui, |ui| docks::sources(self, ui));
            });
    }

    fn bottom_row(&mut self, ctx: &egui::Context) {
        let height = (ctx.screen_rect().height() * 0.225).clamp(150.0, 320.0);
        egui::TopBottomPanel::bottom("bottom_docks")
            .exact_height(height)
            .frame(egui::Frame::none().fill(theme::BG_DOCK))
            .show(ctx, |ui| {
                let w = ui.available_width();
                let top = ui.min_rect().min;
                let cols = [
                    (0.0, w * 0.58),
                    (w * 0.58, w * 0.18),
                    (w * 0.76, w * 0.24),
                ];
                for (i, (x, cw)) in cols.into_iter().enumerate() {
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(top.x + x, top.y),
                        egui::vec2(cw, height - 4.0),
                    );
                    let mut child = ui.child_ui(
                        rect,
                        egui::Layout::top_down(egui::Align::Min),
                        None,
                    );
                    match i {
                        0 => docks::mixer(self, &mut child),
                        1 => docks::transitions(self, &mut child),
                        _ => docks::controls(self, &mut child),
                    }
                }
            });
    }

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::BG_PREVIEW))
            .show(ctx, |ui| docks::preview(self, ui));
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        Studio::update(self, ctx);
    }
}

pub enum TransformOp {
    Rotate(f32),
    FlipH,
    FlipV,
    Reset,
    Fit,
    Stretch,
    Center,
}

fn clock(secs: u128) -> String {
    let s = secs % 60;
    let m = (secs / 60) % 60;
    let h = secs / 3600;
    format!("{h:02}:{m:02}:{s:02}")
}

fn cpu_load() -> f32 {
    let load = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse::<f32>().ok()))
        .unwrap_or(0.0);
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get() as f32)
        .unwrap_or(1.0);
    (load / cpus * 100.0).clamp(0.0, 100.0)
}

fn load_collection() -> SceneCollection {
    let path = PathBuf::from("collection.json");
    if let Ok(coll) = SceneCollection::load(&path) {
        return coll;
    }
    rrs_core::demo::demo_collection()
}

fn load_profile(coll: &SceneCollection) -> Profile {
    let path = PathBuf::from("profile.json");
    let mut profile = Profile::load(&path).unwrap_or_else(|_| rrs_core::demo::demo_profile());
    profile.canvas = coll.canvas;
    profile
}

fn build_source(kind: SourceType, n: usize, coll: &SceneCollection) -> (Source, (u32, u32)) {
    let (w, h) = (coll.canvas.width, coll.canvas.height);
    match kind {
        SourceType::Color => (
            Source::new(
                format!("color-{n}"),
                format!("Color Source {n}"),
                SourceKind::Color {
                    color: rrs_core::math::Color::rgb(60, 90, 180),
                },
            ),
            (w, h),
        ),
        SourceType::Gradient => (
            Source::new(
                format!("gradient-{n}"),
                format!("Gradient {n}"),
                SourceKind::Gradient {
                    from: rrs_core::math::Color::rgb(20, 24, 48),
                    to: rrs_core::math::Color::rgb(96, 32, 120),
                    angle: 45.0,
                    width: w,
                    height: h,
                },
            ),
            (w, h),
        ),
        SourceType::Image => (
            Source::new(
                format!("image-{n}"),
                format!("Image {n}"),
                SourceKind::Image {
                    path: PathBuf::new(),
                    width: None,
                    height: None,
                    mode: rrs_core::frame::ScaleMode::Bilinear,
                },
            ),
            (w / 2, h / 2),
        ),
        SourceType::Text => (
            Source::new(
                format!("text-{n}"),
                format!("Text {n}"),
                SourceKind::Text {
                    text: "RRS Studio".into(),
                    style: rrs_core::text::TextStyle::default(),
                    file: None,
                    dynamic: false,
                    width: None,
                    height: None,
                },
            ),
            (640, 120),
        ),
        SourceType::Scene => {
            let target = coll.scenes.first().map(|s| s.name.clone()).unwrap_or_default();
            (
                Source::new(
                    format!("scene-{n}"),
                    format!("Nested Scene {n}"),
                    SourceKind::Scene { scene: target },
                ),
                (w, h),
            )
        }
        SourceType::ScreenCapture => (
            Source::new(
                format!("screen-{n}"),
                format!("Screen Capture {n}"),
                SourceKind::Capture {
                    device: "screen".into(),
                    label: "Display".into(),
                },
            ),
            (w, h),
        ),
        SourceType::Camera => {
            let dev = rrs_core::capture::camera_devices()
                .into_iter()
                .next()
                .unwrap_or_else(|| "/dev/video0".into());
            (
                Source::new(
                    format!("camera-{n}"),
                    format!("Video Capture {n}"),
                    SourceKind::Capture {
                        device: dev.clone(),
                        label: dev,
                    },
                ),
                (1280, 720),
            )
        }
        SourceType::TestPattern => (
            Source::new(
                format!("pattern-{n}"),
                format!("Test Pattern {n}"),
                SourceKind::Capture {
                    device: "pattern".into(),
                    label: "Test Pattern".into(),
                },
            ),
            (1280, 720),
        ),
        SourceType::Audio => (
            Source::new(
                format!("audio-{n}"),
                format!("Audio Input {n}"),
                SourceKind::Audio {
                    device: "default".into(),
                    label: "Default".into(),
                    monitor: false,
                },
            ),
            (0, 0),
        ),
    }
}
