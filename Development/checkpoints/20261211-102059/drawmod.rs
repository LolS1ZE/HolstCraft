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
const LAYER: &str = "holstcraft.layer.v1";

/// Called once before the host starts driving egui passes.
pub fn install(ctx: &egui::Context) {
    Editor::install(ctx);
}

pub fn pen_input(ctx: &egui::Context, pressure: f32, tilt: [f32; 2], rotation: f32, eraser: bool) {
    Editor::pen_input(
        ctx,
        Some(
            photocraft_ui_egui::stylus::PenSample {
                pressure,
                tilt_x: tilt[0].to_degrees(),
                tilt_y: tilt[1].to_degrees(),
                rotation: rotation.to_degrees().rem_euclid(360.0),
                eraser,
            }
            .sanitized(),
        ),
    );
}
pub fn pen_left(ctx: &egui::Context) {
    Editor::pen_input(ctx, None);
}

/// Verify that the native editor's paint slots stay within the board at extreme zoom.
pub fn check_viewport_clip(ctx: &egui::Context, native: &[u8]) -> Result<(), String> {
    let mut editor = Editor::new(ctx);
    editor.import(native)?;
    let viewport = Rect::from_min_max(egui::pos2(300.0, 120.0), egui::pos2(1100.0, 850.0));
    for frame in [
        Rect::from_min_max(egui::pos2(-1400.0, -1600.0), egui::pos2(2600.0, 2400.0)),
        Rect::from_min_max(egui::pos2(-6400.0, -6600.0), egui::pos2(9600.0, 9400.0)),
    ] {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("clip-regression").max_rect(frame));
            child.set_clip_rect(viewport);
            editor.canvas(&mut child, frame);
        });
        for shape in &output.shapes {
            let visible = shape.clip_rect.intersect(shape.shape.visual_bounding_rect());
            if visible.is_positive() && !viewport.expand(1.0).contains_rect(visible) {
                output.textures_delta.clear();
                return Err(format!("Native drawing escaped the board viewport: {visible:?}"));
            }
        }
        output.textures_delta.clear();
    }
    Ok(())
}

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
    #[serde(default)]
    background: Option<u64>,
    #[serde(default)]
    links: Vec<LayerLink>,
}

#[derive(Clone, Serialize, Deserialize)]
struct LayerLink {
    layer: u64,
    node: NodeId,
    protected: bool,
}

#[derive(Default)]
pub struct State {
    editor: Option<Editor>,
    owner: Option<(u64, NodeId)>,
    stored: Option<Stored>,
    saved_revision: u64,
    meta: String,
    error: String,
    warnings: String,
    settings_open: bool,
    prefs_revision: u64,
    import_pending: bool,
    hidden: Option<(u64, u64, NodeId, std::sync::Arc<figcraft_doc::Document>)>,
    host_revision: u64,
    background_key: String,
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
    if state
        .owner
        .is_some_and(|(previous_uid, previous_id)| previous_uid == uid && app.session.doc().is_ok_and(|doc| doc.node(previous_id).is_none()))
    {
        *state = State::default();
    }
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
        sync_host(app, state)?;
        return Ok(());
    }
    let mut editor = Editor::new(ui.ctx());
    editor.configure(&app.session.prefs.raster_workspace["native"]);
    let stored = if meta.is_empty() {
        let master = [current[0].round() as u32, current[1].round() as u32];
        editor.create(master[0], master[1])?;
        Stored { version: 1, master, canvas: current, preview: None, generation: 0, resizes: Vec::new(), background: None, links: Vec::new() }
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
    state.prefs_revision = editor.settings_revision();
    state.editor = Some(editor);
    state.owner = Some((uid, id));
    state.stored = Some(stored);
    state.meta = meta;
    state.error.clear();
    state.host_revision = u64::MAX;
    sync_host(app, state)?;
    Ok(())
}

