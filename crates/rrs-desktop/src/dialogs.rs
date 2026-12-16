//! Modal windows: Settings, source Properties, Filters, Advanced Audio and About.

use crate::app::{RenameTarget, SettingsTab, Studio};
use crate::theme;
use eframe::egui::{self, RichText};
use rrs_core::filters::Filter;
use rrs_core::math::Color;
use rrs_core::scene::{Align, Bounds};
use rrs_core::frame::ScaleMode;
use rrs_core::source::SourceKind;

pub fn show(app: &mut Studio, ctx: &egui::Context) {
    settings(app, ctx);
    properties(app, ctx);
    filters(app, ctx);
    advanced_audio(app, ctx);
    rename(app, ctx);
    about(app, ctx);
}

fn settings(app: &mut Studio, ctx: &egui::Context) {
    if !app.dialogs.settings {
        return;
    }
    let mut open = true;
    egui::Window::new("Settings")
        .open(&mut open)
        .default_size([660.0, 470.0])
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    for (tab, label) in [
                        (SettingsTab::General, "General"),
                        (SettingsTab::Stream, "Stream"),
                        (SettingsTab::Output, "Output"),
                        (SettingsTab::Audio, "Audio"),
                        (SettingsTab::Video, "Video"),
                        (SettingsTab::Hotkeys, "Hotkeys"),
                    ] {
                        if ui
                            .selectable_label(app.dialogs.settings_tab == tab, label)
                            .clicked()
                        {
                            app.dialogs.settings_tab = tab;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(450.0);
                    match app.dialogs.settings_tab {
                        SettingsTab::General => general(app, ui),
                        SettingsTab::Stream => stream(app, ui),
                        SettingsTab::Output => output(app, ui),
                        SettingsTab::Audio => audio(app, ui),
                        SettingsTab::Video => video(app, ui),
                        SettingsTab::Hotkeys => hotkeys(ui),
                    }
                });
            });
        });
    app.dialogs.settings = open;
}

fn general(app: &mut Studio, ui: &mut egui::Ui) {
    ui.heading("General");
    ui.add_space(4.0);
    ui.checkbox(&mut app.show_status_bar, "Show status bar");
    ui.checkbox(
        &mut app.show_source_toolbar,
        "Show source toolbar under the canvas",
    );
    ui.checkbox(&mut app.tone, "Audio test tone (drives the mixer meters)");
    ui.add_space(8.0);
    ui.label(RichText::new("Theme").size(11.5).color(theme::TEXT_MUTED));
    ui.label("Yami (dark) — the palette is copied from OBS' default theme");
    ui.add_space(8.0);
    ui.label(RichText::new("Profile").size(11.5).color(theme::TEXT_MUTED));
    ui.text_edit_singleline(&mut app.profile.name);
}

fn stream(app: &mut Studio, ui: &mut egui::Ui) {
    ui.heading("Stream");
    ui.add_space(4.0);
    ui.label("Service");
    ui.label(RichText::new("Custom…").strong());
    ui.add_space(6.0);
    ui.label("Server");
    ui.add(
        egui::TextEdit::singleline(&mut app.profile.output.stream_url)
            .hint_text("rtmp://live.twitch.tv/app"),
    );
    ui.add_space(6.0);
    ui.label("Stream Key");
    ui.horizontal(|ui| {
        let mut edit = egui::TextEdit::singleline(&mut app.profile.output.stream_key)
            .hint_text("live_xxxxxxxx");
        if !app.dialogs.stream_key_visible {
            edit = edit.password(true);
        }
        ui.add(edit);
        let label = if app.dialogs.stream_key_visible {
            "Hide"
        } else {
            "Show"
        };
        if ui.button(label).clicked() {
            app.dialogs.stream_key_visible = !app.dialogs.stream_key_visible;
        }
    });
    ui.add_space(6.0);
    ui.label("Video Bitrate (Kbps)");
    ui.add(egui::DragValue::new(&mut app.profile.output.bitrate_kbps).range(500..=40_000));
    ui.add_space(10.0);
    ui.label(
        RichText::new(
            "FFmpeg pushes H.264 over FLV. Use file:/path/out.flv to write a local file \
             instead of a server.",
        )
        .size(11.0)
        .color(theme::TEXT_MUTED),
    );
}

