//! The studio UI: menu bar, docks, preview/program canvas and stats bar.

use crate::state::Studio;
use eframe::egui::{self, Color32, RichText};
use rrs_core::filters::Filter;
use rrs_core::frame::BlendMode;
use rrs_core::math::Color;
use rrs_core::scene::{Align, Bounds, SceneItem, Transform};
use rrs_core::source::{Source, SourceKind};
use rrs_core::text::{FontFace, TextAlign, TextStyle};

const ACCENT: Color32 = Color32::from_rgb(255, 122, 26);
const MUTED: Color32 = Color32::from_rgb(150, 158, 176);

fn to_color32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn from_color32(c: Color32) -> Color {
    Color::rgba(c.r(), c.g(), c.b(), c.a())
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.dark {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
        self.tick(ctx);
        self.menu_bar(ctx);
        self.stats_bar(ctx);
        self.scenes_dock(ctx);
        self.sources_dock(ctx);
        self.right_dock(ctx);
        self.central(ctx);
        self.about_window(ctx);
    }
}

impl Studio {
    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Save collection").clicked() {
                        self.save();
                        ui.close_menu();
                    }
                    if ui.button("Load demo collection").clicked() {
                        self.coll = rrs_core::demo::demo_collection();
                        self.scene_index = 0;
                        self.item_id = None;
                        self.compositor.invalidate();
                        self.status = "Loaded demo collection".into();
                        ui.close_menu();
                    }
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Scene Collection", |ui| {
                    if ui.button("Add scene").clicked() {
                        let n = self.coll.scenes.len() + 1;
                        let mut scene = rrs_core::scene::Scene::new(format!("Scene {n}"));
                        scene.background = Some(Color::rgb(11, 16, 32));
                        self.coll.add_scene(scene);
                        self.scene_index = self.coll.scenes.len() - 1;
                        ui.close_menu();
                    }
                    if ui.button("Duplicate current scene").clicked() {
                        if let Some(scene) = self.scene().cloned() {
                            let mut copy = scene.clone();
                            copy.name = format!("{} copy", scene.name);
                            for item in &mut copy.items {
                                item.id = format!("{}-copy", item.id);
                            }
                            self.coll.scenes.push(copy);
                            self.scene_index = self.coll.scenes.len() - 1;
                            ui.close_menu();
                        }
                    }
                    if ui.button("Remove current scene").clicked() && self.coll.scenes.len() > 1 {
                        self.coll.scenes.remove(self.scene_index);
                        self.scene_index = 0;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Profile", |ui| {
                    ui.label("Canvas");
                    let mut w = self.coll.canvas.width;
                    let mut h = self.coll.canvas.height;
                    let mut fps = self.coll.canvas.fps;
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut w).speed(2.0).range(160..=3840));
                        ui.label("×");
                        ui.add(egui::DragValue::new(&mut h).speed(2.0).range(90..=2160));
                        ui.label("fps");
                        ui.add(egui::DragValue::new(&mut fps).speed(1.0).range(1..=240));
                    });
                    if (w, h, fps)
                        != (
                            self.coll.canvas.width,
                            self.coll.canvas.height,
                            self.coll.canvas.fps,
                        )
                    {
                        let canvas = rrs_core::config::Canvas {
                            width: w,
                            height: h,
                            fps,
                        };
                        self.set_canvas(canvas);
                    }
                    ui.separator();
                    ui.label("Output");
                    ui.horizontal(|ui| {
                        ui.label("bitrate");
                        ui.add(
                            egui::DragValue::new(&mut self.profile.output.bitrate_kbps)
                                .speed(100.0)
                                .range(500..=60_000)
                                .suffix(" kbps"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("preset");
                        egui::ComboBox::from_id_salt("preset")
                            .selected_text(self.profile.output.preset.clone())
                            .show_ui(ui, |ui| {
                                for p in ["ultrafast", "veryfast", "fast", "medium", "slow"] {
                                    ui.selectable_value(
                                        &mut self.profile.output.preset,
                                        p.to_string(),
                                        p,
                                    );
                                }
                            });
                    });
                });
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.studio_mode, "Studio mode (preview + program)");
                    ui.checkbox(&mut self.dark, "Dark theme");
                    ui.checkbox(&mut self.show_filters, "Show filters");
                    ui.add(
                        egui::Slider::new(&mut self.render_scale, 480..=1920).text("preview width"),
                    );
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("About RRS").clicked() {
                        self.about = true;
                        ui.close_menu();
                    }
                });

                ui.separator();
                ui.label(
                    RichText::new(format!("{} — {}", self.coll.name, self.scene_name()))
                        .strong()
                        .color(MUTED),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let recording = self.recorder.is_some();
                    let label = if recording {
                        RichText::new("STOP  recording").color(Color32::WHITE)
                    } else {
                        RichText::new("REC   start").color(Color32::WHITE)
                    };
                    let button = egui::Button::new(label).fill(if recording {
                        Color32::from_rgb(150, 40, 40)
                    } else {
                        Color32::from_rgb(40, 120, 70)
                    });
                    if ui.add(button).clicked() {
                        if recording {
                            self.stop_recording();
                        } else {
                            self.start_recording();
                        }
                    }
                    if let Some(rec) = &self.recorder {
                        let s = rec.stats();
                        ui.label(
                            RichText::new(format!(
                                "{:>6.1}s  {:.1} fps  {} frames",
                                s.elapsed_ms as f64 / 1000.0,
                                s.fps(),
                                s.frames
                            ))
                            .monospace()
                            .color(ACCENT),
                        );
                    }
                });
            });
        });
    }

    fn stats_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("stats").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("live").color(Color32::from_rgb(60, 200, 110)));
                ui.label(
                    RichText::new(format!(
                        "{}x{} @ {} fps",
                        self.coll.canvas.width, self.coll.canvas.height, self.coll.canvas.fps
                    ))
                    .monospace(),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("render {:.1} ms", self.last_render_ms)).monospace(),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("items {}", self.compositor.stats.last_items))
                        .monospace(),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "encoder libx264 · {} kbps · {}",
                        self.profile.output.bitrate_kbps, self.profile.output.preset
                    ))
                    .monospace(),
                );
                ui.separator();
                ui.label(RichText::new(&self.status).color(MUTED));
            });
        });
    }

    fn scenes_dock(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("scenes")
            .resizable(true)
            .default_width(220.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SCENES").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("+").clicked() {
                            let n = self.coll.scenes.len() + 1;
                            self.coll
                                .add_scene(rrs_core::scene::Scene::new(format!("Scene {n}")));
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for i in 0..self.coll.scenes.len() {
                            let name = self.coll.scenes[i].name.clone();
                            let selected = i == self.scene_index;
                            let response = ui.selectable_label(selected, name);
                            if response.clicked() {
                                self.switch_scene_with_transition(i);
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.label(RichText::new("TRANSITION").strong());
                let current = self
                    .scene()
                    .and_then(|s| s.transition.clone())
                    .unwrap_or_else(|| "Fade".into());
                egui::ComboBox::from_id_salt("transition")
                    .selected_text(current.clone())
                    .show_ui(ui, |ui| {
                        let names: Vec<String> = self
                            .coll
                            .transitions
                            .iter()
                            .map(|t| t.name.clone())
                            .collect();
                        for name in names {
                            if ui.selectable_label(name == current, &name).clicked() {
                                if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
                                    scene.transition = Some(name);
                                }
                            }
                        }
                    });
                ui.add_space(6.0);
                if self.studio_mode {
                    let label = egui::Button::new(
                        RichText::new("TRANSITION").strong().color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(40, 90, 150))
                    .min_size(egui::vec2(ui.available_width(), 30.0));
                    if ui.add(label).clicked() {
                        let target = self.scene_index;
                        let from = self.scene_name();
                        let to = self.coll.scenes[target].name.clone();
                        self.transition = Some(crate::state::TransitionRun {
                            from,
                            to,
                            started: std::time::Instant::now(),
                            duration: std::time::Duration::from_millis(400),
                        });
                    }
                }
            });
    }

    fn sources_dock(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sources")
            .resizable(true)
            .default_width(310.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SOURCES").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("+ Add", |ui| {
                            let kinds = [
                                "Color",
                                "Gradient",
                                "Text",
                                "Image",
                                "Display Capture",
                                "Audio Input",
                                "Scene",
                            ];
                            for (i, kind) in kinds.iter().enumerate() {
                                if ui.button(*kind).clicked() {
                                    self.add_source(i);
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.small_button("−").clicked() {
                            if let Some(id) = self.item_id.clone() {
                                if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
                                    scene.remove(&id);
                                }
                                self.item_id = None;
                                self.compositor.invalidate();
                            }
                        }
                    });
                });
                ui.separator();

                let items: Vec<(String, String, bool, bool, f32)> = self
                    .scene()
                    .map(|s| {
                        s.items_top_down()
                            .map(|i| {
                                let name = self
                                    .coll
                                    .source(&i.source)
                                    .map(|s| {
                                        if i.name.is_empty() {
                                            s.name.clone()
                                        } else {
                                            i.name.clone()
                                        }
                                    })
                                    .unwrap_or_else(|| i.source.clone());
                                let kind = self
                                    .coll
                                    .source(&i.source)
                                    .map(|s| s.type_name().to_string())
                                    .unwrap_or_else(|| "missing".into());
                                (
                                    i.id.clone(),
                                    format!("{name}  ·  {kind}"),
                                    i.visible,
                                    i.locked,
                                    i.opacity,
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for (id, label, visible, locked, opacity) in items {
                            ui.horizontal(|ui| {
                                let mut vis = visible;
                                if ui.checkbox(&mut vis, "").changed() {
                                    self.set_item_visible(&id, vis);
                                }
                                let mut lock = locked;
                                if ui.checkbox(&mut lock, "L").changed() {
                                    self.set_item_locked(&id, lock);
                                }
                                let selected = self.item_id.as_deref() == Some(id.as_str());
                                let text = RichText::new(label).size(13.0);
                                let text = if opacity < 1.0 {
                                    text.color(Color32::from_rgb(190, 160, 120))
                                } else {
                                    text
                                };
                                if ui.selectable_label(selected, text).clicked() {
                                    self.item_id = Some(id.clone());
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("▼").clicked() {
                                            self.move_item(&id, -1);
                                        }
                                        if ui.small_button("▲").clicked() {
                                            self.move_item(&id, 1);
                                        }
                                    },
                                );
                            });
                        }
                    });
                ui.add_space(8.0);
                if self.show_filters {
                    ui.separator();
                    self.filters_ui(ui);
                }
            });
    }

    fn right_dock(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("properties")
            .resizable(true)
            .default_width(300.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new("TRANSFORM").strong());
                    ui.separator();
                    if self.selected_item().is_none() {
                        ui.label(RichText::new("Select a source").color(MUTED));
                    } else {
                        self.transform_ui(ui);
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("AUDIO MIXER").strong());
                    ui.separator();
                    self.mixer_ui(ui);
                });
            });
    }

    fn transform_ui(&mut self, ui: &mut egui::Ui) {
        let Some(item) = self.selected_item().cloned() else {
            return;
        };
        let mut t: Transform = item.transform.clone();
        let mut opacity = item.opacity;
        let mut blend = item.blend;
        let mut changed = false;

        egui::Grid::new("transform_grid")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("position");
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(egui::DragValue::new(&mut t.pos.x).speed(1.0).prefix("x "))
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut t.pos.y).speed(1.0).prefix("y "))
                        .changed();
                });
                ui.end_row();

                ui.label("scale");
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut t.scale.x)
                                .speed(0.01)
                                .range(0.01..=20.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut t.scale.y)
                                .speed(0.01)
                                .range(0.01..=20.0),
                        )
                        .changed();
                });
                ui.end_row();

                ui.label("rotation");
                changed |= ui
                    .add(
                        egui::Slider::new(&mut t.rotation, -180.0..=180.0)
                            .suffix("°")
                            .fixed_decimals(1),
                    )
                    .changed();
                ui.end_row();

                ui.label("opacity");
                changed |= ui
                    .add(egui::Slider::new(&mut opacity, 0.0..=1.0).fixed_decimals(2))
                    .changed();
                ui.end_row();

                ui.label("blend");
                egui::ComboBox::from_id_salt("blend")
                    .selected_text(format!("{blend:?}"))
                    .show_ui(ui, |ui| {
                        for mode in [
                            BlendMode::Normal,
                            BlendMode::Add,
                            BlendMode::Multiply,
                            BlendMode::Screen,
                            BlendMode::Lighten,
                            BlendMode::Darken,
                        ] {
                            if ui
                                .selectable_label(blend == mode, format!("{mode:?}"))
                                .clicked()
                            {
                                blend = mode;
                                changed = true;
                            }
                        }
                    });
                ui.end_row();

                ui.label("align");
                egui::ComboBox::from_id_salt("align")
                    .selected_text(format!("{:?}", t.align))
                    .show_ui(ui, |ui| {
                        for a in [
                            Align::TopLeft,
                            Align::TopCenter,
                            Align::TopRight,
                            Align::CenterLeft,
                            Align::Center,
                            Align::CenterRight,
                            Align::BottomLeft,
                            Align::BottomCenter,
                            Align::BottomRight,
                        ] {
                            if ui
                                .selectable_label(t.align == a, format!("{a:?}"))
                                .clicked()
                            {
                                t.align = a;
                                changed = true;
                            }
                        }
                    });
                ui.end_row();

                ui.label("bounds");
                egui::ComboBox::from_id_salt("bounds")
                    .selected_text(format!("{:?}", t.bounds))
                    .show_ui(ui, |ui| {
                        for b in [
                            Bounds::None,
                            Bounds::Fit,
                            Bounds::Fill,
                            Bounds::Stretch,
                            Bounds::Center,
                        ] {
                            if ui
                                .selectable_label(t.bounds == b, format!("{b:?}"))
                                .clicked()
                            {
                                t.bounds = b;
                                changed = true;
                            }
                        }
                    });
                ui.end_row();

                ui.label("crop l/t/r/b");
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut t.crop.left)
                                .speed(1.0)
                                .range(0.0..=4000.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut t.crop.top)
                                .speed(1.0)
                                .range(0.0..=4000.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut t.crop.right)
                                .speed(1.0)
                                .range(0.0..=4000.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut t.crop.bottom)
                                .speed(1.0)
                                .range(0.0..=4000.0),
                        )
                        .changed();
                });
                ui.end_row();
            });

        if changed {
            if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
                if let Some(it) = scene.item_mut(&item.id) {
                    it.transform = t;
                    it.opacity = opacity;
                    it.blend = blend;
                }
            }
        }
    }

    fn filters_ui(&mut self, ui: &mut egui::Ui) {
        let Some(item) = self.selected_item().cloned() else {
            ui.label(RichText::new("FILTERS — no source selected").color(MUTED));
            return;
        };
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("FILTERS").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("+ Add filter", |ui| {
                    let names = [
                        "Color Correction",
                        "Chroma Key",
                        "Luma Key",
                        "Color Key",
                        "Crop/Pad",
                        "Scaling/Aspect Ratio",
                        "Scroll",
                        "Sharpen",
                        "Render Delay",
                    ];
                    for (i, n) in names.iter().enumerate() {
                        if ui.button(*n).clicked() {
                            self.add_filter(&item.id, i);
                            ui.close_menu();
                        }
                    }
                });
            });
        });
        ui.separator();

        let mut remove: Option<usize> = None;
        for (i, filter) in item.filters.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(filter.name()).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        remove = Some(i);
                    }
                });
            });
            ui.indent(("filter", i), |ui| {
                if let Some(updated) = edit_filter(ui, filter.clone()) {
                    if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
                        if let Some(it) = scene.item_mut(&item.id) {
                            if let Some(f) = it.filters.get_mut(i) {
                                *f = updated;
                            }
                        }
                    }
                }
            });
        }
        if let Some(i) = remove {
            if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
                if let Some(it) = scene.item_mut(&item.id) {
                    it.filters.remove(i);
                }
            }
        }
    }

    fn mixer_ui(&mut self, ui: &mut egui::Ui) {
        let ids: Vec<String> = self
            .coll
            .sources
            .iter()
            .filter(|s| s.is_audio())
            .map(|s| s.id.clone())
            .collect();
        for id in ids {
            let name = self
                .coll
                .source(&id)
                .map(|s| s.name.clone())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(12.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut muted = self.coll.source(&id).map(|s| s.muted).unwrap_or(false);
                    if ui
                        .small_button(if muted { "unmute" } else { "mute" })
                        .clicked()
                    {
                        muted = !muted;
                        if let Some(s) = self.coll.source_mut(&id) {
                            s.muted = muted;
                        }
                    }
                });
            });
            let mut db = self.coll.source(&id).map(|s| s.volume_db).unwrap_or(0.0);
            if ui
                .add(
                    egui::Slider::new(&mut db, -60.0..=6.0)
                        .suffix(" dB")
                        .fixed_decimals(1),
                )
                .changed()
            {
                if let Some(s) = self.coll.source_mut(&id) {
                    s.volume_db = db;
                }
            }
            let level = self
                .meters
                .iter()
                .find(|(m, _)| *m == id)
                .map(|(_, l)| *l)
                .unwrap_or(0.0);
            meter(ui, level);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("master").size(12.0));
            ui.add(
                egui::Slider::new(&mut self.mixer.master_db, -60.0..=6.0)
                    .suffix(" dB")
                    .fixed_decimals(1),
            );
        });
        ui.checkbox(&mut self.tone, "Play 440 Hz test tone into the mixer");
        if ui.button("Write WAV of the mixer output").clicked() {
            self.write_mixer_wav();
        }
    }

    fn write_mixer_wav(&mut self) {
        use rrs_core::audio::{AudioBuffer, AudioFormat};
        let format = AudioFormat::new(self.profile.audio.sample_rate, 2);
        let mut buffer = AudioBuffer::silence(format, format.sample_rate as usize / 2);
        for (i, s) in buffer.samples.iter_mut().enumerate() {
            *s = (i as f32 / format.sample_rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.2;
        }
        let path = std::path::PathBuf::from("mixer-test.wav");
        match rrs_core::audio::write_wav(&path, &buffer) {
            Ok(()) => self.status = format!("Wrote {}", path.display()),
            Err(e) => self.status = format!("WAV failed: {e}"),
        }
    }

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let bg = Color32::from_rgb(10, 12, 18);
            let painter_bg = ui.painter().clone();
            painter_bg.rect_filled(ui.max_rect(), 0.0, bg);
            if self.studio_mode {
                let half = ui.available_width() * 0.5 - 6.0;
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("PREVIEW").strong().color(MUTED));
                        self.draw_preview(ui, half, true);
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.label(RichText::new("PROGRAM").strong().color(ACCENT));
                        self.draw_preview(ui, half, false);
                    });
                });
            } else {
                self.draw_preview(ui, ui.available_width(), false);
            }
        });
    }

    fn draw_preview(&mut self, ui: &mut egui::Ui, max_width: f32, preview: bool) {
        let tex = if preview {
            self.preview_tex.clone()
        } else {
            self.program_tex.clone()
        };
        let Some(tex) = tex else {
            ui.label(RichText::new("rendering…").color(MUTED));
            return;
        };
        let aspect = self.coll.canvas.width as f32 / self.coll.canvas.height as f32;
        let avail_h = ui.available_height() - 12.0;
        let mut w = max_width.min(ui.available_width());
        let mut h = w / aspect;
        if h > avail_h {
            h = avail_h;
            w = h * aspect;
        }
        let size = egui::vec2(w, h);
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            ui.add(egui::Image::new(egui::load::SizedTexture::new(
                tex.id(),
                size,
            )));
        });
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about {
            return;
        }
        let mut open = self.about;
        egui::Window::new("About RRS")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("Rust Recording Studio");
                ui.label(format!("version {}", rrs_core::version()));
                ui.add_space(6.0);
                ui.label("Scenes, sources, filters, transitions, audio mixing and");
                ui.label("recording — rebuilt from scratch in Rust.");
                ui.add_space(6.0);
                ui.label(RichText::new("core: software compositor · own MP4 muxer").color(MUTED));
                ui.label(RichText::new("codec: libx264 through FFmpeg").color(MUTED));
                ui.add_space(6.0);
                ui.label("GPL-3.0-or-later");
            });
        self.about = open;
    }

    fn add_source(&mut self, kind: usize) {
        let mut n = self.coll.sources.len() + 1;
        while self.coll.source(&format!("src{n}")).is_some() {
            n += 1;
        }
        let id = format!("src{n}");
        let src = match kind {
            0 => Source::new(
                &id,
                "Color",
                SourceKind::Color {
                    color: Color::rgb(255, 122, 26),
                },
            ),
            1 => Source::new(
                &id,
                "Gradient",
                SourceKind::Gradient {
                    from: Color::rgb(30, 40, 90),
                    to: Color::rgb(160, 40, 120),
                    angle: 45.0,
                    width: 1280,
                    height: 720,
                },
            ),
            2 => Source::new(
                &id,
                "Text",
                SourceKind::Text {
                    text: "New text".into(),
                    style: TextStyle {
                        size: 64.0,
                        color: Color::WHITE,
                        face: FontFace::Bold,
                        align: TextAlign::Left,
                        ..Default::default()
                    },
                    file: None,
                    dynamic: false,
                    width: None,
                    height: None,
                },
            ),
            3 => Source::new(
                &id,
                "Image",
                SourceKind::Image {
                    path: "image.png".into(),
                    width: None,
                    height: None,
                    mode: rrs_core::frame::ScaleMode::Bilinear,
                },
            ),
            4 => {
                let src = Source::new(
                    &id,
                    "Display Capture",
                    SourceKind::Capture {
                        device: "display".into(),
                        label: "Display Capture".into(),
                    },
                );
                self.compositor.register_provider(
                    "display",
                    Box::new(rrs_core::source::TestPatternProvider::new(
                        1520,
                        855,
                        "Display Capture",
                    )),
                );
                src
            }
            5 => Source::new(
                &id,
                "Microphone",
                SourceKind::Audio {
                    device: "default_mic".into(),
                    label: "Microphone".into(),
                    monitor: false,
                },
            ),
            _ => {
                let target = self
                    .coll
                    .scenes
                    .iter()
                    .map(|s| s.name.clone())
                    .find(|n| *n != self.scene_name())
                    .unwrap_or_else(|| self.scene_name());
                Source::new(&id, "Nested Scene", SourceKind::Scene { scene: target })
            }
        };
        self.coll.add_source(src);
        let item_id = format!("item-{n}");
        if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
            scene.add(SceneItem::new(
                item_id.clone(),
                id,
                Transform::at(120.0, 120.0),
            ));
        }
        self.item_id = Some(item_id);
        self.compositor.invalidate();
        self.status = "Added source".into();
    }

    fn add_filter(&mut self, item_id: &str, kind: usize) {
        let filter = match kind {
            0 => Filter::ColorCorrection {
                brightness: 0.0,
                contrast: 1.0,
                saturation: 1.0,
                gamma: 1.0,
                hue_shift: 0.0,
                opacity: 1.0,
            },
            1 => Filter::ChromaKey {
                key: Color::rgb(0, 255, 0),
                similarity: 0.4,
                smoothness: 0.08,
                spill: 0.1,
            },
            2 => Filter::LumaKey {
                min: 0.0,
                max: 1.0,
                smoothness: 0.08,
            },
            3 => Filter::ColorKey {
                color: Color::BLACK,
                similarity: 0.2,
            },
            4 => Filter::CropPad {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
                color: Color::BLACK,
            },
            5 => Filter::Scale {
                width: 640,
                height: 360,
                mode: rrs_core::frame::ScaleMode::Bilinear,
            },
            6 => Filter::Scroll {
                speed_x: 60.0,
                speed_y: 0.0,
            },
            7 => Filter::Sharpen { amount: 0.5 },
            _ => Filter::RenderDelay { frames: 5 },
        };
        if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
            if let Some(it) = scene.item_mut(item_id) {
                it.filters.push(filter);
            }
        }
        self.compositor.invalidate();
    }

    fn set_item_visible(&mut self, item_id: &str, visible: bool) {
        if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
            if let Some(it) = scene.item_mut(item_id) {
                it.visible = visible;
            }
        }
    }

    fn set_item_locked(&mut self, item_id: &str, locked: bool) {
        if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
            if let Some(it) = scene.item_mut(item_id) {
                it.locked = locked;
            }
        }
    }

    fn move_item(&mut self, item_id: &str, delta: i32) {
        if let Some(scene) = self.coll.scenes.get_mut(self.scene_index) {
            // The dock shows top-down, so "up" in the UI is +1 in z-order.
            scene.reorder(item_id, delta);
        }
    }
}

