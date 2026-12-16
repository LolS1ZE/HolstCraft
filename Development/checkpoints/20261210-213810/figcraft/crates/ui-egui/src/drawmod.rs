//! Frame-bound PhotoCraft editing. The full-resolution native document is embedded in the
//! frame's persisted plugin data; resizing the frame never resamples that document.
use crate::{FigApp, RightTab};
use base64::Engine as _;
use egui::{Rect, Ui};
use figcraft_doc::{NodeId, NodeKind};
use photocraft_ui_egui::embedded::Editor;
use serde::{Deserialize, Serialize};
use serde_json::json;

const META: &str = "drawmod.state.v1";
const MASTER: &str = "drawmod.master.pcraft";
const PREVIEW: &str = "drawmod.preview.v1";

#[derive(Clone, Serialize, Deserialize)]
struct Resize {
    from: [f64; 2],
    to: [f64; 2],
}

#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    version: u32,
    master: [u32; 2],
    canvas: [f64; 2],
    preview: Option<NodeId>,
    generation: u64,
    resizes: Vec<Resize>,
}

#[derive(Default)]
pub struct State {
    editor: Option<Editor>,
    owner: Option<(u64, NodeId)>,
    stored: Option<Stored>,
    saved_revision: u64,
    meta: String,
    error: String,
    hidden: Option<(u64, u64, NodeId, std::sync::Arc<figcraft_doc::Document>)>,
}

fn frame(app: &FigApp) -> Option<NodeId> {
    let doc = app.session.doc().ok()?;
    let mut id = *app.session.selection().first()?;
    loop {
        let node = doc.node(id)?;
        if matches!(node.kind, NodeKind::Frame) {
            return Some(id);
        }
        id = node.parent?;
    }
}

fn rect(app: &FigApp, id: NodeId) -> Option<Rect> {
    let doc = app.session.doc().ok()?;
    let n = doc.node(id)?;
    let m = doc.world_transform(id).as_coeffs();
    if m[1].abs() > 1e-8 || m[2].abs() > 1e-8 || m[0] <= 0.0 || m[3] <= 0.0 {
        return None;
    }
    let tl = app.to_screen(m[4], m[5]);
    let br = app.to_screen(m[4] + n.width * m[0], m[5] + n.height * m[3]);
    Some(Rect::from_min_max(tl, br))
}