fn output(app: &mut Studio, ui: &mut egui::Ui) {
    ui.heading("Output");
    ui.add_space(4.0);
    ui.label("Recording Path");
    let mut dir = app.profile.output.directory.to_string_lossy().to_string();
    if ui.text_edit_singleline(&mut dir).changed() {
        app.profile.output.directory = dir.into();
    }
    ui.add_space(6.0);
    ui.label("Filename Formatting");
    ui.text_edit_singleline(&mut app.profile.output.filename);
    ui.add_space(6.0);
    ui.label("Encoder");
    egui::ComboBox::from_id_salt("encoder")
        .selected_text(format!("{:?}", app.profile.output.encoder))
        .show_ui(ui, |ui| {
            ui.selectable_value(
                &mut app.profile.output.encoder,
                rrs_core::encode::EncoderKind::Ffmpeg,
                "FFmpeg (libx264)",
            );
            ui.selectable_value(
                &mut app.profile.output.encoder,
                rrs_core::encode::EncoderKind::Null,
                "Null (benchmark)",
            );
        });
    ui.add_space(6.0);
    ui.label("Preset");
    ui.text_edit_singleline(&mut app.profile.output.preset);
    ui.add_space(6.0);
    ui.label("Keyframe Interval (s)");
    ui.add(egui::DragValue::new(&mut app.profile.output.keyint_secs).range(1..=10));
    ui.add_space(10.0);
    ui.label(
        RichText::new(
            "Recording and streaming run on their own clock, so the canvas stays responsive.",
        )
        .size(11.0)
        .color(theme::TEXT_MUTED),
    );
}

fn audio(app: &mut Studio, ui: &mut egui::Ui) {
    ui.heading("Audio");
    ui.add_space(4.0);
    ui.label("Sample Rate");
    egui::ComboBox::from_id_salt("sr")
        .selected_text(format!("{} Hz", app.profile.audio.sample_rate))
        .show_ui(ui, |ui| {
            for rate in [44_100u32, 48_000, 96_000] {
                ui.selectable_value(
                    &mut app.profile.audio.sample_rate,
                    rate,
                    format!("{rate} Hz"),
                );
            }
        });
    ui.add_space(6.0);
    ui.label("Channels");
    egui::ComboBox::from_id_salt("ch")
        .selected_text(if app.profile.audio.channels == 1 {
            "Mono"
        } else {
            "Stereo"
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut app.profile.audio.channels, 1, "Mono");
            ui.selectable_value(&mut app.profile.audio.channels, 2, "Stereo");
        });
    ui.add_space(6.0);
    ui.label("Master Volume (dB)");
    ui.add(egui::Slider::new(&mut app.profile.audio.master_db, -60.0..=6.0));
    ui.checkbox(&mut app.profile.audio.limiter, "Limiter");
    ui.checkbox(&mut app.tone, "Test tone");
}

