//! Studio state: the collection, the compositor, the preview textures and the
//! recorder. All mutation goes through here so the UI stays thin.

use eframe::egui;
use rrs_core::audio::{AudioBuffer, AudioFormat, AudioInput, AudioSourceState, Mixer};
use rrs_core::compositor::Compositor;
use rrs_core::config::{Canvas, Profile, SceneCollection};
use rrs_core::frame::Frame;
use rrs_core::pipeline::{LiveRecorder, RecordOptions};
use rrs_core::scene::Scene;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct Studio {
    pub coll: SceneCollection,
    pub profile: Profile,
    pub compositor: Compositor,
    pub scene_index: usize,
    pub item_id: Option<String>,
    pub studio_mode: bool,
    pub preview_tex: Option<egui::TextureHandle>,
    pub program_tex: Option<egui::TextureHandle>,
    pub preview_frame: Option<Frame>,
    pub program_frame: Option<Frame>,
    pub transition: Option<TransitionRun>,
    pub recorder: Option<LiveRecorder>,
    pub status: String,
    pub about: bool,
    pub dark: bool,
    pub show_filters: bool,
    pub mixer: Mixer,
    pub tone: bool,
    pub tone_phase: f32,
    pub meters: Vec<(String, f32)>,
    pub started: Instant,
    pub collection_path: PathBuf,
    pub last_render_ms: f32,
    pub render_scale: u32,
}

pub struct TransitionRun {
    pub from: String,
    pub to: String,
    pub started: Instant,
    pub duration: Duration,
}

impl Studio {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let coll = load_or_demo();
        let profile = rrs_core::demo::demo_profile();
        let mut compositor = Compositor::new(coll.canvas.width, coll.canvas.height);
        rrs_core::demo::register_fallback_providers(&mut compositor, &coll);
        let mixer = Mixer::new(AudioFormat::new(
            profile.audio.sample_rate,
            profile.audio.channels,
        ));
        let mut app = Studio {
            scene_index: coll
                .scenes
                .iter()
                .position(|s| s.name == coll.active_scene)
                .unwrap_or(0),
            item_id: None,
            studio_mode: false,
            preview_tex: None,
            program_tex: None,
            preview_frame: None,
            program_frame: None,
            transition: None,
            recorder: None,
            status: "Ready".into(),
            about: false,
            dark: true,
            show_filters: true,
            mixer,
            tone: false,
            tone_phase: 0.0,
            meters: Vec::new(),
            started: Instant::now(),
            collection_path: PathBuf::from("collection.json"),
            last_render_ms: 0.0,
            render_scale: 960,
            profile,
            coll,
            compositor,
        };
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        app.status = format!("Loaded collection {:?}", app.coll.name);
        app
    }

    pub fn scene(&self) -> Option<&Scene> {
        self.coll.scenes.get(self.scene_index)
    }

    pub fn scene_name(&self) -> String {
        self.scene()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "—".into())
    }

    pub fn select_scene(&mut self, index: usize) {
        if index < self.coll.scenes.len() {
            self.scene_index = index;
            self.coll.active_scene = self.coll.scenes[index].name.clone();
            self.item_id = None;
            self.compositor.invalidate();
        }
    }

    pub fn selected_item(&self) -> Option<&rrs_core::scene::SceneItem> {
        let scene = self.scene()?;
        let id = self.item_id.as_ref()?;
        scene.item(id)
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let t = self.started.elapsed().as_secs_f64();
        let width = self.render_scale;

        let frame = {
            let started = Instant::now();
            let f = self
                .compositor
                .render_preview(&self.coll, &self.scene_name(), t, width);
            self.last_render_ms = started.elapsed().as_secs_f32() * 1000.0;
            f.ok()
        };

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
            self.preview_frame = Some(frame.clone());
        }

        // Program output: the preview, or the transition blend while one runs.
        let program = if let Some(run) = &self.transition {
            let p = run.started.elapsed().as_secs_f32() / run.duration.as_secs_f32().max(0.001);
            if p >= 1.0 {
                let to = run.to.clone();
                self.transition = None;
                self.compositor
                    .render_preview(&self.coll, &to, t, width)
                    .ok()
            } else {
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
                            .find(|tr| {
                                tr.name
                                    == self.coll.scenes[self.scene_index]
                                        .transition
                                        .clone()
                                        .unwrap_or_default()
                            })
                            .cloned()
                            .unwrap_or_else(|| rrs_core::transition::Transition::fade(400));
                        Some(rrs_core::transition::blend(&a, &b, &tr, p))
                    }
                    (_, Some(b)) => Some(b),
                    (a, _) => a,
                }
            }
        } else {
            frame.clone()
        };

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
            self.program_frame = Some(program.clone());
        }

        if self.tone {
            let format = AudioFormat::new(self.profile.audio.sample_rate, 2);
            let frames = (format.sample_rate as f64 / 30.0) as usize;
            let mut buffer = AudioBuffer::silence(format, frames);
            for f in 0..frames {
                let v = (self.tone_phase + f as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU)
                    .sin()
                    * 0.25;
                for c in 0..2 {
                    buffer.samples[f * 2 + c] = v;
                }
            }
            self.tone_phase = (self.tone_phase
                + frames as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU)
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
            let out = self.mixer.mix(&inputs);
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
            let _ = out;
        }

        if self.transition.is_some() || self.tone {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        let _ = now;
    }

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
            encoder: rrs_core::encode::EncoderKind::Ffmpeg,
            container: rrs_core::pipeline::Container::Mp4,
            ffmpeg: self.profile.output.ffmpeg.clone(),
        };
        match LiveRecorder::start(self.coll.clone(), self.scene_name(), opts) {
            Ok(rec) => {
                self.status = format!("Recording to {}", out.display());
                self.recorder = Some(rec);
            }
            Err(e) => self.status = format!("Cannot record: {e}"),
        }
    }

    pub fn stop_recording(&mut self) {
        if let Some(rec) = self.recorder.take() {
            match rec.stop() {
                Ok(report) => {
                    self.status = format!(
                        "Saved {} ({} frames, {:.1} MiB)",
                        report
                            .path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                        report.frames,
                        report.bytes as f64 / 1048576.0
                    )
                }
                Err(e) => self.status = format!("Recording failed: {e}"),
            }
        }
    }

    pub fn switch_scene_with_transition(&mut self, index: usize) {
        let target = match self.coll.scenes.get(index) {
            Some(s) => s.name.clone(),
            None => return,
        };
        let from = self.scene_name();
        if from == target {
            return;
        }
        let duration = self
            .coll
            .transitions
            .iter()
            .find(|t| Some(&t.name) == self.scene().and_then(|s| s.transition.as_ref()))
            .map(|t| t.duration_ms)
            .unwrap_or(400);
        self.transition = Some(TransitionRun {
            from,
            to: target,
            started: Instant::now(),
            duration: Duration::from_millis(duration as u64),
        });
        self.select_scene(index);
    }

    pub fn save(&mut self) {
        match self.coll.save(&self.collection_path) {
            Ok(()) => self.status = format!("Saved {}", self.collection_path.display()),
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    pub fn set_canvas(&mut self, canvas: Canvas) {
        self.coll.canvas = canvas;
        self.compositor.resize(canvas.width, canvas.height);
        self.compositor.invalidate();
    }
}

fn load_or_demo() -> SceneCollection {
    let path = PathBuf::from("collection.json");
    if path.exists() {
        if let Ok(coll) = SceneCollection::load(&path) {
            return coll;
        }
    }
    rrs_core::demo::demo_collection()
}