fn host_png(app: &FigApp, frame: NodeId, child: Option<NodeId>, master: [u32; 2]) -> Result<Vec<u8>, String> {
    let mut doc = app.session.doc().map_err(|e| e.to_string())?.clone();
    let original = doc.node(frame).ok_or("Missing canvas")?.clone();
    let sx = master[0] as f64 / original.width;
    let sy = master[1] as f64 / original.height;
    for id in &original.children {
        if let Some(node) = doc.node_mut(*id) {
            let [a, b, c, d, e, f] = node.transform.as_coeffs();
            node.transform = figcraft_geom::Affine::new([a * sx, b * sy, c * sx, d * sy, e * sx, f * sy]);
        }
    }
    let canvas = doc.get_mut(frame).map_err(|e| e.to_string())?;
    canvas.transform = figcraft_geom::Affine::IDENTITY;
    canvas.width = master[0] as f64;
    canvas.height = master[1] as f64;
    canvas.clip = true;
    canvas.children = child.into_iter().collect();
    if child.is_some() {
        canvas.fills.clear();
    }
    let pixels = figcraft_render::render_area(&doc, &[frame], figcraft_geom::Rect::new(0.0, 0.0, master[0] as f64, master[1] as f64), 1.0)
        .ok_or("Could not render canvas layer")?;
    figcraft_render::encode_png(&pixels)
}