fn video(app: &mut Studio, ui: &mut egui::Ui) {
    ui.heading("Video");
    ui.add_space(4.0);
    ui.label("Base (Canvas) Resolution");
    let mut canvas = app.coll.canvas;
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui
            .add(egui::DragValue::new(&mut canvas.width).range(160..=7680))
            .changed();
        ui.label("x");
        changed |= ui
            .add(egui::DragValue::new(&mut canvas.height).range(120..=4320))
            .changed();
    });
    ui.add_space(6.0);
    ui.label("FPS");
    egui::ComboBox::from_id_salt("fps")
        .selected_text(format!("{}", canvas.fps))
        .show_ui(ui, |ui| {
            for fps in [24u32, 25, 30, 48, 50, 60] {
                if ui.selectable_value(&mut canvas.fps, fps, format!("{fps}")).clicked() {
                    changed = true;
                }
            }
        });
    if changed {
        app.set_canvas(canvas);
    }
    ui.add_space(6.0);
    ui.label("Output (Scaled) Resolution");
    let out = app.profile.output.video_settings(app.coll.canvas);
    ui.label(format!("{}x{}", out.width, out.height));
    ui.add_space(10.0);
    ui.label(RichText::new("Capture devices").size(11.5).color(theme::TEXT_MUTED));
    let cams = rrs_core::capture::camera_devices();
    if cams.is_empty() {
        ui.label(
            RichText::new("No /dev/video* devices found")
                .size(11.0)
                .color(theme::TEXT_MUTED),
        );
    } else {
        for cam in cams {
            ui.label(cam);
        }
    }
    match rrs_core::capture::display_name() {
        Some(d) => ui.label(format!("Display {d} is available for Screen Capture")),
        None => ui.label(
            RichText::new("No DISPLAY set: screen capture will report an error")
                .size(11.0)
                .color(theme::TEXT_MUTED),
        ),
    };
}

fn hotkeys(ui: &mut egui::Ui) {
    ui.heading("Hotkeys");
    ui.add_space(4.0);
    egui::Grid::new("hotkeys")
        .num_columns(2)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for (action, key) in [
                ("Start / stop recording", "Ctrl+R"),
                ("Start / stop streaming", "Ctrl+Shift+R"),
                ("Undo", "Ctrl+Z"),
                ("Redo", "Ctrl+Shift+Z"),
                ("Save scene collection", "Ctrl+S"),
                ("Studio mode", "Ctrl+M"),
                ("Transition (studio mode)", "Ctrl+T"),
            ] {
                ui.label(action);
                ui.label(RichText::new(key).monospace());
                ui.end_row();
            }
        });
}

