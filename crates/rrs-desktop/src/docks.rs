//! The five docks and the canvas, drawn the way OBS lays them out.

use crate::app::{SourceType, Studio};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use rrs_core::scene::SceneItem;

pub fn scenes(app: &mut Studio, ui: &mut egui::Ui) {
    theme::dock_header(ui, "Scenes");
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        if icons::button(ui, Icon::Plus, "Add Scene").clicked() {
            app.add_scene();
        }
        if icons::button(ui, Icon::Duplicate, "Duplicate Scene").clicked() {
            app.duplicate_scene();
        }
        if icons::button(ui, Icon::Minus, "Remove Scene").clicked() {
            app.remove_scene();
        }
        ui.add_space(4.0);
        if icons::button(ui, Icon::Up, "Move Scene Up").clicked() {
            app.move_scene(-1);
        }
        if icons::button(ui, Icon::Down, "Move Scene Down").clicked() {
            app.move_scene(1);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let icon = if app.grid_mode { Icon::List } else { Icon::Grid };
            if icons::button(ui, icon, "Scene List Mode").clicked() {
                app.grid_mode = !app.grid_mode;
            }
        });
    });
    ui.add_space(2.0);

    let grid = app.grid_mode;
    let names: Vec<String> = app.coll.scenes.iter().map(|s| s.name.clone()).collect();
    let mut clicked = None;
    let mut rename = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                let resp = scene_row(ui, name, i == app.editing, grid);
                if resp.clicked() {
                    clicked = Some(i);
                }
                if resp.double_clicked() {
                    rename = Some((i, name.clone()));
                }
            }
        });
    if let Some((i, name)) = rename {
        app.dialogs.rename = Some(crate::app::RenameTarget::Scene(i));
        app.dialogs.rename_text = name;
    }
    if let Some(i) = clicked {
        app.select_scene(i);
    }
}

fn scene_row(ui: &mut egui::Ui, name: &str, selected: bool, grid: bool) -> egui::Response {
    let height = if grid { 54.0 } else { 24.0 };
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    let bg = if selected {
        theme::PRIMARY
    } else if resp.hovered() {
        theme::GREY3
    } else {
        theme::BG_BASE
    };
    ui.painter().rect_filled(rect, 2.0, bg);
    if grid {
        let thumb =
            egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), egui::vec2(64.0, 42.0));
        ui.painter().rect_filled(thumb, 2.0, theme::BG_PREVIEW);
        ui.painter()
            .rect_stroke(thumb, 2.0, egui::Stroke::new(1.0, theme::GREY4));
        ui.painter().text(
            egui::pos2(thumb.max.x + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(13.0),
            theme::TEXT,
        );
    } else {
        ui.painter().text(
            egui::pos2(rect.min.x + 10.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(13.0),
            theme::TEXT,
        );
    }
    resp
}

