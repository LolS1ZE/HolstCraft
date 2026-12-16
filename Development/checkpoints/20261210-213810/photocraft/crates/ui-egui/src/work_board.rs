//! Local work board. Documents and paint tools remain PhotoCraft's; only placement and camera
//! belong to this module. Preview workers never mutate the editing session.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use egui::{Color32, Pos2, Rect, Sense, TextureHandle, Vec2};
use photocraft_doc::Document;

use crate::{PhotocraftApp, canvas, i18n};

mod project;
use project::{Loaded, Placement, load_project, save_project};

struct Preview {
    revision: u64,
    textures: Vec<TextureHandle>,
    used: u64,
}

type PreviewResult = (u64, u64, Vec<photocraft_raster::Rgba8Image>);

pub(crate) struct Board {
    pub enabled: bool,
    placements: Vec<Placement>,
    camera: Vec2,
    zoom: f32,
    editing: Option<u64>,
    previews: HashMap<u64, Preview>,
    preview_job: Option<mpsc::Receiver<PreviewResult>>,
    save_job: Option<mpsc::Receiver<Result<String, String>>>,
    load_job: Option<mpsc::Receiver<Result<Loaded, String>>>,
    project_path: String,
    message: String,
    tick: u64,
    area: Rect,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            enabled: std::env::var("BOARDCRAFT_BOARD").is_ok_and(|value| value == "1"),
            placements: Vec::new(),
            camera: egui::vec2(80.0, 100.0),
            zoom: 1.0,
            editing: None,
            previews: HashMap::new(),
            preview_job: None,
            save_job: None,
            load_job: None,
            project_path: std::env::var("BOARDCRAFT_PROJECT").unwrap_or_else(|_| "board-project".into()),
            message: String::new(),
            tick: 0,
            area: Rect::NOTHING,
        }
    }
}

impl Board {
    fn sync(&mut self, app: &PhotocraftApp) {
        let docs = app.session.documents();
        self.placements.retain(|p| docs.iter().any(|d| d.doc.id.0 == p.id));
        self.previews.retain(|id, _| self.placements.iter().any(|p| p.id == *id));
        for doc in docs {
            if !self.placements.iter().any(|p| p.id == doc.doc.id.0) {
                let i = self.placements.len();
                self.placements.push(Placement { id: doc.doc.id.0, position: [(i % 3) as f32 * 440.0, (i / 3) as f32 * 460.0], width: 360.0 });
            }
        }
        if self.editing.is_some_and(|id| !self.placements.iter().any(|p| p.id == id)) {
            self.editing = None;
        }
        if self.editing.is_some_and(|id| app.session.active().is_none_or(|d| d.doc.id.0 != id)) {
            self.editing = None;
        }
    }

    fn busy(&self) -> bool {
        self.save_job.is_some() || self.load_job.is_some()
    }