fn sync_host(app: &mut FigApp, state: &mut State) -> Result<(), String> {
    let revision = app.session.ds().map_err(|e| e.to_string())?.revision;
    if state.host_revision == revision {
        return Ok(());
    }
    let (_, frame) = state.owner.ok_or("Missing canvas")?;
    let canvas = app.session.doc().map_err(|e| e.to_string())?.node(frame).ok_or("Missing canvas")?.clone();
    let stored = state.stored.as_mut().ok_or("Missing raster state")?;
    let editor = state.editor.as_mut().ok_or("Missing raster editor")?;
    let background_key = serde_json::to_string(&canvas.fills).map_err(|e| e.to_string())?;
    if state.background_key != background_key && (!canvas.fills.is_empty() || stored.background.is_some()) {
        let png = host_png(app, frame, None, stored.master)?;
        stored.background = Some(editor.host_background(stored.background, &png)?);
    }
    state.background_key = background_key;
    for link in &stored.links {
        if link.protected {
            continue;
        }
        if let Some(node) = app.session.doc().map_err(|e| e.to_string())?.node(link.node) {
            let [a, b, c, d, e, f] = node.transform.as_coeffs();
            let matrix = [
                a * node.width / canvas.width,
                b * node.width / canvas.width,
                c * node.height / canvas.height,
                d * node.height / canvas.height,
                e * stored.master[0] as f64 / canvas.width,
                f * stored.master[1] as f64 / canvas.height,
            ];
            editor.host_layer(link.layer, &node.name, node.visible, node.opacity, matrix)?;
        } else {
            editor.host_remove(link.layer)?;
        }
    }
    // An ordinary image dropped inside the canvas becomes a real native raster layer. Keep its
    // board node as that layer's mirror, preserving its place in the user's layer list.
    for id in canvas.children.iter().copied() {
        let doc = app.session.doc().map_err(|e| e.to_string())?;
        let Some(node) = doc.node(id) else { continue };
        if node.plugin_data.contains_key(PREVIEW) || node.plugin_data.contains_key(LAYER) {
            continue;
        }
        if !node.fills.iter().any(|fill| matches!(fill.kind, figcraft_color::PaintKind::Image(_))) {
            continue;
        }
        let name = node.name.clone();
        let png = host_png(app, frame, Some(id), stored.master)?;
        let layer = editor.host_image(&name, &png)?;
        stored.links.push(LayerLink { layer, node: id, protected: false });
        app.session.execute("node.set", &json!({"ids":[id],"props":{"pluginData":{(LAYER):layer.to_string()}}})).map_err(|e| e.to_string())?;
    }
    if !stored.links.is_empty() && !stored.links.iter().any(|l| l.protected) {
        let order: Vec<_> = canvas.children.iter().filter_map(|id| stored.links.iter().find(|l| l.node == *id).map(|l| l.layer)).collect();
        editor.host_order(&order, stored.background)?;
    }
    state.host_revision = app.session.ds().map_err(|e| e.to_string())?.revision;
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
    let (native, _) = editor.snapshot()?;
    let png = editor.preview_without_background(stored.background)?;
    let layers = editor.layer_images(stored.background)?;
    stored.master = editor.size().ok_or("Missing original canvas dimensions")?;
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
                let result = app.session.execute("image.place", &json!({"parent":id,"name":"Рисунок","width":canvas[0],"height":canvas[1],"mode":"fill","data":base64::engine::general_purpose::STANDARD.encode(&png)})).map_err(|e| e.to_string())?;
                figcraft_engine::params::id_of(&result["id"]).ok_or("No preview layer was created")?
            }
        };
        stored.preview = Some(preview);
        app.session.execute("node.set", &json!({"ids":[preview],"props":{"name":"Сводное изображение","locked":true,"visible":layers.is_empty() || layers.iter().any(|l| l.protected)}})).map_err(|e| e.to_string())?;
        let old_links = stored.links.clone();
        stored.links.clear();
        for layer in &layers {
            let node = if let Some(link) = old_links.iter().find(|l| l.layer == layer.id && app.session.doc().is_ok_and(|d| d.node(l.node).is_some()))
            {
                app.session
                    .execute("image.replace", &json!({"ids":[link.node],"data":base64::engine::general_purpose::STANDARD.encode(&layer.png)}))
                    .map_err(|e| e.to_string())?;
                link.node
            } else {
                let result = app.session.execute("image.place", &json!({"parent":id,"name":layer.name,"width":canvas[0],"height":canvas[1],"data":base64::engine::general_purpose::STANDARD.encode(&layer.png)})).map_err(|e| e.to_string())?;
                figcraft_engine::params::id_of(&result["id"]).ok_or("No layer mirror")?
            };
            let mut fills = app.session.doc().map_err(|e| e.to_string())?.get(node).map_err(|e| e.to_string())?.fills.clone();
            for fill in &mut fills {
                if let figcraft_color::PaintKind::Image(image) = &mut fill.kind {
                    image.scale_mode = figcraft_color::ImageScaleMode::Crop;
                    image.crop = Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                }
            }
            if layer.protected {
                fills.clear();
            }
            app.session
                .execute(
                    "node.set",
                    &json!({"ids":[node],"props":{"name":layer.name,"x":0,"y":0,"rotation":0,"width":canvas[0],"height":canvas[1],"fills":fills,
                "visible":layer.visible,"opacity":layer.opacity,"locked":layer.protected,"constraints":{"horizontal":"scale","vertical":"scale"},
                "pluginData":{(LAYER):layer.id.to_string(),"holstcraft.protected":layer.protected.to_string()}}}),
                )
                .map_err(|e| e.to_string())?;
            stored.links.push(LayerLink { layer: layer.id, node, protected: layer.protected });
        }
        for old in old_links {
            if !stored.links.iter().any(|l| l.node == old.node) {
                app.session.execute("node.delete", &json!({"ids":[old.node]})).map_err(|e| e.to_string())?;
            }
        }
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
            state.host_revision = app.session.ds().map_err(|e| e.to_string())?.revision;
            state.hidden = None;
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
    app.drawmod = state;
}