pub fn sources(app: &mut Studio, ui: &mut egui::Ui) {
    theme::dock_header(ui, "Sources");
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.menu_button("+", |ui| {
            for (kind, label) in [
                (SourceType::Color, "Color Source"),
                (SourceType::Gradient, "Gradient Source"),
                (SourceType::Image, "Image"),
                (SourceType::Text, "Text (GDI+)"),
                (SourceType::ScreenCapture, "Screen Capture"),
                (SourceType::Camera, "Video Capture Device"),
                (SourceType::TestPattern, "Test Pattern"),
                (SourceType::Scene, "Scene"),
                (SourceType::Audio, "Audio Input Capture"),
            ] {
                if ui.button(label).clicked() {
                    app.add_source(kind);
                    ui.close_menu();
                }
            }
        })
        .response
        .on_hover_text("Add Source");
        if icons::button(ui, Icon::Minus, "Remove selected source").clicked() {
            app.remove_item();
        }
        if icons::button(ui, Icon::Up, "Move source up").clicked() {
            app.move_item(1);
        }
        if icons::button(ui, Icon::Down, "Move source down").clicked() {
            app.move_item(-1);
        }
        ui.add_space(4.0);
        if icons::button(ui, Icon::Gear, "Source properties").clicked() {
            app.dialogs.properties = true;
        }
        if icons::button(ui, Icon::Filter, "Source filters").clicked() {
            app.dialogs.filters = true;
        }
    });
    ui.add_space(2.0);

    let items: Vec<SceneItem> = app
        .scene()
        .map(|s| s.items_top_down().cloned().collect())
        .unwrap_or_default();
    let types: Vec<(&'static str, String)> = items
        .iter()
        .map(|item| match app.coll.source(&item.source) {
            Some(s) => (s.type_name(), s.name.clone()),
            None => ("Source", item.source.clone()),
        })
        .collect();
    let mut clicked: Option<String> = None;
    let mut open_props: Option<String> = None;
    let mut toggle_vis: Option<String> = None;
    let mut toggle_lock: Option<String> = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if items.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("No sources yet — press + to add one")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
            }
            for (item, (type_name, source_name)) in items.iter().zip(types.iter()) {
                let selected = app.item_id.as_deref() == Some(item.id.as_str());
                let row = source_row(ui, item, source_name, type_name, selected);
                if row.response.clicked() {
                    clicked = Some(item.id.clone());
                }
                if row.response.double_clicked() {
                    open_props = Some(item.id.clone());
                }
                match row.extra {
                    Some(Extra::Visible) => toggle_vis = Some(item.id.clone()),
                    Some(Extra::Locked) => toggle_lock = Some(item.id.clone()),
                    None => {}
                }
            }
        });
    if let Some(id) = clicked {
        app.item_id = Some(id);
    }
    if let Some(id) = open_props {
        app.item_id = Some(id);
        app.dialogs.properties = true;
    }
    if let Some(id) = toggle_vis {
        app.toggle_visible(&id);
    }
    if let Some(id) = toggle_lock {
        app.toggle_locked(&id);
    }
}

#[derive(PartialEq, Eq)]
pub enum Extra {
    Visible,
    Locked,
}

pub struct SourceRow {
    pub response: egui::Response,
    pub extra: Option<Extra>,
}

fn source_row(
    ui: &mut egui::Ui,
    item: &SceneItem,
    source_name: &str,
    type_name: &str,
    selected: bool,
) -> SourceRow {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::click());
    let bg = if selected {
        theme::PRIMARY
    } else if resp.hovered() {
        theme::GREY3
    } else {
        theme::BG_BASE
    };
    ui.painter().rect_filled(rect, 2.0, bg);

    let eye = egui::Rect::from_min_size(rect.min + egui::vec2(4.0, 4.0), egui::vec2(16.0, 16.0));
    let lock = egui::Rect::from_min_size(rect.min + egui::vec2(22.0, 4.0), egui::vec2(16.0, 16.0));
    let eye_resp = ui.interact(eye, resp.id.with("eye"), egui::Sense::click());
    let lock_resp = ui.interact(lock, resp.id.with("lock"), egui::Sense::click());

    icons::eye(ui, eye, item.visible);
    icons::lock(ui, lock, item.locked);
    let label = if item.name.is_empty() {
        source_name.to_string()
    } else {
        item.name.clone()
    };
    ui.painter().text(
        egui::pos2(rect.min.x + 44.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &label,
        egui::FontId::proportional(13.0),
        if item.visible {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        },
    );
    ui.painter().text(
        egui::pos2(rect.max.x - 6.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        type_name,
        egui::FontId::proportional(10.5),
        if selected {
            Color32::from_rgb(220, 226, 245)
        } else {
            theme::TEXT_MUTED
        },
    );
    let extra = if eye_resp.clicked() {
        Some(Extra::Visible)
    } else if lock_resp.clicked() {
        Some(Extra::Locked)
    } else {
        None
    };
    SourceRow {
        response: resp,
        extra,
    }
}

pub fn mixer(app: &mut Studio, ui: &mut egui::Ui) {
    theme::dock_header(ui, "Audio Mixer");
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(2.0);
            let rows: Vec<(String, String, bool, f32, f32)> = app
                .coll
                .sources
                .iter()
                .filter(|s| s.is_audio())
                .map(|s| {
                    let level = app
                        .meters
                        .iter()
                        .find(|(sid, _)| sid == &s.id)
                        .map(|(_, l)| *l)
                        .unwrap_or(0.0);
                    (s.id.clone(), s.name.clone(), s.muted, s.volume_db, level)
                })
                .collect();
            if rows.is_empty() {
                ui.label(
                    RichText::new("No audio sources in this collection")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
            }
            for (id, name, muted, db, level) in rows {
                ui.horizontal(|ui| {
                    let mute = ui.add(
                        egui::Button::new(RichText::new(if muted { "M" } else { "◍" }).size(12.0))
                            .min_size(egui::vec2(22.0, 20.0)),
                    );
                    if mute.clicked() {
                        if let Some(src) = app.coll.source_mut(&id) {
                            src.muted = !src.muted;
                        }
                    }
                    ui.add_sized(
                        [96.0, 20.0],
                        egui::Label::new(RichText::new(truncate(&name, 14)).size(11.5)),
                    );
                    let mut value = db;
                    let slider = ui.add(
                        egui::Slider::new(&mut value, -60.0..=0.0)
                            .show_value(false)
                            .clamping(egui::SliderClamping::Always),
                    );
                    if slider.changed() {
                        if let Some(src) = app.coll.source_mut(&id) {
                            src.volume_db = value;
                        }
                    }
                    ui.label(
                        RichText::new(if value <= -60.0 {
                            "-∞ dB".to_string()
                        } else {
                            format!("{value:.1} dB")
                        })
                        .size(10.5)
                        .color(theme::TEXT_MUTED),
                    );
                    meter(ui, level);
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut app.tone, "Test tone");
                ui.label(
                    RichText::new("drives the meters and the mix")
                        .size(10.5)
                        .color(theme::TEXT_MUTED),
                );
            });
        });
}