fn properties(app: &mut Studio, ctx: &egui::Context) {
    if !app.dialogs.properties {
        return;
    }
    let Some(item) = app.selected_item().cloned() else {
        app.dialogs.properties = false;
        return;
    };
    let Some(source) = app.coll.source(&item.source).cloned() else {
        app.dialogs.properties = false;
        return;
    };
    let mut open = true;
    let title = if item.name.is_empty() {
        source.name.clone()
    } else {
        item.name.clone()
    };
    egui::Window::new(format!("Properties — {title}"))
        .open(&mut open)
        .default_size([470.0, 540.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Transform");
                let original = item.transform.clone();
                let mut transform = original.clone();
                egui::Grid::new("transform_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Position X");
                        ui.add(egui::DragValue::new(&mut transform.pos.x).speed(1.0));
                        ui.end_row();
                        ui.label("Position Y");
                        ui.add(egui::DragValue::new(&mut transform.pos.y).speed(1.0));
                        ui.end_row();
                        ui.label("Scale X");
                        ui.add(egui::DragValue::new(&mut transform.scale.x).speed(0.01));
                        ui.end_row();
                        ui.label("Scale Y");
                        ui.add(egui::DragValue::new(&mut transform.scale.y).speed(0.01));
                        ui.end_row();
                        ui.label("Rotation");
                        ui.add(
                            egui::DragValue::new(&mut transform.rotation)
                                .speed(0.5)
                                .suffix("°"),
                        );
                        ui.end_row();
                    });
                ui.add_space(6.0);
                ui.label("Alignment");
                align_grid(ui, &mut transform.align);
                ui.add_space(6.0);
                ui.label("Bounding Box");
                egui::ComboBox::from_id_salt("bounds")
                    .selected_text(format!("{:?}", transform.bounds))
                    .show_ui(ui, |ui| {
                        for b in [
                            Bounds::None,
                            Bounds::Fit,
                            Bounds::Fill,
                            Bounds::Stretch,
                            Bounds::Center,
                        ] {
                            ui.selectable_value(&mut transform.bounds, b, format!("{b:?}"));
                        }
                    });
                ui.add_space(6.0);
                ui.label("Crop (left, top, right, bottom)");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut transform.crop.left).prefix("L "));
                    ui.add(egui::DragValue::new(&mut transform.crop.top).prefix("T "));
                    ui.add(egui::DragValue::new(&mut transform.crop.right).prefix("R "));
                    ui.add(egui::DragValue::new(&mut transform.crop.bottom).prefix("B "));
                });
                let moved = transform.pos != original.pos
                    || transform.scale != original.scale
                    || transform.rotation != original.rotation
                    || transform.align != original.align
                    || transform.bounds != original.bounds
                    || transform.crop != original.crop;
                if moved {
                    app.with_item(|it| it.transform = transform);
                }

                ui.separator();
                ui.heading(format!("{} properties", source.type_name()));
                let mut kind = source.kind.clone();
                let mut changed = false;
                match &mut kind {
                    SourceKind::Color { color } => {
                        changed |= color_edit(ui, "Color", color);
                    }
                    SourceKind::Gradient {
                        from,
                        to,
                        angle,
                        width,
                        height,
                    } => {
                        changed |= color_edit(ui, "From", from);
                        changed |= color_edit(ui, "To", to);
                        changed |= ui
                            .add(egui::Slider::new(angle, 0.0..=360.0).text("Angle"))
                            .changed();
                        changed |= ui.add(egui::DragValue::new(width).prefix("W ")).changed();
                        changed |= ui.add(egui::DragValue::new(height).prefix("H ")).changed();
                    }
                    SourceKind::Text {
                        text,
                        style,
                        dynamic,
                        ..
                    } => {
                        changed |= ui.text_edit_multiline(text).changed();
                        changed |= ui
                            .add(egui::Slider::new(&mut style.size, 8.0..=160.0).text("Size"))
                            .changed();
                        changed |= color_edit(ui, "Color", &mut style.color);
                        changed |= ui.checkbox(dynamic, "Use {time} / {date} tokens").changed();
                    }
                    SourceKind::Image { path, mode, .. } => {
                        let mut text = path.to_string_lossy().to_string();
                        if ui.text_edit_singleline(&mut text).changed() {
                            *path = text.into();
                            changed = true;
                        }
                        egui::ComboBox::from_id_salt("scale_mode")
                            .selected_text(format!("{mode:?}"))
                            .show_ui(ui, |ui| {
                                for m in [ScaleMode::Bilinear, ScaleMode::Nearest] {
                                    if ui.selectable_value(mode, m, format!("{m:?}")).clicked() {
                                        changed = true;
                                    }
                                }
                            });
                    }
                    SourceKind::Scene { scene } => {
                        let names: Vec<String> =
                            app.coll.scenes.iter().map(|s| s.name.clone()).collect();
                        egui::ComboBox::from_id_salt("nested_scene")
                            .selected_text(scene.clone())
                            .show_ui(ui, |ui| {
                                for name in names {
                                    if ui.selectable_value(scene, name.clone(), &name).clicked() {
                                        changed = true;
                                    }
                                }
                            });
                    }
                    SourceKind::Capture { device, label } => {
                        changed |= ui.text_edit_singleline(label).changed();
                        ui.label(
                            RichText::new(format!("Device: {device}"))
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                    SourceKind::Audio { label, monitor, .. } => {
                        changed |= ui.text_edit_singleline(label).changed();
                        changed |= ui.checkbox(monitor, "Monitor").changed();
                    }
                    SourceKind::Clip { path, fps } => {
                        let mut text = path.to_string_lossy().to_string();
                        if ui.text_edit_singleline(&mut text).changed() {
                            *path = text.into();
                            changed = true;
                        }
                        changed |= ui.add(egui::DragValue::new(fps).prefix("fps ")).changed();
                    }
                }
                if changed {
                    if let Some(src) = app.coll.source_mut(&source.id) {
                        src.kind = kind;
                    }
                    app.compositor.invalidate();
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} filter(s) on this source", source.filters.len()))
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                    if ui.button("Open Filters").clicked() {
                        app.dialogs.filters = true;
                    }
                });
            });
        });
    app.dialogs.properties = open;
}

