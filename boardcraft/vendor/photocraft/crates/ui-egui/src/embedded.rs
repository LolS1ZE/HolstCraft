//! PhotoCraft tools hosted by another egui application, without PhotoCraft's window or board.
use crate::{PhotocraftApp, canvas, panels};

pub struct Editor {
    app: Box<PhotocraftApp>,
    appearance_key: Option<(String, Option<[[u8; 3]; 4]>)>,
    appearance_theme: Option<crate::theme::AppTheme>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerImage {
    pub id: u64,
    pub parent: Option<u64>,
    pub group: bool,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub protected: bool,
    pub locked: bool,
    pub generation: Option<u64>,
}

/// Immutable, copy-on-write document state. Compression may run off the UI thread.
#[derive(Clone)]
pub struct DrawingSnapshot(std::sync::Arc<photocraft_doc::Document>);

impl Editor {
    /// The host installs this same feed on the shared runtime before either UI takes input.
    pub fn pen_source(ctx: &egui::Context) -> craft::ui::runtime::pen::PenSource {
        let feed = crate::stylus::StylusFeed::of(ctx);
        feed.keep_on(ctx);
        feed.source()
    }
    pub fn pen_input(ctx: &egui::Context, sample: Option<crate::stylus::PenSample>) {
        crate::stylus::StylusFeed::of(ctx).set(sample);
    }
    /// Install before the host's first egui pass, so both runtime hook sequences start together.
    pub fn install(ctx: &egui::Context) {
        let key = egui::Id::unique("photocraft-embedded-runtime");
        if ctx.data_mut(|data| data.get_temp::<bool>(key).unwrap_or(false)) {
            return;
        }
        let dark = ctx.style_of(egui::Theme::Dark);
        let light = ctx.style_of(egui::Theme::Light);
        PhotocraftApp::setup_context(ctx, crate::theme::AppTheme::pro());
        // PhotoCraft's standalone move gate only knows its own scene. The composed board also
        // contains FigCraft's canvas, so every pointer move must reach the shared host.
        ctx.set_pointer_move_gate(None);
        ctx.set_style_of(egui::Theme::Dark, dark);
        ctx.set_style_of(egui::Theme::Light, light);
        ctx.data_mut(|data| data.insert_temp(key, true));
    }

    pub fn new(ctx: &egui::Context) -> Self {
        Self::install(ctx);
        let mut services = crate::Services::default();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let wake = ctx.clone();
            let (files, panels) = craft::dialogs::service::FileService::new(craft::dialogs::Wake::new(move || wake.request_repaint()));
            services.files = Some(std::sync::Arc::new(files));
            services.file_panels = Some(panels);
            services.import = Some(Box::new(|name, bytes, options| {
                photocraft_io::import_with_options(name, bytes, options).map(|r| (r.document, r.warnings)).map_err(|e| e.to_string())
            }));
            services.export = Some(Box::new(|doc, path, settings| {
                photocraft_io::export(doc, path, &settings.io_options()).map(|r| (r.bytes, r.warnings)).map_err(|e| e.to_string())
            }));
            services.write = Some(Box::new(|path, bytes| photocraft_format::atomic_write(std::path::Path::new(path), bytes).map_err(|e| e.to_string())));
            services.write_new =
                Some(Box::new(|path, bytes| photocraft_format::write_export_noreplace(std::path::Path::new(path), bytes).map_err(|e| e.to_string())));
        }
        let mut app = PhotocraftApp::with_context(ctx.clone(), photocraft_engine::Session::new(), services);
        app.work_board.enabled = false;
        app.embedded = true;
        app.ui.panels.context_task_bar = false;
        crate::tool_memory::select(&mut app, crate::state::Tool::Brush);
        Self { app, appearance_key: None, appearance_theme: None }
    }

    pub fn create(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.app.run("file.new", serde_json::json!({"width":width,"height":height,"background":"transparent"}))?;
        self.app.sync_views();
        Ok(())
    }

    pub fn import(&mut self, bytes: &[u8]) -> Result<Vec<String>, String> {
        // This is a stored document belonging to the host frame, not an external import.
        // Preserve native ids: Design mirrors and the Background refer to those ids.
        let document = photocraft_format::load_from_bytes(bytes).map_err(|e| e.to_string())?;
        self.app.session.add_document(document, None);
        self.app.sync_views();
        Ok(Vec::new())
    }