fn meter(ui: &mut egui::Ui, level: f32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 2.0, Color32::from_rgb(24, 28, 40));
    let clamped = level.clamp(0.0, 1.0);
    let color = if clamped > 0.95 {
        Color32::from_rgb(220, 60, 60)
    } else if clamped > 0.75 {
        Color32::from_rgb(220, 170, 60)
    } else {
        Color32::from_rgb(70, 190, 120)
    };
    let mut fill = rect;
    fill.set_width(rect.width() * clamped);
    ui.painter().rect_filled(fill, 2.0, color);
}

/// Edit a filter in place; returns a replacement when anything changed.
fn edit_filter(ui: &mut egui::Ui, mut filter: Filter) -> Option<Filter> {
    let mut changed = false;
    match &mut filter {
        Filter::ColorCorrection {
            brightness,
            contrast,
            saturation,
            gamma,
            hue_shift,
            opacity,
        } => {
            changed |= ui
                .add(egui::Slider::new(brightness, -0.5..=0.5).text("brightness"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(contrast, 0.0..=2.5).text("contrast"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(saturation, 0.0..=3.0).text("saturation"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(gamma, 0.2..=3.0).text("gamma"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(hue_shift, -180.0..=180.0).text("hue"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(opacity, 0.0..=1.0).text("opacity"))
                .changed();
        }
        Filter::ChromaKey {
            key,
            similarity,
            smoothness,
            spill,
        } => {
            let mut c = to_color32(*key);
            if ui.color_edit_button_srgba(&mut c).changed() {
                *key = from_color32(c);
                changed = true;
            }
            changed |= ui
                .add(egui::Slider::new(similarity, 0.0..=1.0).text("similarity"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(smoothness, 0.0..=0.5).text("smoothness"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(spill, 0.0..=1.0).text("spill"))
                .changed();
        }
        Filter::LumaKey {
            min,
            max,
            smoothness,
        } => {
            changed |= ui
                .add(egui::Slider::new(min, 0.0..=1.0).text("min"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(max, 0.0..=1.0).text("max"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(smoothness, 0.0..=0.5).text("smoothness"))
                .changed();
        }
        Filter::ColorKey { color, similarity } => {
            let mut c = to_color32(*color);
            if ui.color_edit_button_srgba(&mut c).changed() {
                *color = from_color32(c);
                changed = true;
            }
            changed |= ui
                .add(egui::Slider::new(similarity, 0.0..=1.0).text("similarity"))
                .changed();
        }
        Filter::CropPad {
            left,
            top,
            right,
            bottom,
            ..
        } => {
            changed |= ui.add(egui::DragValue::new(left).prefix("left ")).changed();
            changed |= ui.add(egui::DragValue::new(top).prefix("top ")).changed();
            changed |= ui
                .add(egui::DragValue::new(right).prefix("right "))
                .changed();
            changed |= ui
                .add(egui::DragValue::new(bottom).prefix("bottom "))
                .changed();
        }
        Filter::Scale { width, height, .. } => {
            changed |= ui
                .add(egui::DragValue::new(width).range(16..=3840).prefix("w "))
                .changed();
            changed |= ui
                .add(egui::DragValue::new(height).range(16..=2160).prefix("h "))
                .changed();
        }
        Filter::Scroll { speed_x, speed_y } => {
            changed |= ui
                .add(egui::Slider::new(speed_x, -400.0..=400.0).text("speed x"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(speed_y, -400.0..=400.0).text("speed y"))
                .changed();
        }
        Filter::Sharpen { amount } => {
            changed |= ui
                .add(egui::Slider::new(amount, 0.0..=1.0).text("amount"))
                .changed();
        }
        Filter::ImageMask {
            invert, keep_alpha, ..
        } => {
            changed |= ui.checkbox(invert, "invert").changed();
            changed |= ui.checkbox(keep_alpha, "keep alpha").changed();
        }
        Filter::RenderDelay { frames } => {
            changed |= ui
                .add(egui::Slider::new(frames, 1..=30).text("frames"))
                .changed();
        }
    }
    if changed {
        Some(filter)
    } else {
        None
    }
}