fn import_dialog(app: &mut FigApp, ctx: &egui::Context) {
    {
        let owner = app.drawmod.owner;
        let ctx = ctx.clone();
        app.pick_open("Import layered drawing", &["psd", "pcraft", "ora", "png", "jpg", "jpeg"], move |app, path| {
            let result = (|| -> Result<(), String> {
                if app.drawmod.owner != owner {
                    return Err("The selected drawing changed during import".into());
                }
                let bytes = figcraft_engine::file_access::read_capped(&path, 512 * 1024 * 1024).map_err(|e| e.to_string())?;
                let mut editor = Editor::new(&ctx);
                editor.configure(&app.session.prefs.raster_workspace["native"]);
                let warnings = editor.import_named(&path.to_string_lossy(), &bytes)?;
                let master = editor.size().ok_or("No imported canvas")?;
                if let Some((_, id)) = owner {
                    app.run("node.set", json!({"ids":[id],"props":{"width":master[0],"height":master[1]}}));
                }
                let mut state = std::mem::take(&mut app.drawmod);
                state.editor = Some(editor);
                state.saved_revision = u64::MAX;
                if let Some(stored) = &mut state.stored {
                    stored.master = master;
                }
                let result = flush(app, &mut state);
                state.warnings = warnings.join("; ");
                app.drawmod = state;
                result
            })();
            if let Err(e) = result {
                app.drawmod.error = e;
            }
        });
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Appearance {
    preset: String,
    custom: bool,
    colors: [[u8; 3]; 4],
}
impl Default for Appearance {
    fn default() -> Self {
        Self { preset: "figcraft".into(), custom: true, colors: [[30, 30, 30], [43, 43, 43], [0, 201, 146], [245, 245, 245]] }
    }
}

fn palette(appearance: &Appearance) -> [[u8; 3]; 4] {
    if appearance.custom {
        return appearance.colors;
    }
    match appearance.preset.as_str() {
        "light" => [[214, 214, 214], [240, 240, 240], [0, 135, 95], [30, 30, 30]],
        "medium" => [[128, 128, 128], [184, 184, 184], [0, 115, 90], [20, 20, 20]],
        "studio" => [[14, 14, 15], [30, 30, 34], [100, 130, 245], [240, 240, 245]],
        _ => [[40, 40, 40], [53, 53, 53], [0, 201, 146], [245, 245, 245]],
    }
}

pub(crate) fn application_colors(app: &FigApp, mut t: crate::theme::Tokens) -> crate::theme::Tokens {
    let value = &app.session.prefs.raster_workspace["appearance"];
    if value.is_null() {
        return t;
    }
    let appearance: Appearance = serde_json::from_value(value.clone()).unwrap_or_default();
    let [background, panel, accent, text] = palette(&appearance).map(|c| egui::Color32::from_rgb(c[0], c[1], c[2]));
    t.dark = text.r() as u16 + text.g() as u16 + text.b() as u16 > 384;
    t.bg = background;
    t.canvas = background;
    t.panel = panel;
    t.field = panel.gamma_multiply(if t.dark { 1.2 } else { 0.95 });
    t.hover = t.field;
    t.pressed = t.field;
    t.border = t.field;
    t.text = text;
    t.text_secondary = text.gamma_multiply(0.8);
    t.text_tertiary = text.gamma_multiply(0.65);
    t.icon = text;
    t.icon_secondary = t.text_secondary;
    t.accent = accent;
    t.accent_hover = accent;
    t.accent_text = accent;
    t.focus = accent;
    t.selected_row = panel.lerp_to_gamma(accent, 0.3);
    t.selected_row_child = panel.lerp_to_gamma(accent, 0.15);
    t.tab_bar = background;
    t.tab_active = panel;
    t.menu = panel;
    t.menu_text = text;
    t.menu_dim = t.text_secondary;
    t.menu_hover = t.field;
    t
}

pub(crate) fn new_frame(app: &mut FigApp) {
    let bounds = frame(app).and_then(|id| app.session.doc().ok()?.world_bounds(id));
    let (x, y) = bounds.map_or((0.0, 0.0), |b| (b.x1 + 64.0, b.y0));
    app.run("node.create", json!({"type":"frame","name":"Холст","x":x,"y":y,"width":1920,"height":1920,"props":{"fill":"#FFFFFF","pluginData":{"holstcraft.canvas":"true"}}}));
    app.run("view.zoomSelection", json!({}));
}

pub(crate) fn settings(app: &mut FigApp, ctx: &egui::Context) {
    let mut appearance: Appearance = serde_json::from_value(app.session.prefs.raster_workspace["appearance"].clone()).unwrap_or_default();
    let previous = appearance.clone();
    let mut open = app.drawmod.settings_open;
    egui::Window::new("Настройки HolstCraft").open(&mut open).show(&ctx, |ui| {
        ui.heading("Цветовая гамма приложения");
        ui.label("Шаблон оформления");
        for (id, label) in [("figcraft", "HolstCraft — тёмная"), ("dark", "Графит"), ("medium", "Серая"), ("light", "Светлая"), ("studio", "Студия")]
        {
            if ui.selectable_label(appearance.preset == id, label).clicked() {
                appearance.preset = id.into();
                appearance.custom = id == "figcraft";
                if id == "figcraft" {
                    appearance.colors = Appearance::default().colors;
                }
            }
        }
        ui.separator();
        ui.checkbox(&mut appearance.custom, "Свои цвета интерфейса");
        ui.add_enabled_ui(appearance.custom, |ui| {
            for (label, color) in ["Фон", "Панели", "Акцент", "Текст"].into_iter().zip(&mut appearance.colors) {
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(color);
                    ui.label(label);
                });
            }
        });
        ui.separator();
        if ui.button("Цветовая гамма по умолчанию").clicked() {
            appearance = Appearance::default();
        }
        ui.separator();
        ui.heading("Графический планшет");
        ui.label("Нажим, наклон и обратный конец пера передаются инструментам рисования.");
        let prefs = &app.session.prefs.raster_workspace;
        let current = prefs["tabletInput"].as_str().or_else(|| prefs["native"]["tools"]["tabletInput"].as_str()).unwrap_or("windowsInk").to_owned();
        let mut input = current.clone();
        ui.horizontal(|ui| {
            ui.selectable_value(&mut input, "windowsInk".into(), "Windows Ink");
            ui.selectable_value(&mut input, "winTab".into(), "WinTab");
        });
        if input != current {
            app.session.prefs.raster_workspace["native"]["tools"]["tabletInput"] = json!(input);
            app.session.prefs.raster_workspace["tabletInput"] = json!(input);
            app.session.prefs_unsaved = true;
        }
        ui.label("Смена ввода применяется после перезапуска. Для WinTab отключите Windows Ink в драйвере планшета.");
    });
    app.drawmod.settings_open = open;
    if appearance != previous {
        app.session.prefs.raster_workspace["appearance"] = serde_json::to_value(&appearance).unwrap_or_default();
        app.session.prefs_unsaved = true;
    }
}