    pub fn import_named(&mut self, name: &str, bytes: &[u8]) -> Result<Vec<String>, String> {
        let imported = photocraft_io::import(name, bytes).map_err(|e| e.to_string())?;
        self.app.session.add_document(imported.document, None);
        self.app.sync_views();
        Ok(imported.warnings)
    }

    pub fn size(&self) -> Option<[u32; 2]> {
        self.app.session.active().map(|d| [d.doc.size.width, d.doc.size.height])
    }

    pub fn command(&mut self, id: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
        self.app.run(id, params)
    }

    pub fn menu_command(&mut self, id: &str, params: serde_json::Value) -> Result<(), String> {
        let ctx = self.app.ctx().clone();
        crate::menus::invoke(&mut self.app, &ctx, id, params).map(|_| ())
    }

    pub fn open_dialogs(&self) -> usize {
        self.app.framework.dialogs.open_dialogs().len()
    }

    pub fn file_busy(&self) -> bool {
        self.app.dialog_open() || self.app.file_dialog.is_some() || self.app.session.has_jobs()
    }
    pub fn document_id(&self) -> Option<u64> {
        self.app.session.active().map(|state| state.doc.id.0)
    }

    pub fn export_copy_bytes(&self, name: &str) -> Result<(Vec<u8>, Vec<String>), String> {
        let doc = &self.app.session.active().ok_or("No raster document")?.doc;
        let export = self.app.services.export.as_ref().ok_or("Raster export service is unavailable")?;
        export(doc, name, &crate::ExportSettings::default())
    }

    /// File operations that act on the selected raster document, rather than the host board.
    pub fn file_rows(&self) -> Vec<(String, String, String, bool)> {
        crate::menus::base_rows(&self.app)
            .into_iter()
            .filter(|row| {
                let id = row.command.id.as_str();
                row.path.first().is_some_and(|p| p == "File")
                    && crate::menus::is_live(id)
                    && !id.starts_with("file.export.")
                    && !matches!(
                        id,
                        "file.new"
                            | "file.open"
                            | "file.save"
                            | "file.saveAs"
                            | "file.saveACopy"
                            | "file.close"
                            | "file.closeAll"
                            | "file.closeOthers"
                            | "file.exit"
                            | "file.revert"
                    )
            })
            .map(|row| (row.path.iter().skip(1).cloned().collect::<Vec<_>>().join(" › "), row.command.id, row.label, row.enabled))
            .collect()
    }

    pub fn canvas_mapping(&self) -> Option<[[f32; 2]; 3]> {
        self.app.ctx().data(|data| data.get_temp(egui::Id::unique("holstcraft.embedded.camera")))
    }