    fn poll(&mut self, app: &mut PhotocraftApp, ctx: &egui::Context) {
        if let Some(rx) = &self.preview_job {
            match rx.try_recv() {
                Ok((id, revision, images)) => {
                    let textures = images
                        .into_iter()
                        .enumerate()
                        .map(|(level, image)| {
                            ctx.load_texture(
                                format!("board-{id}-{revision}-{level}"),
                                egui::ColorImage::from_rgba_unmultiplied([image.width as usize, image.height as usize], &image.pixels),
                                egui::TextureOptions::LINEAR,
                            )
                        })
                        .collect();
                    self.previews.insert(id, Preview { revision, textures, used: self.tick });
                    self.preview_job = None;
                    while self.previews.len() > 24 {
                        let oldest = self.previews.iter().min_by_key(|(_, p)| p.used).map(|(id, _)| *id);
                        if let Some(oldest) = oldest {
                            self.previews.remove(&oldest);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = i18n::t("Preview generation failed").into();
                    self.preview_job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.save_job {
            match rx.try_recv() {
                Ok(result) => {
                    self.message = result.unwrap_or_else(|e| e);
                    self.save_job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = i18n::t("Project save failed").into();
                    self.save_job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.load_job {
            match rx.try_recv() {
                Ok(result) => {
                    self.load_job = None;
                    match result {
                        Ok((project, docs, warnings)) => {
                            for (entry, document) in project.documents.iter().zip(docs) {
                                let idx = app.session.add_document(document, None);
                                let id = app.session.documents()[idx].doc.id.0;
                                self.placements.push(Placement { id, position: entry.position, width: entry.width });
                            }
                            app.sync_views();
                            self.camera = egui::vec2(project.camera[0], project.camera[1]);
                            self.zoom = project.zoom;
                            self.message = if warnings.is_empty() { i18n::t("Project opened").into() } else { warnings.join("; ") };
                        }
                        Err(error) => self.message = error,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = i18n::t("Project open failed").into();
                    self.load_job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.preview_job.is_some() || self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn request_preview(&mut self, document: Arc<Document>, revision: u64, ctx: &egui::Context) {
        if self.preview_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.preview_job = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let images = [64, 256, 1024].into_iter().map(|side| photocraft_compose::thumbnail(&document, side)).collect();
            let _ = tx.send((document.id.0, revision, images));
            ctx.request_repaint();
        });
    }

    fn save(&mut self, app: &PhotocraftApp, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let folder = PathBuf::from(self.project_path.trim());
        if folder.as_os_str().is_empty() {
            self.message = i18n::t("Enter a project folder").into();
            return;
        }
        let snapshots: Vec<_> =
            app.session.documents().iter().filter_map(|st| self.placements.iter().find(|p| p.id == st.doc.id.0).map(|p| (p.clone(), st.doc.clone()))).collect();
        let camera = [self.camera.x, self.camera.y];
        let zoom = self.zoom;
        let (tx, rx) = mpsc::channel();
        self.save_job = Some(rx);
        self.message = i18n::t("Saving project snapshot…").into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = save_project(&folder, camera, zoom, snapshots);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn load(&mut self, app: &PhotocraftApp, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        if !app.session.documents().is_empty() {
            self.message = i18n::t("Close the open documents before opening a project").into();
            return;
        }
        let folder = PathBuf::from(self.project_path.trim());
        let (tx, rx) = mpsc::channel();
        self.load_job = Some(rx);
        self.message = i18n::t("Opening project…").into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(load_project(&folder));
            ctx.request_repaint();
        });
    }
}

pub(crate) fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let mut board = std::mem::take(&mut app.work_board);
    app.work_board.enabled = true;
    board.tick = board.tick.wrapping_add(1);
    board.poll(app, &ctx);
    board.sync(app);
    let mut fit = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong(i18n::t("Work board"));
        if ui.button(i18n::t("Import files…")).clicked() {
            if let Err(e) = app.open_dialog_file() {
                board.message = e;
            }
        }
        if ui.button(i18n::t("New work")).clicked() {
            if let Err(e) = app.run("file.new", serde_json::json!({"width": 1200, "height": 900, "background": "white"})) {
                board.message = e;
            }
        }
        if ui.button(i18n::t("Fit all")).clicked() {
            fit = true;
        }
        ui.label(format!("{:.0}%", board.zoom * 100.0));
        if board.editing.is_some() && ui.button(i18n::t("Finish editing")).clicked() {
            crate::type_tool::commit(app);
            board.editing = None;
        }
        if board.editing.is_none() && app.session.active().is_some() && ui.button(i18n::t("Edit selected work")).clicked() {
            board.editing = app.session.active().map(|d| d.doc.id.0);
        }
    });
    ui.horizontal(|ui| {
        ui.label(i18n::t("Project folder"));
        ui.add(egui::TextEdit::singleline(&mut board.project_path).desired_width(240.0));
        if ui.add_enabled(!board.busy(), egui::Button::new(i18n::t("Save board"))).clicked() {
            board.save(app, &ctx);
        }
        if ui.add_enabled(!board.busy(), egui::Button::new(i18n::t("Open board"))).clicked() {
            board.load(app, &ctx);
        }
    });
    if let Some(selected) = app.session.active().map(|d| d.doc.id.0)
        && let Some(placement) = board.placements.iter_mut().find(|p| p.id == selected)
    {
        ui.horizontal(|ui| {
            ui.label(i18n::t("Position"));
            ui.add(egui::DragValue::new(&mut placement.position[0]).prefix("X ").range(-1_000_000.0..=1_000_000.0));
            ui.add(egui::DragValue::new(&mut placement.position[1]).prefix("Y ").range(-1_000_000.0..=1_000_000.0));
            ui.label(i18n::t("Board width"));
            ui.add(egui::DragValue::new(&mut placement.width).range(20.0..=10_000.0));
        });
    }
    if !board.message.is_empty() {
        ui.label(&board.message);
    }
    ui.label(i18n::t("Double-click a work to edit. Middle mouse or Space + drag to pan. Wheel to zoom. Escape to leave editing."));
    ui.separator();
    let area = ui.available_rect_before_wrap();
    board.area = area;
    let _response = ui.allocate_rect(area, Sense::click_and_drag());
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !app.dialog_open() {
        crate::type_tool::commit(app);
        board.editing = None;
    }
    if !app.dialog_open() {
        let (space, delta, pointer, scroll) = ctx.input(|i| (i.key_down(egui::Key::Space), i.pointer.delta(), i.pointer.hover_pos(), i.smooth_scroll_delta.y));
        let panning =
            (ctx.input(|i| i.pointer.middle_down()) || (space && ctx.input(|i| i.pointer.primary_down()))) && pointer.is_some_and(|p| area.contains(p));
        if panning {
            board.camera += delta;
        }
        if let Some(pointer) = pointer.filter(|p| area.contains(*p)) {
            if scroll != 0.0 {
                let before = board.zoom;
                board.zoom = (board.zoom * (scroll * 0.002).exp()).clamp(0.02, 8.0);
                let anchor = pointer - area.min;
                board.camera = anchor - (anchor - board.camera) * (board.zoom / before);
                ctx.input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                    i.raw.events.retain(|event| !matches!(event, egui::Event::MouseWheel { .. }));
                });
            }
        }
    }
    if fit && !board.placements.is_empty() {
        let bounds = board
            .placements
            .iter()
            .filter_map(|p| {
                let doc = app.session.documents().iter().find(|d| d.doc.id.0 == p.id)?;
                let height = p.width * doc.doc.size.height as f32 / doc.doc.size.width.max(1) as f32;
                Some(Rect::from_min_size(Pos2::new(p.position[0], p.position[1]), egui::vec2(p.width, height + 40.0)))
            })
            .reduce(|a, b| a.union(b));
        if let Some(bounds) = bounds {
            board.zoom = ((area.width() - 80.0) / bounds.width().max(1.0)).min((area.height() - 80.0) / bounds.height().max(1.0)).clamp(0.02, 8.0);
            board.camera = area.size() * 0.5 - bounds.center().to_vec2() * board.zoom;
        }
    }
    let grid = 40.0 * board.zoom.max(0.5);
    let grid_color = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let origin = area.min + board.camera;
    let mut x = area.left() + (origin.x - area.left()).rem_euclid(grid);
    while x < area.right() {
        let mut y = area.top() + (origin.y - area.top()).rem_euclid(grid);
        while y < area.bottom() {
            painter.circle_filled(Pos2::new(x, y), 1.0, grid_color);
            y += grid;
        }
        x += grid;
    }
    if board.placements.is_empty() {
        painter.text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            i18n::t("Drop PSD or images here, or create a new work"),
            egui::FontId::proportional(20.0),
            ui.visuals().text_color(),
        );
    }
    let mut active_canvas = None;
    for n in 0..board.placements.len() {
        let placement = board.placements[n].clone();
        let Some(idx) = app.session.documents().iter().position(|d| d.doc.id.0 == placement.id) else { continue };
        let state = &app.session.documents()[idx];
        let doc = state.doc.clone();
        let revision = state.pixel_revision;
        let size = egui::vec2(placement.width, placement.width * doc.size.height as f32 / doc.size.width.max(1) as f32);
        let rect = Rect::from_min_size(origin + egui::vec2(placement.position[0], placement.position[1]) * board.zoom, size * board.zoom);
        if !rect.expand(40.0).intersects(area) {
            continue;
        }
        let selected = app.session.active_index() == Some(idx);
        let editing = board.editing == Some(placement.id) && selected;
        painter.rect_filled(rect, 0.0, Color32::from_gray(200));
        if !editing {
            let stale = board.previews.get(&placement.id).is_none_or(|p| p.revision != revision);
            if stale {
                board.request_preview(doc.clone(), revision, &ctx);
            }
            if let Some(preview) = board.previews.get_mut(&placement.id) {
                preview.used = board.tick;
                let level = if rect.width().max(rect.height()) < 80.0 {
                    0
                } else if rect.width().max(rect.height()) < 320.0 {
                    1
                } else {
                    2
                };
                if let Some(texture) = preview.textures.get(level) {
                    painter.image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
            }
        }
        let title_rect = Rect::from_min_size(rect.min - egui::vec2(0.0, 28.0), egui::vec2(rect.width().max(60.0), 26.0));
        if title_rect.intersects(area) {
            let title = ui.put(title_rect.intersect(area), egui::Button::new(&doc.name).selected(selected).sense(Sense::click_and_drag()));
            if title.clicked() {
                app.session.set_active(idx);
                board.editing = None;
            }
            if title.double_clicked() {
                app.session.set_active(idx);
                board.editing = Some(placement.id);
            }
            if title.dragged() && !ctx.input(|i| i.key_down(egui::Key::Space)) {
                board.editing = None;
                let delta = ctx.input(|i| i.pointer.delta()) / board.zoom;
                board.placements[n].position[0] += delta.x;
                board.placements[n].position[1] += delta.y;
            }
        }
        if !editing && rect.intersects(area) {
            let hit = ui.interact(rect.intersect(area), ui.scope_id().with(("board-work", placement.id)), Sense::click_and_drag());
            hit.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &doc.name));
            if hit.clicked() {
                app.session.set_active(idx);
                board.editing = None;
            }
            if hit.double_clicked() {
                app.session.set_active(idx);
                board.editing = Some(placement.id);
            }
            if hit.dragged() && !ctx.input(|i| i.key_down(egui::Key::Space)) {
                app.session.set_active(idx);
                let delta = ctx.input(|i| i.pointer.delta()) / board.zoom;
                board.placements[n].position[0] += delta.x;
                board.placements[n].position[1] += delta.y;
            }
        } else if editing && rect.intersects(area) {
            active_canvas = Some((idx, rect, doc));
        }
        if selected {
            painter.rect_stroke(rect.expand(2.0), 0.0, egui::Stroke::new(2.0, ui.visuals().selection.stroke.color), egui::StrokeKind::Outside);
        }
    }
    if let Some((idx, rect, doc)) = active_canvas {
        let mut view = app.ui.views.get(idx).cloned().unwrap_or_default();
        view.zoom = rect.width() / doc.size.width.max(1) as f32 * ctx.pixels_per_point();
        view.center = [doc.size.width as f32 * 0.5, doc.size.height as f32 * 0.5];
        view.doc_size = [doc.size.width, doc.size.height];
        view.rotation = 0.0;
        view.clear_pending();
        view.zoom_animating = false;
        app.last_canvas_rect = rect;
        app.last_canvas_layer = ui.layer_id();
        app.drop_canvas_rect = Some(rect.intersect(area));
        // Restrict tools and paint to this frame, while the other documents remain visible.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt("board-editor"));
        child.set_clip_rect(rect.intersect(area));
        if ctx.input(|i| i.key_down(egui::Key::Space) || i.pointer.middle_down()) {
            child.disable();
        }
        let (view, _) = canvas::canvas_view(app, &mut child, canvas::document_display::CanvasHost::main(idx), rect, view, true);
        if let Some(stored) = app.ui.views.get_mut(idx) {
            *stored = view;
        }
    } else {
        app.drop_canvas_rect = None;
        app.ui.task_bar_shown = None;
    }
    app.work_board = board;
}

pub(crate) fn inspect(app: &PhotocraftApp) -> serde_json::Value {
    let board = &app.work_board;
    let works: Vec<_> = board
        .placements
        .iter()
        .filter_map(|placement| {
            let state = app.session.documents().iter().find(|d| d.doc.id.0 == placement.id)?;
            let size = egui::vec2(placement.width, placement.width * state.doc.size.height as f32 / state.doc.size.width.max(1) as f32);
            let origin = board.area.min + board.camera + egui::vec2(placement.position[0], placement.position[1]) * board.zoom;
            let rect = Rect::from_min_size(origin, size * board.zoom);
            Some(serde_json::json!({"id":placement.id,"name":state.doc.name,"position":placement.position,"width":placement.width,
            "rect":[rect.left(),rect.top(),rect.right(),rect.bottom()],"revision":state.revision,"layers":state.doc.layers.len()}))
        })
        .collect();
    serde_json::json!({"enabled":board.enabled,"editing":board.editing,"zoom":board.zoom,"camera":[board.camera.x,board.camera.y],
        "previewCount":board.previews.len(),"busy":board.busy(),"message":board.message,"works":works})
}