fn align_grid(ui: &mut egui::Ui, align: &mut Align) {
    let values = [
        [Align::TopLeft, Align::TopCenter, Align::TopRight],
        [Align::CenterLeft, Align::Center, Align::CenterRight],
        [Align::BottomLeft, Align::BottomCenter, Align::BottomRight],
    ];
    for row in values {
        ui.horizontal(|ui| {
            for value in row {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(22.0, 18.0), egui::Sense::click());
                let bg = if *align == value {
                    theme::PRIMARY
                } else if resp.hovered() {
                    theme::GREY3
                } else {
                    theme::BG_BASE
                };
                ui.painter().rect_filled(rect, 2.0, bg);
                ui.painter()
                    .rect_stroke(rect, 2.0, egui::Stroke::new(1.0, theme::GREY4));
                let anchor = match value {
                    Align::TopLeft | Align::CenterLeft | Align::BottomLeft => {
                        egui::pos2(rect.min.x + 6.0, rect.center().y)
                    }
                    Align::TopCenter | Align::Center | Align::BottomCenter => rect.center(),
                    _ => egui::pos2(rect.max.x - 6.0, rect.center().y),
                };
                let y = match value {
                    Align::TopLeft | Align::TopCenter | Align::TopRight => rect.min.y + 5.0,
                    Align::CenterLeft | Align::Center | Align::CenterRight => rect.center().y,
                    _ => rect.max.y - 5.0,
                };
                ui.painter().circle_filled(
                    egui::pos2(anchor.x, y),
                    2.0,
                    if *align == value { theme::TEXT } else { theme::TEXT_MUTED },
                );
                if resp.clicked() {
                    *align = value;
                }
            }
        });
    }
}

fn color_edit(ui: &mut egui::Ui, label: &str, color: &mut Color) -> bool {
    let mut c = egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a);
    let changed = ui.color_edit_button_srgba(&mut c).changed();
    if changed {
        color.r = c.r();
        color.g = c.g();
        color.b = c.b();
        color.a = c.a();
    }
    ui.label(label);
    changed
}

fn filters(app: &mut Studio, ctx: &egui::Context) {
    if !app.dialogs.filters {
        return;
    }
    let Some(source) = app.selected_source().cloned() else {
        app.dialogs.filters = false;
        return;
    };
    let mut open = true;
    egui::Window::new(format!("Filters — {}", source.name))
        .open(&mut open)
        .default_size([540.0, 500.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.menu_button("+", |ui| {
                    for filter in default_filters() {
                        let label = filter_name(&filter);
                        if ui.button(label).clicked() {
                            if let Some(src) = app.coll.source_mut(&source.id) {
                                src.filters.push(filter.clone());
                            }
                            app.compositor.invalidate();
                            ui.close_menu();
                        }
                    }
                })
                .response
                .on_hover_text("Add filter");
                if ui.button("−").clicked() {
                    if let Some(src) = app.coll.source_mut(&source.id) {
                        src.filters.pop();
                    }
                    app.compositor.invalidate();
                }
            });
            ui.separator();
            let mut remove = None;
            let mut updated: Option<(usize, Filter)> = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                if source.filters.is_empty() {
                    ui.label(
                        RichText::new("No filters. Press + to add one.")
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                }
                for (i, filter) in source.filters.iter().enumerate() {
                    egui::CollapsingHeader::new(filter_name(filter))
                        .default_open(i == 0)
                        .show(ui, |ui| {
                            if let Some(next) = edit_filter(ui, filter.clone()) {
                                updated = Some((i, next));
                            }
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                }
            });
            if let Some((i, next)) = updated {
                if let Some(src) = app.coll.source_mut(&source.id) {
                    src.filters[i] = next;
                }
                app.compositor.invalidate();
            }
            if let Some(i) = remove {
                if let Some(src) = app.coll.source_mut(&source.id) {
                    src.filters.remove(i);
                }
                app.compositor.invalidate();
            }
        });
    app.dialogs.filters = open;
}

