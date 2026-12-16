//! PhotoCraft tools hosted by another egui application, without PhotoCraft's window or board.
use crate::{PhotocraftApp, canvas, panels};

pub struct Editor {
    app: Box<PhotocraftApp>,
}

impl Editor {
    pub fn new(ctx: &egui::Context) -> Self {
        let dark = ctx.style_of(egui::Theme::Dark);
        let light = ctx.style_of(egui::Theme::Light);
        PhotocraftApp::setup_context(ctx, crate::theme::AppTheme::pro());
        ctx.set_style_of(egui::Theme::Dark, dark);
        ctx.set_style_of(egui::Theme::Light, light);
        let mut app = PhotocraftApp::with_context(ctx.clone(), photocraft_engine::Session::new(), Default::default());
        app.work_board.enabled = false;
        app.embedded = true;
        app.ui.panels.context_task_bar = false;
        Self { app }
    }

    pub fn create(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.app.run("file.new", serde_json::json!({"width":width,"height":height,"background":"transparent"}))?;
        self.app.sync_views();
        Ok(())
    }

    pub fn import(&mut self, bytes: &[u8]) -> Result<Vec<String>, String> {
        self.import_named("drawing.pcraft", bytes)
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

    pub fn revision(&self) -> u64 {
        self.app.session.active().map_or(0, |d| d.revision)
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

    pub fn raw_input(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        eframe::App::raw_input_hook(&mut *self.app, ctx, input);
    }

    pub fn before_ui(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        craft::ui::shell::embed::before_ui(ctx, frame);
        self.app.frame = self.app.frame.wrapping_add(1);
        self.app.sync_views();
        crate::jobs_ui::tick(&mut self.app, ctx);
        crate::paint_mouse::sync_tool_brush(&mut self.app);
        canvas::document_area::each_pass(&mut self.app, ctx);
        if !ctx.wants_keyboard_input() {
            for (modifiers, key, command) in [
                (egui::Modifiers::COMMAND, egui::Key::Z, "edit.undo"),
                (egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z, "edit.redo"),
                (egui::Modifiers::COMMAND, egui::Key::Y, "edit.redo"),
                (egui::Modifiers::NONE, egui::Key::B, "tools.select.brush"),
                (egui::Modifiers::NONE, egui::Key::E, "tools.select.eraser"),
                (egui::Modifiers::NONE, egui::Key::V, "tools.select.move"),
            ] {
                if ctx.input_mut(|i| i.consume_key(modifiers, key)) {
                    let _ = self.app.run(command, serde_json::json!({}));
                }
            }
        }
    }

    pub fn tools(&mut self, ui: &mut egui::Ui) {
        panels::toolbar::toolbar(&mut self.app, ui);
    }

    pub fn options(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Undo drawing").clicked() {
                let _ = self.app.run("edit.undo", serde_json::json!({}));
            }
            if ui.button("Redo drawing").clicked() {
                let _ = self.app.run("edit.redo", serde_json::json!({}));
            }
        });
        panels::options_bar::options_bar(&mut self.app, ui);
    }

    pub fn layers(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Color").show(ui, |ui| panels::panel_docking::body(&mut self.app, ui, "color"));
        egui::CollapsingHeader::new("Properties").show(ui, |ui| panels::panel_docking::body(&mut self.app, ui, "properties"));
        panels::panel_docking::body(&mut self.app, ui, "layers");
        crate::dialogs::run(&mut self.app, ui);
    }

    pub fn canvas(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let Some(idx) = self.app.session.active_index() else { return };
        let Some(size) = self.size() else { return };
        let mut view = self.app.ui.views.get(idx).cloned().unwrap_or_default();
        let sy = rect.height() / size[1].max(1) as f32;
        self.app.embedded_aspect = Some((rect.width() / size[0].max(1) as f32) / sy.max(1e-8));
        view.zoom = sy * ui.ctx().pixels_per_point();
        view.center = [size[0] as f32 * 0.5, size[1] as f32 * 0.5];
        view.doc_size = size;
        view.rotation = 0.0;
        view.clear_pending();
        view.zoom_animating = false;
        self.app.last_canvas_rect = rect;
        self.app.last_canvas_layer = ui.layer_id();
        let (view, _) = canvas::canvas_view(&mut self.app, ui, canvas::CanvasHost::main(idx), rect, view, true);
        if let Some(stored) = self.app.ui.views.get_mut(idx) {
            *stored = view;
        }
    }
}