fn meter(ui: &mut egui::Ui, level: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(56.0, 8.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 1.0, theme::BG_PREVIEW);
    let clamped = level.clamp(0.0, 1.0);
    let color = if clamped > 0.95 {
        theme::RED
    } else if clamped > 0.75 {
        theme::YELLOW
    } else {
        theme::GREEN
    };
    let mut fill = rect;
    fill.set_width(rect.width() * clamped);
    ui.painter().rect_filled(fill, 1.0, color);
}

pub fn transitions(app: &mut Studio, ui: &mut egui::Ui) {
    theme::dock_header(ui, "Scene Transitions");
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        let current = app.transition_name();
        egui::ComboBox::from_id_salt("transition_combo")
            .selected_text(current)
            .width((ui.available_width() - 12.0).max(60.0))
            .show_ui(ui, |ui| {
                let names: Vec<String> =
                    app.coll.transitions.iter().map(|t| t.name.clone()).collect();
                for (i, name) in names.iter().enumerate() {
                    if ui.selectable_label(i == app.transition_index, name).clicked() {
                        app.transition_index = i;
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Duration").size(11.5).color(theme::TEXT_MUTED));
        let mut ms = app.transition_ms();
        let resp = ui.add(
            egui::DragValue::new(&mut ms)
                .range(0..=20_000)
                .suffix(" ms")
                .speed(10.0),
        );
        if resp.changed() {
            if let Some(t) = app.coll.transitions.get_mut(app.transition_index) {
                t.duration_ms = ms;
            }
        }
    });
    ui.horizontal(|ui| {
        if icons::button(ui, Icon::Plus, "Add configurable transition").clicked() {
            app.snapshot();
            let n = app.coll.transitions.len() + 1;
            let mut t = rrs_core::transition::Transition::fade(500);
            t.name = format!("Fade {n}");
            app.coll.transitions.push(t);
            app.transition_index = app.coll.transitions.len() - 1;
        }
        if icons::button(ui, Icon::Minus, "Remove transition").clicked()
            && app.coll.transitions.len() > 1
        {
            app.snapshot();
            app.coll.transitions.remove(app.transition_index);
            app.transition_index = app.transition_index.min(app.coll.transitions.len() - 1);
        }
        if icons::button(ui, Icon::Gear, "Transition properties").clicked() {
            app.say("Transition properties: edit Duration above");
        }
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!("{:.2}s", app.transition_ms() as f32 / 1000.0))
            .size(10.5)
            .color(theme::TEXT_MUTED),
    );
}

pub fn controls(app: &mut Studio, ui: &mut egui::Ui) {
    theme::dock_header(ui, "Controls");
    ui.add_space(4.0);
    let w = (ui.available_width() - 10.0).max(80.0);
    let recording = app.recorder.is_some();
    let streaming = app.streamer.is_some();
    let stream_label = if streaming {
        "Stop Streaming"
    } else {
        "Start Streaming"
    };
    if ui
        .add_sized([w, 26.0], egui::Button::new(stream_label))
        .clicked()
    {
        if streaming {
            app.stop_streaming();
        } else {
            app.start_streaming();
        }
    }
    let rec_label = if recording {
        "Stop Recording"
    } else {
        "Start Recording"
    };
    let rec_btn = egui::Button::new(RichText::new(rec_label).color(if recording {
        theme::RED
    } else {
        theme::TEXT
    }));
    if ui.add_sized([w, 26.0], rec_btn).clicked() {
        if recording {
            app.stop_recording();
        } else {
            app.start_recording();
        }
    }
    if ui
        .add_sized([w, 26.0], egui::Button::new("Start Virtual Camera"))
        .on_hover_text("Needs the v4l2loopback kernel module")
        .clicked()
    {
        app.say("Virtual camera output is not available on this build");
    }
    let studio_label = if app.studio_mode {
        "Studio Mode (on)"
    } else {
        "Studio Mode"
    };
    if ui
        .add_sized([w, 26.0], egui::Button::new(studio_label))
        .clicked()
    {
        app.studio_mode = !app.studio_mode;
        if !app.studio_mode {
            app.live = app.scene_name();
        }
    }
    if ui.add_sized([w, 26.0], egui::Button::new("Settings")).clicked() {
        app.dialogs.settings = true;
    }
}

pub fn preview(app: &mut Studio, ui: &mut egui::Ui) {
    let full = ui.available_rect_before_wrap();
    let footer = if app.show_source_toolbar { 28.0 } else { 0.0 };
    let area = egui::Rect::from_min_max(
        full.min + egui::vec2(6.0, 6.0),
        egui::pos2(full.max.x - 6.0, (full.max.y - footer - 6.0).max(full.min.y + 40.0)),
    );
    if app.studio_mode {
        let gap = 30.0;
        let half = ((area.width() - gap) * 0.5).max(40.0);
        let left = egui::Rect::from_min_size(area.min, egui::vec2(half, area.height()));
        let right = egui::Rect::from_min_size(
            egui::pos2(area.min.x + half + gap, area.min.y),
            egui::vec2(half, area.height()),
        );
        draw_canvas(app, ui, left, false, "Preview");
        draw_canvas(app, ui, right, true, "Program");
        let mid = egui::Rect::from_center_size(
            egui::pos2(area.center().x, area.center().y),
            egui::vec2(gap - 6.0, 120.0),
        );
        transition_button(app, ui, mid);
    } else {
        draw_canvas(app, ui, area, true, "");
    }
    if footer > 0.0 {
        let rect = egui::Rect::from_min_max(
            egui::pos2(full.min.x, full.max.y - footer),
            full.max,
        );
        source_toolbar(app, ui, rect);
    }
}

fn transition_button(app: &mut Studio, ui: &mut egui::Ui, rect: egui::Rect) {
    let resp = ui.interact(rect, ui.id().with("transition_btn"), egui::Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        theme::PRIMARY
    } else if resp.hovered() {
        theme::GREY3
    } else {
        theme::GREY2
    };
    ui.painter().rect_filled(rect, 3.0, bg);
    let c = rect.center();
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(c.x - 5.0, c.y - 8.0),
            egui::pos2(c.x + 6.0, c.y),
            egui::pos2(c.x - 5.0, c.y + 8.0),
        ],
        theme::TEXT,
        egui::Stroke::NONE,
    ));
    if resp.on_hover_text("Transition").clicked() {
        app.take_transition();
    }
}