fn default_filters() -> Vec<Filter> {
    vec![
        Filter::ColorCorrection {
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            gamma: 1.0,
            hue_shift: 0.0,
            opacity: 1.0,
        },
        Filter::ChromaKey {
            key: Color::rgb(0, 255, 0),
            similarity: 0.4,
            smoothness: 0.08,
            spill: 0.1,
        },
        Filter::LumaKey {
            min: 0.1,
            max: 0.9,
            smoothness: 0.05,
        },
        Filter::ColorKey {
            color: Color::rgb(0, 0, 0),
            similarity: 0.2,
        },
        Filter::CropPad {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
            color: Color::BLACK,
        },
        Filter::Scale {
            width: 1280,
            height: 720,
            mode: ScaleMode::Bilinear,
        },
        Filter::Scroll {
            speed_x: 40.0,
            speed_y: 0.0,
        },
        Filter::Sharpen { amount: 0.5 },
        Filter::ImageMask {
            path: std::path::PathBuf::new(),
            invert: false,
            keep_alpha: true,
        },
        Filter::RenderDelay { frames: 2 },
    ]
}

fn filter_name(filter: &Filter) -> &'static str {
    match filter {
        Filter::ColorCorrection { .. } => "Color Correction",
        Filter::ChromaKey { .. } => "Chroma Key",
        Filter::LumaKey { .. } => "Luma Key",
        Filter::ColorKey { .. } => "Color Key",
        Filter::CropPad { .. } => "Crop / Pad",
        Filter::Scale { .. } => "Scale / Aspect Ratio",
        Filter::Scroll { .. } => "Scroll",
        Filter::Sharpen { .. } => "Sharpen",
        Filter::ImageMask { .. } => "Image Mask",
        Filter::RenderDelay { .. } => "Render Delay",
    }
}