pub(crate) fn workspace(app: &mut FigApp, ui: &mut Ui, worker: &mut crate::render_worker::Worker) {
    panel(app, ui);
    let ctx = ui.ctx().clone();
    if app.drawmod.import_pending && frame(app).is_some() {
        app.drawmod.import_pending = false;
        import_dialog(app, &ctx);
    }
    let appearance: Appearance = serde_json::from_value(app.session.prefs.raster_workspace["appearance"].clone()).unwrap_or_default();
    let mut editor = app.drawmod.editor.take().unwrap_or_else(|| {
        let mut editor = Editor::new(&ctx);
        editor.configure(&app.session.prefs.raster_workspace["native"]);
        editor
    });
    editor.appearance(&ctx, &appearance.preset, Some(palette(&appearance)));
    ui.set_style(ctx.global_style());
    egui::Panel::top("drawmod-menu").exact_size(32.0).resizable(false).show(ui, |ui| {
        let room = ui.max_rect();
        let mut menus = ui.new_child(
            egui::UiBuilder::new().id_salt("photo-menus").max_rect(Rect::from_min_max(room.min, egui::pos2(room.max.x - 230.0, room.max.y))),
        );
        editor.menus(&mut menus);
        let mut modes = ui.new_child(
            egui::UiBuilder::new().id_salt("drawing-mode").max_rect(Rect::from_min_max(egui::pos2(room.max.x - 225.0, room.min.y), room.max)),
        );
        modes.horizontal(|ui| {
            if ui.button("Дизайн").clicked() {
                app.ui.right_tab = RightTab::Design;
            }
            let _ = ui.selectable_label(true, "Рисование");
            if ui.button("Настройки").clicked() {
                app.drawmod.settings_open = true;
            }
        });
    });
    egui::Panel::top("drawmod-options").resizable(false).show(ui, |ui| editor.options(ui));
    let mut dock = ui.new_child(egui::UiBuilder::new().id_salt("photo-workspace").max_rect(ui.available_rect_before_wrap()));
    editor.workspace(&mut dock, |ui, surface| {
        crate::canvas::show(app, ui, worker);
        if let Some((uid, id)) = app.drawmod.owner
            && app.session.ds().is_ok_and(|ds| ds.uid == uid)
            && frame(app) == Some(id)
            && app.drawmod.error.is_empty()
            && let Some(area) = rect(app, id)
            && area.intersects(app.canvas.rect)
        {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("drawmod-frame").max_rect(area));
            child.set_clip_rect(area.intersect(app.canvas.rect));
            surface.canvas(&mut child, area);
        }
    });
    let requests = editor.take_requests();
    if editor.settings_revision() != app.drawmod.prefs_revision {
        app.session.prefs.raster_workspace["native"] = editor.settings();
        app.session.prefs_unsaved = true;
        app.drawmod.prefs_revision = editor.settings_revision();
    }
    app.drawmod.editor = Some(editor);
    let mut state = std::mem::take(&mut app.drawmod);
    if !ui.input(|i| i.pointer.any_down())
        && let Err(error) = flush(app, &mut state)
    {
        state.error = error;
    }
    app.drawmod = state;
    for (command, _) in requests {
        match command.as_str() {
            "file.new" => new_frame(app),
            "file.open" => {
                new_frame(app);
                app.drawmod.import_pending = true;
                ctx.request_repaint();
            }
            "file.save" | "file.saveAs" => {
                crate::menus::invoke(app, &command);
            }
            "file.close" | "file.exit" => app.ui.right_tab = RightTab::Design,
            _ => {}
        }
    }
}