fn draw_canvas(app: &mut Studio, ui: &mut egui::Ui, area: egui::Rect, program: bool, label: &str) {
    ui.painter().rect_filled(area, 0.0, theme::BG_PREVIEW);
    let (cw, ch) = (app.coll.canvas.width as f32, app.coll.canvas.height as f32);
    let base = match app.scale {
        crate::app::PreviewScale::Fit => (area.width() / cw).min(area.height() / ch),
        crate::app::PreviewScale::Canvas => 1.0,
        crate::app::PreviewScale::Output => {
            let out = app.profile.output.video_settings(app.coll.canvas);
            out.width as f32 / cw
        }
        crate::app::PreviewScale::Manual => app.zoom,
    };
    let size = egui::vec2(cw * base, ch * base);
    let rect = egui::Rect::from_center_size(area.center(), size);
    let tex = if program {
        app.program_tex.as_ref()
    } else {
        app.preview_tex.as_ref()
    };
    match tex {
        Some(tex) => {
            ui.painter().image(
            tex.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        }
    }
    let border = if program { theme::RED } else { theme::GREY2 };
    ui.painter()
        .rect_stroke(rect, 0.0, egui::Stroke::new(1.0, border));
    if !label.is_empty() {
        ui.painter().text(
            egui::pos2(rect.min.x + 6.0, rect.min.y - 6.0),
            egui::Align2::LEFT_BOTTOM,
            label,
            egui::FontId::proportional(11.0),
            theme::TEXT_MUTED,
        );
    }
    app.preview_rect = Some(rect);
    if program && !app.lock_preview {
        canvas_interaction(app, ui, rect, base);
    }
}

fn canvas_interaction(app: &mut Studio, ui: &mut egui::Ui, rect: egui::Rect, scale: f32) {
    let resp = ui.interact(rect, ui.id().with("canvas"), egui::Sense::click_and_drag());
    let t = app.started.elapsed().as_secs_f64();
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let canvas_pos =
                egui::pos2((pos.x - rect.min.x) / scale, (pos.y - rect.min.y) / scale);
            let scene = app.scene().cloned();
            if let Some(scene) = scene {
                let mut hit = None;
                for item in scene.items_top_down() {
                    if !item.visible || item.locked {
                        continue;
                    }
                    let Some(size) = app.compositor.source_size(&app.coll, &item.source, t) else {
                        continue;
                    };
                    let dest = item
                        .transform
                        .dest_rect(size, (app.coll.canvas.width, app.coll.canvas.height));
                    if canvas_pos.x >= dest.x
                        && canvas_pos.x <= dest.x + dest.w
                        && canvas_pos.y >= dest.y
                        && canvas_pos.y <= dest.y + dest.h
                    {
                        hit = Some(item.id.clone());
                        break;
                    }
                }
                if let Some(id) = hit {
                    app.item_id = Some(id);
                    app.snapshot();
                }
            }
        }
    }
    if resp.dragged() && app.item_id.is_some() {
        let d = resp.drag_delta();
        if d != egui::Vec2::ZERO {
            app.with_item(|item| {
                item.transform.pos.x += d.x / scale;
                item.transform.pos.y += d.y / scale;
            });
        }
    }
}