fn edit_filter(ui: &mut egui::Ui, mut filter: Filter) -> Option<Filter> {
    let mut changed = false;
    ui.spacing_mut().slider_width = 150.0;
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
                .add(egui::Slider::new(brightness, -0.5..=0.5).text("Brightness"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(contrast, 0.0..=2.5).text("Contrast"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(saturation, 0.0..=3.0).text("Saturation"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(gamma, 0.2..=3.0).text("Gamma"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(hue_shift, -180.0..=180.0).text("Hue"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(opacity, 0.0..=1.0).text("Opacity"))
                .changed();
        }
        Filter::ChromaKey {
            key,
            similarity,
            smoothness,
            spill,
        } => {
            changed |= color_edit(ui, "Key colour", key);
            changed |= ui
                .add(egui::Slider::new(similarity, 0.0..=1.0).text("Similarity"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(smoothness, 0.0..=0.5).text("Smoothness"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(spill, 0.0..=1.0).text("Spill"))
                .changed();
        }
        Filter::LumaKey {
            min,
            max,
            smoothness,
        } => {
            changed |= ui.add(egui::Slider::new(min, 0.0..=1.0).text("Min")).changed();
            changed |= ui.add(egui::Slider::new(max, 0.0..=1.0).text("Max")).changed();
            changed |= ui
                .add(egui::Slider::new(smoothness, 0.0..=0.5).text("Smoothness"))
                .changed();
        }
        Filter::ColorKey { color, similarity } => {
            changed |= color_edit(ui, "Colour", color);
            changed |= ui
                .add(egui::Slider::new(similarity, 0.0..=1.0).text("Similarity"))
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
                .add(egui::Slider::new(speed_x, -400.0..=400.0).text("Speed X"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(speed_y, -400.0..=400.0).text("Speed Y"))
                .changed();
        }
        Filter::Sharpen { amount } => {
            changed |= ui
                .add(egui::Slider::new(amount, 0.0..=1.0).text("Amount"))
                .changed();
        }
        Filter::ImageMask {
            invert, keep_alpha, ..
        } => {
            changed |= ui.checkbox(invert, "Invert").changed();
            changed |= ui.checkbox(keep_alpha, "Keep alpha").changed();
        }
        Filter::RenderDelay { frames } => {
            changed |= ui
                .add(egui::Slider::new(frames, 1..=30).text("Frames"))
                .changed();
        }
    }
    if changed {
        Some(filter)
    } else {
        None
    }
}

fn advanced_audio(app: &mut Studio, ctx: &egui::Context) {
    if !app.dialogs.adv_audio {
        return;
    }
    let mut open = true;
    egui::Window::new("Advanced Audio Properties")
        .open(&mut open)
        .default_size([580.0, 320.0])
        .show(ctx, |ui| {
            egui::Grid::new("adv_audio")
                .num_columns(5)
                .spacing([14.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Source", "Volume", "Pan", "Sync offset", "Mute"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    let ids: Vec<String> = app
                        .coll
                        .sources
                        .iter()
                        .filter(|s| s.is_audio())
                        .map(|s| s.id.clone())
                        .collect();
                    for id in ids {
                        if let Some(src) = app.coll.source_mut(&id) {
                            ui.label(&src.name);
                            ui.add(
                                egui::DragValue::new(&mut src.volume_db)
                                    .range(-60.0..=6.0)
                                    .suffix(" dB"),
                            );
                            ui.add(egui::Slider::new(&mut src.pan, -1.0..=1.0));
                            ui.add(egui::DragValue::new(&mut src.sync_offset_ms).suffix(" ms"));
                            ui.checkbox(&mut src.muted, "");
                            ui.end_row();
                        }
                    }
                });
        });
    app.dialogs.adv_audio = open;
}

fn rename(app: &mut Studio, ctx: &egui::Context) {
    let Some(target) = app.dialogs.rename.clone() else {
        return;
    };
    let mut open = true;
    egui::Window::new("Rename")
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let resp = ui.text_edit_singleline(&mut app.dialogs.rename_text);
            if !resp.has_focus() {
                resp.request_focus();
            }
            if ui.button("OK").clicked() {
                let name = app.dialogs.rename_text.clone();
                match &target {
                    RenameTarget::Scene(i) => {
                        app.snapshot();
                        let mut old = None;
                        if let Some(scene) = app.coll.scenes.get_mut(*i) {
                            old = Some(scene.name.clone());
                            scene.name = name.clone();
                        }
                        if let Some(old) = old {
                            if app.coll.active_scene == old {
                                app.coll.active_scene = name.clone();
                            }
                            if app.live == old {
                                app.live = name.clone();
                            }
                        }
                    }
                    RenameTarget::Source(id) => {
                        app.snapshot();
                        if let Some(src) = app.coll.source_mut(id) {
                            src.name = name.clone();
                        }
                        if let Some(scene) = app.coll.scenes.get_mut(app.editing) {
                            for item in &mut scene.items {
                                if &item.source == id {
                                    item.name = name.clone();
                                }
                            }
                        }
                    }
                }
                app.dialogs.rename = None;
            }
        });
    if !open {
        app.dialogs.rename = None;
    }
}

fn about(app: &mut Studio, ctx: &egui::Context) {
    if !app.dialogs.about {
        return;
    }
    let mut open = true;
    egui::Window::new("About RRS")
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.heading("RRS — Rust Recording Studio");
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
            ui.add_space(6.0);
            ui.label(
                "A from-scratch recording studio in Rust: scenes, sources, \
                 transforms, filters, transitions, an audio mixer, MP4 recording \
                 and RTMP streaming.",
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Layout, palette and wording follow OBS Studio (GPL-2.0).")
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
            );
        });
    app.dialogs.about = open;
}