impl State {
    pub(crate) fn open_settings(&mut self) {
        self.settings_open = true;
    }
    pub fn inspect(&self) -> serde_json::Value {
        json!({"owner":self.owner,"error":self.error,"warnings":self.warnings,"editor":self.editor.as_ref().map(Editor::inspect)})
    }
}

pub fn preview(app: &mut FigApp) -> Option<std::sync::Arc<figcraft_doc::Document>> {
    let ds = app.session.ds().ok()?;
    if !ds.doc.nodes().any(|n| n.plugin_data.contains_key(META)) {
        return None;
    }
    let active = (app.ui.right_tab == RightTab::DrawMod && app.drawmod.error.is_empty()).then(|| frame(app)).flatten().unwrap_or(NodeId(0));
    if let Some((uid, revision, previous, doc)) = &app.drawmod.hidden {
        if (*uid, *revision, *previous) == (ds.uid, ds.revision, active) {
            return Some(doc.clone());
        }
    }
    let frames: Vec<_> = ds.doc.nodes().filter_map(|n| serde_json::from_str::<Stored>(n.plugin_data.get(META)?).ok().map(|s| (n.id, s))).collect();
    let mut doc = (*ds.doc).clone();
    for (id, stored) in frames {
        let composite = stored.links.iter().any(|l| l.protected);
        if let Some(preview) = stored.preview {
            if let Some(node) = doc.node_mut(preview) {
                node.visible = id != active && (stored.links.is_empty() || composite);
                node.locked = true;
            }
        }
        for link in &stored.links {
            if let Some(node) = doc.node_mut(link.node) {
                if id == active || composite {
                    node.visible = false;
                }
            }
        }
    }
    let doc = std::sync::Arc::new(doc);
    app.drawmod.hidden = Some((ds.uid, ds.revision, active, doc.clone()));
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