fn prepare(app: &mut FigApp, ui: &Ui, state: &mut State) -> Result<(), String> {
    let id = frame(app).ok_or("Select a frame to draw in it")?;
    let uid = app.session.ds().map_err(|e| e.to_string())?.uid;
    if state.owner.is_some() && state.owner != Some((uid, id)) {
        flush(app, state)?;
    }
    let doc = app.session.doc().map_err(|e| e.to_string())?;
    let node = doc.node(id).ok_or("Frame was removed")?;
    let current = [node.width, node.height];
    if current.iter().any(|v| !v.is_finite() || *v < 1.0 || *v > 16384.0) || current[0] * current[1] > 64_000_000.0 {
        return Err("The drawing canvas must be between 1 px and 64 megapixels".into());
    }
    let meta = node.plugin_data.get(META).cloned().unwrap_or_default();
    if state.owner == Some((uid, id)) && state.meta == meta && state.editor.is_some() {
        return Ok(());
    }
    let mut editor = Editor::new(ui.ctx());
    let stored = if meta.is_empty() {
        let master = [current[0].round() as u32, current[1].round() as u32];
        editor.create(master[0], master[1])?;
        Stored { version: 1, master, canvas: current, preview: None, generation: 0, resizes: Vec::new() }
    } else {
        let mut stored: Stored = serde_json::from_str(&meta).map_err(|e| format!("DrawMod metadata: {e}"))?;
        if stored.version != 1 {
            return Err("Unsupported DrawMod document version".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(node.plugin_data.get(MASTER).ok_or("The original layered drawing is missing")?)
            .map_err(|e| e.to_string())?;
        let warnings = editor.import(&bytes)?;
        if !warnings.is_empty() {
            return Err(warnings.join("; "));
        }
        if editor.size() != Some(stored.master) {
            return Err("Drawing dimensions do not match the saved original".into());
        }
        if !stored.preview.is_some_and(|p| doc.node(p).is_some_and(|n| n.parent == Some(id))) {
            stored.preview =
                node.children.iter().copied().find(|p| doc.node(*p).is_some_and(|n| n.plugin_data.get(PREVIEW).is_some_and(|v| v == "true")));
        }
        stored
    };
    state.saved_revision = if meta.is_empty() { 0 } else { editor.revision() };
    state.editor = Some(editor);
    state.owner = Some((uid, id));
    state.stored = Some(stored);
    state.meta = meta;
    state.error.clear();
    Ok(())
}

fn flush(app: &mut FigApp, state: &mut State) -> Result<(), String> {
    let Some((uid, id)) = state.owner else { return Ok(()) };
    if app.session.ds().map_err(|e| e.to_string())?.uid != uid {
        return Ok(());
    }
    let editor = state.editor.as_ref().ok_or("No drawing editor")?;
    let node = app.session.doc().map_err(|e| e.to_string())?.node(id).ok_or("Frame was removed")?;
    let canvas = [node.width, node.height];
    let original = node.plugin_data.get(MASTER).cloned();
    let mut stored = state.stored.clone().ok_or("No original drawing")?;
    if editor.revision() == state.saved_revision && canvas == stored.canvas {
        return Ok(());
    }
    let (native, png) = editor.snapshot()?;
    let native = if editor.revision() == state.saved_revision {
        original.unwrap_or_else(|| base64::engine::general_purpose::STANDARD.encode(&native))
    } else {
        base64::engine::general_purpose::STANDARD.encode(&native)
    };
    if canvas != stored.canvas {
        stored.resizes.push(Resize { from: stored.canvas, to: canvas });
        stored.canvas = canvas;
    }
    stored.generation = stored.generation.wrapping_add(1);
    let selection = app.session.selection().to_vec();
    app.session.begin_interaction("DrawMod: layered drawing / canvas size").map_err(|e| e.to_string())?;
    let result = (|| -> Result<String, String> {
        let preview = match stored.preview.filter(|p| app.session.doc().is_ok_and(|d| d.node(*p).is_some_and(|n| n.parent == Some(id)))) {
            Some(preview) => {
                app.session
                    .execute("image.replace", &json!({"ids":[preview],"data":base64::engine::general_purpose::STANDARD.encode(&png)}))
                    .map_err(|e| e.to_string())?;
                preview
            }
            None => {
                let result = app.session.execute("image.place", &json!({"parent":id,"name":"DrawMod drawing","width":canvas[0],"height":canvas[1],"mode":"fill","data":base64::engine::general_purpose::STANDARD.encode(&png)})).map_err(|e| e.to_string())?;
                figcraft_engine::params::id_of(&result["id"]).ok_or("No preview layer was created")?
            }
        };
        stored.preview = Some(preview);
        let mut fills = app.session.doc().map_err(|e| e.to_string())?.node(preview).ok_or("Missing preview")?.fills.clone();
        for fill in &mut fills {
            if let figcraft_color::PaintKind::Image(image) = &mut fill.kind {
                image.scale_mode = figcraft_color::ImageScaleMode::Crop;
                image.crop = Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            }
        }
        app.session
            .execute(
                "node.set",
            &json!({"ids":[preview],"props":{"width":canvas[0],"height":canvas[1],"fills":fills,"constraints":{"horizontal":"scale","vertical":"scale"},"pluginData":{(PREVIEW):"true"}}}),
            )
            .map_err(|e| e.to_string())?;
        let meta = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
        app.session.execute("node.set", &json!({"ids":[id],"props":{"pluginData":{(META):meta,(MASTER):native}}})).map_err(|e| e.to_string())?;
        app.session.execute("select.set", &json!({"ids":selection})).map_err(|e| e.to_string())?;
        Ok(meta)
    })();
    match result {
        Ok(meta) => {
            app.session.commit_interaction().map_err(|e| e.to_string())?;
            state.meta = meta;
            state.stored = Some(stored);
            state.saved_revision = editor.revision();
            Ok(())
        }
        Err(e) => {
            let _ = app.session.cancel_interaction();
            Err(e)
        }
    }
}

pub fn panel(app: &mut FigApp, ui: &mut Ui) {
    let mut state = std::mem::take(&mut app.drawmod);
    match prepare(app, ui, &mut state) {
        Ok(()) => state.error.clear(),
        Err(e) => state.error = e,
    }
    ui.add_space(12.0);
    ui.label("DrawMod · PhotoCraft");
    let import = state.error.is_empty() && ui.button("Replace drawing from PSD / PhotoCraft…").clicked();
    if !state.error.is_empty() {
        ui.colored_label(ui.visuals().error_fg_color, &state.error);
    }
    if state.error.is_empty()
        && let Some(stored) = &state.stored
    {
        if let Some(id) = frame(app)
            && let Ok(doc) = app.session.doc()
            && let Some(n) = doc.node(id)
        {
            ui.label(format!("Canvas: {:.0} × {:.0}", n.width, n.height));
        }
        ui.label(format!("Original: {} × {}", stored.master[0], stored.master[1]));
        ui.small("The original layers are preserved when the frame is resized.");
        if let Some(last) = stored.resizes.last() {
            ui.small(format!("Canvas resize: {:.0} × {:.0} → {:.0} × {:.0}", last.from[0], last.from[1], last.to[0], last.to[1]));
        }
        ui.separator();
        if let Some(editor) = &mut state.editor {
            editor.layers(ui);
        }
    }
    app.drawmod = state;
    if import {
        let owner = app.drawmod.owner;
        let ctx = ui.ctx().clone();
        app.pick_open("Import layered drawing", &["psd", "pcraft", "ora", "png", "jpg", "jpeg"], move |app, path| {
            let result = (|| -> Result<(), String> {
                if app.drawmod.owner != owner {
                    return Err("The selected drawing changed during import".into());
                }
                let bytes = figcraft_engine::file_access::read_capped(&path, 512 * 1024 * 1024).map_err(|e| e.to_string())?;
                let mut editor = Editor::new(&ctx);
                let warnings = editor.import_named(&path.to_string_lossy(), &bytes)?;
                let master = editor.size().ok_or("No imported canvas")?;
                let mut state = std::mem::take(&mut app.drawmod);
                state.editor = Some(editor);
                state.saved_revision = u64::MAX;
                if let Some(stored) = &mut state.stored {
                    stored.master = master;
                }
                let result = flush(app, &mut state);
                state.error = warnings.join("; ");
                app.drawmod = state;
                result
            })();
            if let Err(e) = result {
                app.drawmod.error = e;
            }
        });
    }
}

pub fn chrome(app: &mut FigApp, ui: &mut Ui) {
    if app.ui.right_tab != RightTab::DrawMod {
        return;
    }
    if let Some(editor) = &mut app.drawmod.editor {
        egui::Panel::top("drawmod-options").resizable(false).show(ui, |ui| editor.options(ui));
        egui::Panel::left("drawmod-tools").exact_size(42.0).resizable(false).show(ui, |ui| editor.tools(ui));
    }
}

pub fn preview(app: &mut FigApp) -> Option<std::sync::Arc<figcraft_doc::Document>> {
    if !app.drawmod.error.is_empty() || frame(app) != app.drawmod.owner.map(|(_, id)| id) {
        return None;
    }
    let ds = app.session.ds().ok()?;
    let id = app.drawmod.stored.as_ref()?.preview?;
    if app.drawmod.owner?.0 != ds.uid {
        return None;
    }
    if let Some((uid, revision, previous, doc)) = &app.drawmod.hidden {
        if (*uid, *revision, *previous) == (ds.uid, ds.revision, id) {
            return Some(doc.clone());
        }
    }
    let mut doc = (*ds.doc).clone();
    if let Ok(node) = doc.get_mut(id) {
        node.visible = false;
    }
    let doc = std::sync::Arc::new(doc);
    app.drawmod.hidden = Some((ds.uid, ds.revision, id, doc.clone()));
    Some(doc)
}

pub fn overlay(app: &mut FigApp, ui: &mut Ui) {
    let mut state = std::mem::take(&mut app.drawmod);
    if app.ui.right_tab == RightTab::DrawMod {
        if let Some((uid, id)) = state.owner
            && app.session.ds().is_ok_and(|ds| ds.uid == uid)
            && frame(app) == Some(id)
            && state.error.is_empty()
        {
            if let Some(area) = rect(app, id) {
                if area.intersects(app.canvas.rect)
                    && let Some(editor) = &mut state.editor
                {
                    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("drawmod-frame").max_rect(area));
                    child.set_clip_rect(area.intersect(app.canvas.rect));
                    editor.canvas(&mut child, area);
                }
            } else {
                state.error = "DrawMod currently requires an unrotated frame".into();
            }
        }
    }
    if app.ui.right_tab == RightTab::DrawMod
        && !ui.input(|i| i.pointer.any_down())
        && let Err(e) = flush(app, &mut state)
    {
        state.error = e;
    }
    app.drawmod = state;
}

/// A click outside the active raster canvas selects another frame without invoking FigCraft tools.
pub fn pick_frame(app: &mut FigApp, ui: &Ui) {
    if app.ui.right_tab != RightTab::DrawMod {
        return;
    }
    let Some(pos) = ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten()) else { return };
    if !app.canvas.rect.contains(pos) || frame(app).and_then(|id| rect(app, id)).is_some_and(|r| r.contains(pos)) {
        return;
    }
    let hit =
        app.session.doc().ok().and_then(|doc| app.session.page().ok().and_then(|page| app.session.hit_pick(doc, page, app.to_page(pos), 2.0, true)));
    let Some(mut id) = hit else { return };
    loop {
        let Some(node) = app.session.doc().ok().and_then(|doc| doc.node(id)) else { return };
        if matches!(node.kind, NodeKind::Frame) {
            app.run("select.set", json!({"ids":[id]}));
            ui.ctx().request_repaint();
            return;
        }
        let Some(parent) = node.parent else { return };
        id = parent;
    }
}

impl FigApp {
    pub fn drawmod_raw_input(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.ui.right_tab == RightTab::DrawMod
            && let Some(editor) = &mut self.drawmod.editor
        {
            editor.raw_input(ctx, input);
        }
    }
    pub fn drawmod_before_ui(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.ui.right_tab == RightTab::DrawMod
            && let Some(editor) = &mut self.drawmod.editor
        {
            editor.before_ui(ctx, frame);
        }
    }
}