    /// Host changes are native history transactions, so undo and native serialization retain them.
    pub fn host_background(&mut self, previous: Option<u64>, png: &[u8]) -> Result<u64, String> {
        // Unlocking the host Background makes it artwork. Preserve those pixels if the frame's
        // fill later changes, and create a new protected background underneath instead.
        let previous = previous.filter(|id| self.app.session.active().is_some_and(|d| d.doc.layer(photocraft_doc::LayerId(*id)).is_some_and(|l| l.locks.all)));
        let imported = photocraft_io::import("Background.png", png).map_err(|e| e.to_string())?;
        let mut layer = imported.document.layers.first().cloned().ok_or("Missing background pixels")?;
        layer.name = "Background".into();
        if let Some(id) = previous {
            layer.id = photocraft_doc::LayerId(id);
        }
        layer.locks.all = true;
        let id = layer.id;
        self.app
            .session
            .edit("Frame background", |doc, _| {
                if let Some(old) = previous {
                    doc.layers.retain(|l| l.id.0 != old);
                }
                doc.layers.insert(0, layer);
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        Ok(id.0)
    }

    pub fn design_layer(&mut self, previous: Option<u64>, name: &str, png: &[u8], visible: bool, opacity: f32) -> Result<u64, String> {
        let imported = photocraft_io::import("Design.png", png).map_err(|e| e.to_string())?;
        let mut layer = imported.document.layers.first().cloned().ok_or("Missing design pixels")?;
        layer.name = name.into();
        layer.visible = visible;
        layer.opacity = opacity;
        layer.locks.pixels = true;
        layer.locks.position = true;
        if let Some(id) = previous {
            layer.id = photocraft_doc::LayerId(id);
        }
        let id = layer.id;
        self.app
            .session
            .edit("Sync Design object", |doc, _| {
                if let Some(slot) = doc.layers.iter_mut().find(|l| l.id == id) {
                    *slot = layer;
                } else {
                    doc.layers.push(layer);
                }
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        Ok(id.0)
    }

    pub fn host_image(&mut self, previous: Option<u64>, name: &str, png: &[u8], visible: bool, opacity: f32, locked: bool) -> Result<u64, String> {
        let imported = photocraft_io::import("Placed.png", png).map_err(|e| e.to_string())?;
        let mut layer = imported.document.layers.first().cloned().ok_or("Missing placed image")?;
        layer.name = name.into();
        layer.visible = visible;
        layer.opacity = opacity;
        layer.locks = Default::default();
        layer.locks.all = locked;
        if let Some(id) = previous {
            layer.id = photocraft_doc::LayerId(id);
        }
        let id = layer.id;
        self.app
            .session
            .edit("Place image on canvas", |doc, active| {
                if let Some(old) = doc.layer_mut(id) {
                    // A change of placement or source pixels must not drop layer metadata.
                    old.content = layer.content;
                    old.name = layer.name;
                    old.visible = visible;
                    old.opacity = opacity;
                    old.locks.all = locked;
                } else {
                    doc.layers.push(layer);
                    *active = Some(id);
                }
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        Ok(id.0)
    }

    pub fn host_layer(&mut self, id: u64, name: &str, visible: bool, opacity: f32, locked: Option<bool>) -> Result<(), String> {
        let l = self.app.session.active().and_then(|d| d.doc.layer(photocraft_doc::LayerId(id))).ok_or("Missing linked layer")?;
        let mut props = serde_json::json!({"layer":id});
        if l.name != name {
            props["name"] = name.into();
        }
        if l.visible != visible {
            props["visible"] = visible.into();
        }
        if l.opacity != opacity {
            props["opacity"] = opacity.into();
        }
        if let Some(value) = locked
            && value != l.locks.all
        {
            props["locked"] = value.into();
        }
        if props.as_object().is_some_and(|p| p.len() > 1) {
            self.app.run("layer.setProps", props)?;
        }
        Ok(())
    }

    pub fn host_remove(&mut self, id: u64) -> Result<(), String> {
        let Some(doc) = self.app.session.active().map(|d| &d.doc) else { return Err("Missing canvas".into()) };
        if doc.layer(photocraft_doc::LayerId(id)).is_none() {
            return Ok(());
        }
        // A transparent canvas without a Background still needs one working layer.
        if doc.layers.len() == 1 && doc.layers[0].id.0 == id {
            self.app.run("layer.new.layer", serde_json::json!({}))?;
        }
        self.app.run("layer.delete", serde_json::json!({"layer":id})).map(|_| ())
    }

    pub fn selected_layers(&self) -> Vec<u64> {
        let Some(state) = self.app.session.active() else { return Vec::new() };
        let mut ids: Vec<_> = state.selection().iter().copied().filter(|id| Some(*id) != state.active_layer()).map(|id| id.0).collect();
        ids.extend(state.active_layer().map(|id| id.0));
        ids
    }

    pub fn drawing(&self) -> Result<DrawingSnapshot, String> {
        Ok(DrawingSnapshot(self.app.session.active().ok_or("No raster document")?.doc.clone()))
    }

    pub fn layer_images(&self, background: Option<u64>) -> Result<Vec<LayerImage>, String> {
        Ok(self.drawing()?.layers(background))
    }
}

impl DrawingSnapshot {
    pub fn has_layer(&self, id: u64) -> bool {
        self.0.layer(photocraft_doc::LayerId(id)).is_some()
    }

    pub fn background_visible(&self, id: u64) -> Option<bool> {
        self.0.layer(photocraft_doc::LayerId(id)).filter(|l| l.locks.all).map(|l| l.visible)
    }

    pub fn layers(&self, background: Option<u64>) -> Vec<LayerImage> {
        let doc = &self.0;
        let background = background.filter(|id| doc.layer(photocraft_doc::LayerId(*id)).is_some_and(|l| l.locks.all));
        // A mask, blend, adjustment or group may depend on its neighbours. Keep that stack
        // composited and protect its Design mirrors; its native editable structure stays intact.
        let protected = doc.layers.iter().filter(|l| Some(l.id.0) != background).any(|l| {
            l.clipped
                || l.mask.is_some()
                || l.vector_mask.is_some()
                || l.blend != photocraft_color::BlendMode::Normal
                || !l.blend_if.is_default()
                || l.excluded_channels != 0
                || !l.advanced.is_default()
                || !matches!(l.content, photocraft_doc::LayerContent::Raster(_))
        });
        // Parent before children, with siblings in document (bottom-to-top) order.
        let mut stack: Vec<_> = doc.layers.iter().rev().filter(|l| Some(l.id.0) != background).map(|l| (None, l)).collect();
        let mut layers = Vec::new();
        while let Some((parent, layer)) = stack.pop() {
            if let Some(children) = layer.children() {
                stack.extend(children.iter().rev().map(|l| (Some(layer.id.0), l)));
            }
            let generation = match &layer.content {
                photocraft_doc::LayerContent::Raster(surface)
                    if !protected
                        && layer.frame.is_none()
                        && layer.video.is_none()
                        && layer.fill_opacity == 1.0
                        && (!layer.effects.enabled || layer.effects.items.is_empty()) =>
                {
                    Some(surface.generation())
                }
                _ => None,
            };
            layers.push(LayerImage {
                id: layer.id.0,
                parent,
                group: layer.is_group(),
                name: layer.name.clone(),
                visible: layer.visible,
                opacity: layer.opacity,
                protected,
                locked: layer.locks.all,
                generation,
            });
        }
        layers
    }

    pub fn layer_png(&self, id: u64) -> Result<Vec<u8>, String> {
        let mut isolated = (*self.0).clone();
        let mut single = isolated.layer(photocraft_doc::LayerId(id)).ok_or("Missing raster layer")?.clone();
        single.visible = true;
        single.opacity = 1.0;
        isolated.layers = vec![single].into();
        Ok(photocraft_io::export(&isolated, "png", &Default::default()).map_err(|e| e.to_string())?.bytes)
    }

    pub fn composite_png(&self, background: Option<u64>) -> Result<Vec<u8>, String> {
        let mut doc = (*self.0).clone();
        if let Some(id) = background {
            doc.layers.retain(|l| l.id.0 != id || !l.locks.all);
        }
        Ok(photocraft_io::export(&doc, "png", &Default::default()).map_err(|e| e.to_string())?.bytes)
    }

    pub fn native_bytes(&self) -> Result<Vec<u8>, String> {
        let native = photocraft_io::export(&self.0, "pcraft", &Default::default()).map_err(|e| e.to_string())?;
        if !native.warnings.is_empty() {
            return Err(native.warnings.join("; "));
        }
        Ok(native.bytes)
    }
}

impl Editor {
    pub fn host_order(&mut self, ids: &[u64], background: Option<u64>) -> Result<(), String> {
        let background =
            background.filter(|id| self.app.session.active().is_some_and(|d| d.doc.layer(photocraft_doc::LayerId(*id)).is_some_and(|l| l.locks.all)));
        let current: Vec<_> =
            self.app.session.active().ok_or("No raster document")?.doc.layers.iter().filter(|l| Some(l.id.0) != background).map(|l| l.id.0).collect();
        if current == ids || current.starts_with(ids) {
            return Ok(());
        }
        self.app
            .session
            .edit("Arrange canvas layers", |doc, _| {
                doc.layers
                    .sort_by_key(|layer| if Some(layer.id.0) == background { 0 } else { 1 + ids.iter().position(|id| *id == layer.id.0).unwrap_or(ids.len()) });
                Ok(())
            })
            .map_err(|e| e.to_string())
    }

    pub fn revision(&self) -> u64 {
        self.app.session.active().map_or(0, |d| d.revision.wrapping_sub(d.view_revision))
    }

    pub fn snapshot(&self) -> Result<(Vec<u8>, Vec<u8>), String> {
        let document = &self.app.session.active().ok_or("No raster document")?.doc;
        let native = photocraft_io::export(document, "pcraft", &Default::default()).map_err(|e| e.to_string())?;
        let preview = photocraft_io::export(document, "png", &Default::default()).map_err(|e| e.to_string())?;
        if !native.warnings.is_empty() {
            return Err(native.warnings.join("; "));
        }
        Ok((native.bytes, preview.bytes))
    }

    pub fn native_bytes(&self) -> Result<Vec<u8>, String> {
        self.drawing()?.native_bytes()
    }

    pub fn raw_input(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        eframe::App::raw_input_hook(&mut *self.app, ctx, input);
    }

    pub fn before_ui(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        craft::ui::shell::embed::before_ui(ctx, frame);
        #[cfg(not(target_arch = "wasm32"))]
        self.app.pump_files(frame);
        self.tick(ctx);
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        self.app.poll_file_dialog();
        self.app.frame = self.app.frame.wrapping_add(1);
        self.app.sync_views();
        crate::jobs_ui::tick(&mut self.app, ctx);
        crate::i18n::set_current(crate::i18n::Lang::from_pref(&self.app.session.prefs().interface.language));
        crate::shortcuts::handle(&mut self.app, ctx);
        crate::prefs_ui::sync_appearance(&mut self.app, ctx);
        crate::paint_mouse::sync_tool_brush(&mut self.app);
        canvas::document_area::each_pass(&mut self.app, ctx);
    }

    pub fn finish_pending(&mut self) {
        if let Some(stroke) = self.app.canvas_tools.paint.stroke.take() {
            canvas::strokes::finish(&mut self.app, stroke);
            self.app.trail = None;
        }
    }

    pub fn tools(&mut self, ui: &mut egui::Ui) {
        panels::toolbar::toolbar(&mut self.app, ui);
    }

    pub fn options(&mut self, ui: &mut egui::Ui) {
        panels::options_bar::options_bar(&mut self.app, ui);
    }

    pub fn menus(&mut self, ui: &mut egui::Ui) {
        crate::menus::menu_bar(&mut self.app, ui);
    }

    pub fn workspace(&mut self, ui: &mut egui::Ui, mut board: impl FnMut(&mut egui::Ui, &mut Surface<'_>)) {
        let host = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        panels::panel_docking::show_with_canvas(
            &mut self.app,
            ui,
            false,
            Some(&mut |app, ui| {
                let room = ui.available_rect_before_wrap().intersect(host);
                if ui.is_sizing_pass() || craft::ui::runtime::measure::active(ui.ctx()) || !room.is_positive() || room.height() < 48.0 || room.width() < 48.0 {
                    return;
                }
                if app.ui.panels.status_bar {
                    egui::Panel::bottom("embedded-status").exact_size(22.0).resizable(false).show(ui, |ui| panels::status_bar::status_bar(app, ui));
                }
                let mut child = ui.new_child(egui::UiBuilder::new().id_salt("board-surface").max_rect(ui.available_rect_before_wrap()));
                child.set_clip_rect(child.clip_rect().intersect(host));
                board(&mut child, &mut Surface { app });
            }),
        );
    }

    /// Run once after the host's UI, on its root rather than inside the dock's canvas panel.
    pub fn dialogs(&mut self, ui: &mut egui::Ui) {
        crate::dialogs::run(&mut self.app, ui);
        crate::jobs_ui::dialog(&mut self.app, ui);
        crate::jobs_ui::keep_polling(&mut self.app, ui.ctx());
    }

    pub fn take_requests(&mut self) -> Vec<(String, serde_json::Value)> {
        std::mem::take(&mut self.app.embedded_requests)
    }
    pub fn settings_revision(&self) -> u64 {
        self.app.session.prefs.rev()
    }
    pub fn settings(&self) -> serde_json::Value {
        serde_json::to_value(self.app.session.prefs()).unwrap_or_default()
    }
    pub fn configure(&mut self, value: &serde_json::Value) {
        if !value.is_null()
            && let Ok(prefs) = serde_json::from_value(value.clone())
        {
            self.app.session.prefs.edit(|target| *target = prefs);
            crate::dock::restore(&mut self.app);
        }
    }
    pub fn appearance(&mut self, ctx: &egui::Context, preset: &str, colors: Option<[[u8; 3]; 4]>) {
        let key = (preset.to_owned(), colors);
        if self.appearance_key.as_ref() == Some(&key) {
            if let Some(theme) = &self.appearance_theme {
                self.app.ui.theme = theme.clone();
                crate::theme::apply(ctx, theme);
                #[cfg(debug_assertions)]
                ctx.all_styles_mut(|style| style.debug.show_unaligned = false);
                return;
            }
        }
        let theme = match preset {
            "native" => self.app.ui.theme.clone(),
            "medium" => crate::theme::AppTheme::pro_medium(),
            "light" => crate::theme::AppTheme::pro_light(),
            "studio" => crate::theme::AppTheme::studio(),
            _ => crate::theme::AppTheme::pro(),
        };
        let theme = match colors {
            Some(colors) => theme.with_editor_colors(colors.map(|c| egui::Color32::from_rgb(c[0], c[1], c[2]))),
            None => theme,
        };
        let theme = theme.with_transparent_canvas();
        self.app.ui.theme = theme.clone();
        self.appearance_key = Some(key);
        self.appearance_theme = Some(theme.clone());
        crate::theme::apply(ctx, &theme);
        #[cfg(debug_assertions)]
        ctx.all_styles_mut(|style| style.debug.show_unaligned = false);
    }
    pub fn inspect(&self) -> serde_json::Value {
        serde_json::json!({"tool":self.app.ui.tool.id(),"revision":self.revision(),"status":self.app.ui.status,"size":self.size(),"pointerDown":self.app.ctx().input(|i| i.pointer.primary_down()),"liveStroke":self.app.live_stroke.is_some(),"activeLayer":self.app.session.active().and_then(|d| d.active_layer.and_then(|id| d.doc.layer(id))).map(|l|serde_json::json!({"name":l.name,"locked":l.locks.all,"visible":l.visible}))})
    }

    pub fn layers(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Color").show(ui, |ui| panels::panel_docking::body(&mut self.app, ui, "color"));
        egui::CollapsingHeader::new("Properties").show(ui, |ui| panels::panel_docking::body(&mut self.app, ui, "properties"));
        panels::panel_docking::body(&mut self.app, ui, "layers");
        crate::dialogs::run(&mut self.app, ui);
    }

    pub fn canvas(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        if craft::ui::runtime::measure::active(ui.ctx()) || !rect.is_positive() {
            return;
        }
        let clip = rect.intersect(ui.clip_rect());
        if !clip.is_positive() {
            return;
        }
        ui.set_clip_rect(clip);
        Surface { app: &mut self.app }.canvas(ui, rect);
    }

    pub fn canvas_transformed(&mut self, ui: &mut egui::Ui, points: [egui::Pos2; 3]) {
        Surface { app: &mut self.app }.canvas_transformed(ui, points);
    }
}

pub struct Surface<'a> {
    app: &'a mut PhotocraftApp,
}
impl Surface<'_> {
    pub fn canvas(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        self.canvas_transformed(ui, [rect.left_top(), rect.right_top(), rect.left_bottom()]);
    }

    /// Origin and ends of the document's local axes in host screen coordinates.
    pub fn canvas_transformed(&mut self, ui: &mut egui::Ui, points: [egui::Pos2; 3]) {
        let [origin, right, bottom] = points;
        let rect = egui::Rect::from_points(&[origin, right, bottom, right + (bottom - origin)]);
        if ui.is_sizing_pass() || craft::ui::runtime::measure::active(ui.ctx()) || !rect.is_positive() {
            return;
        }
        let clip = rect.intersect(ui.clip_rect());
        if !clip.is_positive() {
            return;
        }
        ui.set_clip_rect(clip);
        let Some(idx) = self.app.session.active_index() else { return };
        let Some(size) = self.app.session.active().map(|d| [d.doc.size.width, d.doc.size.height]) else { return };
        let mut view = self.app.ui.views.get(idx).cloned().unwrap_or_default();
        let x = (right - origin) / size[0].max(1) as f32;
        let y = (bottom - origin) / size[1].max(1) as f32;
        let determinant = x.x * y.y - x.y * y.x;
        if !determinant.is_finite() || determinant.abs() < 1e-12 {
            return;
        }
        let sy = y.length();
        self.app.embedded_aspect = Some(x.length() / sy);
        view.zoom = sy * ui.ctx().pixels_per_point();
        // The native canvas owns its paint slots and clips them to its own viewport. Pass only
        // the visible viewport, with the camera centred on that portion of the host frame.
        // Passing the offscreen full frame lets those slots cover the host's menus and docks.
        let offset = clip.center() - origin;
        view.center = [(offset.x * y.y - offset.y * y.x) / determinant, (x.x * offset.y - x.y * offset.x) / determinant];
        view.doc_size = size;
        self.app.ui.view.flip_horizontal = determinant < 0.0;
        let sign = if determinant < 0.0 { -1.0 } else { 1.0 };
        view.rotation = x.y.atan2(sign * x.x).to_degrees();
        view.clear_pending();
        view.zoom_animating = false;
        self.app.last_canvas_rect = clip;
        self.app.last_canvas_layer = ui.layer_id();
        // Native tools also read the stored view during their pass, not only its argument.
        if let Some(stored) = self.app.ui.views.get_mut(idx) {
            *stored = view.clone();
        }
        let (view, _) = canvas::canvas_view(self.app, ui, canvas::CanvasHost::main(idx), clip, view, true);
        if let Some(stored) = self.app.ui.views.get_mut(idx) {
            *stored = view;
        }
    }
}