fn source_toolbar(app: &mut Studio, ui: &mut egui::Ui, rect: egui::Rect) {
    ui.painter().rect_filled(rect, 0.0, theme::BG_BASE);
    let mut child = ui.child_ui(
        rect.shrink2(egui::vec2(6.0, 2.0)),
        egui::Layout::left_to_right(egui::Align::Center),
        None,
    );
    let (name, type_name) = match app.selected_item() {
        Some(item) => (
            item.name.clone(),
            app.coll
                .source(&item.source)
                .map(|s| s.type_name())
                .unwrap_or("Source"),
        ),
        None => ("No source selected".to_string(), ""),
    };
    child.label(
        RichText::new(format!("▣ {name}"))
            .size(11.5)
            .color(theme::TEXT),
    );
    if !type_name.is_empty() {
        child.label(RichText::new(type_name).size(10.5).color(theme::TEXT_MUTED));
    }
    child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui
            .add_enabled(app.item_id.is_some(), egui::Button::new("Filters"))
            .clicked()
        {
            app.dialogs.filters = true;
        }
        if ui
            .add_enabled(app.item_id.is_some(), egui::Button::new("Properties"))
            .clicked()
        {
            app.dialogs.properties = true;
        }
        if ui
            .add_enabled(app.item_id.is_some(), egui::Button::new("Transform"))
            .clicked()
        {
            app.dialogs.properties = true;
        }
    });
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
