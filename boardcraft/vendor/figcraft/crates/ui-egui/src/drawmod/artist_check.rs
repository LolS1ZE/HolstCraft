//! Exercise the composed UI with generated images and real panel clicks.
use super::*;
use egui::{Event, Pos2};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug)]
struct Picture(Vec<u8>);
impl egui::DroppedFile for Picture {
    fn path(&self) -> &std::path::Path {
        std::path::Path::new("holstcraft-test/Study.png")
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.0.clone())
    }
}
impl crate::Services for Picture {
    fn clipboard_get_png(&mut self) -> Option<Vec<u8>> {
        Some(self.0.clone())
    }
    fn copy_unsaved(&mut self, _: &figcraft_engine::Session) -> bool {
        true
    }
}
struct Artist {
    ctx: egui::Context,
    app: FigApp,
    buttons: HashMap<String, Pos2>,
}
impl Artist {
    fn step(&mut self, events: Vec<Event>, dropped_files: Vec<egui::DroppedFileHandle>) {
        let ctx = &self.ctx;
        let mut input = egui::RawInput {
            events,
            dropped_files,
            focused: true,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 1000.0))),
            time: Some(ctx.input(|i| i.time) + 1.0 / 30.0),
            ..Default::default()
        };
        let app = &mut self.app;
        app.before_input(ctx);
        app.drawmod_raw_input(ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| {
            if app.ui.right_tab == RightTab::DrawMod
                && let Some(editor) = &mut app.drawmod.editor
            {
                editor.tick(ctx);
            }
            app.ui(ui);
        });
        output.textures_delta.clear();
        if let Some(tree) = output.platform_output.accesskit_update {
            for (_, node) in tree.nodes {
                if let (Some(label), Some(r)) = (node.label(), node.bounds()) {
                    self.buttons.insert(label.to_owned(), egui::pos2(((r.x0 + r.x1) / 2.0) as f32, ((r.y0 + r.y1) / 2.0) as f32));
                }
            }
        }
    }
    fn settle(&mut self) {
        for _ in 0..5 {
            self.step(vec![], vec![]);
        }
    }
    fn click(&mut self, name: &str) -> Result<(), String> {
        let pos = *self.buttons.get(name).ok_or_else(|| {
            format!("No button {name}, layer controls: {:?}", self.buttons.keys().filter(|n| n.contains("layer")).collect::<Vec<_>>())
        })?;
        self.step(vec![Event::PointerMoved(pos)], vec![]);
        for pressed in [true, false] {
            self.step(vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }], vec![]);
        }
        self.settle();
        Ok(())
    }
    fn links(&self) -> Result<Vec<LayerLink>, String> {
        if !self.app.drawmod.error.is_empty() {
            return Err(self.app.drawmod.error.clone());
        }
        Ok(self.app.drawmod.stored.as_ref().ok_or("Missing frame")?.links.clone())
    }
    fn drop_at(&mut self, x: f64, y: f64, png: &[u8]) -> Result<NodeId, String> {
        let pos = self.app.to_screen(x, y);
        self.step(vec![Event::PointerMoved(pos)], vec![Arc::new(Picture(png.to_vec()))]);
        self.settle();
        self.app.session.selection().first().copied().ok_or_else(|| "No dropped image".into())
    }
    fn design(&mut self, cmd: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
        self.app.session.execute(cmd, &params).map_err(|e| format!("{cmd}: {e}"))
    }
    fn mode(&mut self, tab: RightTab) -> Result<(), String> {
        self.app.ui.right_tab = tab;
        self.settle();
        self.equal()
    }
    fn equal(&self) -> Result<(), String> {
        let links = self.links()?;
        let state = &self.app.drawmod;
        let stored = state.stored.as_ref().ok_or("Missing saved document")?;
        let frame = state.owner.ok_or("Missing canvas")?.1;
        let doc = self.app.session.doc().map_err(|e| e.to_string())?;
        let children: Vec<_> = doc.subtree(frame).into_iter().skip(1).filter(|id| Some(*id) != stored.preview).collect();
        let layers = state.editor.as_ref().ok_or("No editor")?.layer_images(stored.background)?;
        if children.len() != layers.len() || links.len() != children.len() {
            return Err(format!("Layer counts differ: {children:?}, {layers:?}, {} links", links.len()));
        }
        for ((id, layer), link) in children.into_iter().zip(layers).zip(links) {
            let n = doc.node(id).ok_or("No linked node")?;
            if id != link.node
                || layer.id != link.layer
                || n.name != layer.name
                || n.visible != layer.visible
                || n.opacity != layer.opacity
                || link.parent != layer.parent
                || n.locked != (layer.locked || layer.protected)
            {
                return Err(format!("Divergent stack for {id:?}: {} vs {layer:?}", n.name));
            }
        }
        Ok(())
    }
    fn red(&self, x: u32, y: u32) -> Result<bool, String> {
        let png = self.app.drawmod.editor.as_ref().ok_or("Missing native editor")?.snapshot()?.1;
        let rgba = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
        let p = rgba.get_pixel(x, y);
        Ok(p[0] > 175 && p[1] < 155 && p[3] > 120)
    }
    fn reload(&mut self, frame: NodeId) -> Result<(), String> {
        self.mode(RightTab::Design)?;
        let bytes = figcraft_format::save_bytes(self.app.session.doc().map_err(|e| e.to_string())?, None).map_err(|e| e.to_string())?;
        let (doc, warnings) = figcraft_format::load_bytes(&bytes).map_err(|e| e.to_string())?;
        if !warnings.is_empty() {
            return Err(warnings.join(", "));
        }
        self.app.session = figcraft_engine::Session::with_document(doc);
        self.app.session.set_selection(vec![frame]);
        self.app.drawmod = State::default();
        self.mode(RightTab::DrawMod)
    }
}

pub fn check_artist_workflow() -> Result<(), String> {
    let ctx = egui::Context::default();
    crate::framework::install_headless(&ctx);
    install(&ctx);
    ctx.enable_accesskit();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(96, 64, image::Rgba([245, 18, 40, 255])).write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let png = png.into_inner();
    let mut session = figcraft_engine::Session::new();
    let result = session
        .execute("node.create", &json!({"type":"frame","width":512,"height":384,"x":100,"y":50,"props":{"fill":"#FFFFFF"}}))
        .map_err(|e| e.to_string())?;
    let frame = figcraft_engine::params::id_of(&result["id"]).ok_or("No frame")?;
    session.execute("view.set", &json!({"zoom":1,"cx":356,"cy":242})).map_err(|e| e.to_string())?;
    let mut app = FigApp::new(session, Box::new(Picture(png.clone())));
    app.ui.home = false;
    let mut u = Artist { ctx, app, buttons: Default::default() };
    u.settle();
    let reference = u.drop_at(-80., 110., &png)?;
    let image = u.drop_at(125., 100., &png)?;
    let parent = |u: &Artist, id| u.app.session.doc().ok()?.node(id)?.parent;
    if parent(&u, image) != Some(frame) || parent(&u, reference) != u.app.session.page().ok() {
        return Err("File drop did not distinguish the canvas from its reference".into());
    }
    u.app.ui.right_tab = RightTab::DrawMod;
    u.settle();
    let count = u.links()?.len();
    let placed = u.links()?.into_iter().find(|l| l.node == image).ok_or("No placed layer")?;
    u.equal()?;
    if !u.red(42, 72)? || u.red(3, 3)? {
        return Err("Image does not match drop location".into());
    }
    for visible in [false, true, false, true] {
        u.app.drawmod.command("layer.setProps", json!({"layer":placed.layer,"visible":visible}))?;
        u.settle();
        u.equal()?;
        if u.red(42, 72)? != visible {
            return Err("Stale hidden raster".into());
        }
        let shown = preview(&mut u.app).ok_or("No underlying board")?;
        if shown.node(frame).is_none_or(|n| !n.children.is_empty()) {
            return Err("Duplicate artwork under drawing".into());
        }
        let board = figcraft_render::render_node(u.app.session.doc().map_err(|e| e.to_string())?, frame, 1.0).ok_or("Missing Design pixels")?;
        let p = (72 * board.width() as usize + 42) * 4;
        if (board.data()[p + 1] < 100) != visible {
            return Err("Design pixels disagree with Drawing visibility".into());
        }
    }
    u.click("Create a new layer")?;
    if u.links()?.len() != count + 1 {
        return Err("First new layer click failed".into());
    }
    u.app.drawmod.command("paint.stroke", json!({"points":[[12,12],[90,12]],"size":10,"color":"#000000"}))?;
    let start = Instant::now();
    u.step(vec![], vec![]);
    println!("Pass after stroke {:?}", start.elapsed());
    u.click("Delete layer")?;
    if u.app.drawmod.editor.as_ref().is_some_and(|e| e.open_dialogs() > 0) {
        u.click("Delete")?;
    }
    if u.links()?.len() != count {
        return Err(format!("Delete failed: {} vs {count}", u.links()?.len()));
    }
    u.click("Create a new layer")?;
    if u.links()?.len() != count + 1 {
        return Err("New layer after deletion failed".into());
    }
    u.equal()?;
    println!("PASS: create, paint, delete and create via native Layers footer.");
    u.mode(RightTab::Design)?;
    u.design("node.set", json!({"ids":[image],"props":{"visible":false,"opacity":0.65,"name":"Edited reference","x":150,"y":110}}))?;
    u.design("node.reorder", json!({"id":image,"index":0}))?;
    u.app.session.set_selection(vec![image]);
    u.mode(RightTab::DrawMod)?;
    if u.red(42, 72)? || u.red(170, 130)? || u.app.drawmod.editor.as_ref().ok_or("No editor")?.selected_layers() != [placed.layer] {
        return Err("Selection, position or hidden Design image did not sync".into());
    }
    u.app.drawmod.command("layer.setProps", json!({"layer":placed.layer,"name":"Visible again","visible":true}))?;
    u.settle();
    u.equal()?;
    if !u.red(170, 130)? || u.red(42, 72)? {
        return Err("Showing the moved hidden image lost pixels or duplicated them".into());
    }
    u.reload(frame)?;
    if !u.red(170, 130)? {
        return Err("Reopen lost the moved image".into());
    }
    u.mode(RightTab::Design)?;
    u.app.session.set_selection(vec![frame]);
    crate::menus::paste(&mut u.app, None, None);
    let paste = *u.app.session.selection().first().ok_or("Clipboard paste failed")?;
    if parent(&u, paste) != Some(frame) {
        return Err("Pasted into frame fill instead of new layer".into());
    }
    u.mode(RightTab::DrawMod)?;
    let pasted = u.links()?.into_iter().find(|l| l.node == paste).ok_or("No drawing layer after paste")?;
    u.app.drawmod.command("layer.delete", json!({"layer":pasted.layer}))?;
    u.settle();
    u.equal()?;
    if parent(&u, paste).is_some() {
        return Err("Drawing deletion left a stale image".into());
    }
    u.mode(RightTab::Design)?;
    u.design("edit.delete", json!({"ids":[image]}))?;
    u.settle();
    u.equal()?;
    if u.red(170, 130)? {
        return Err("Design deletion was not applied at gesture end".into());
    }
    u.design("edit.undo", json!({}))?;
    u.mode(RightTab::DrawMod)?;
    if !u.red(170, 130)? {
        return Err("Undo required two steps to recover the deleted layer".into());
    }
    u.mode(RightTab::Design)?;
    u.design("edit.redo", json!({}))?;
    u.mode(RightTab::DrawMod)?;
    if u.red(170, 130)? || u.links()?.iter().any(|l| l.layer == placed.layer) {
        return Err("Layer deleted in Design returned".into());
    }
    u.reload(frame)?;
    if u.red(170, 130)? || parent(&u, paste).is_some() || parent(&u, image).is_some() {
        return Err("Reopen resurrected a deleted layer".into());
    }
    println!("PASS: Design/Drawing placement, visibility, selection, names, order, opacity, clipboard and two-way deletion after reopen.");
    u.mode(RightTab::Design)?;
    let remaining: Vec<_> = u.links()?.iter().map(|l| l.node).collect();
    u.design("edit.delete", json!({"ids":remaining}))?;
    u.mode(RightTab::DrawMod)?;
    u.click("Create a new layer")?;
    u.equal()?;
    u.app.drawmod.command("paint.stroke", json!({"points":[[12,12],[90,12]],"size":10,"color":"#F11219"}))?;
    u.step(vec![], vec![]);
    u.reload(frame)?;
    if !u.red(40, 12)? || parent(&u, reference) != u.app.session.page().ok() {
        return Err("Last stroke or reference lost".into());
    }
    println!("PASS: delete every Design layer, create and paint again, immediate switch and save.");
    let original = u.links()?.first().ok_or("No painted layer")?.clone();
    u.mode(RightTab::Design)?;
    u.design("edit.duplicate", json!({"ids":[original.node],"dx":0,"dy":0}))?;
    let duplicate = *u.app.session.selection().first().ok_or("No layer copy")?;
    u.mode(RightTab::DrawMod)?;
    let copy = u.links()?.into_iter().find(|l| l.node == duplicate).ok_or("Unlinked duplicate")?;
    if copy.layer == original.layer {
        return Err("Duplicate shares a layer id".into());
    }
    u.app.drawmod.command("layer.select", json!({"layers":[original.layer,copy.layer]}))?;
    u.app.drawmod.command("layer.groupLayers", json!({"name":"Pair"}))?;
    u.settle();
    u.equal()?;
    let group = u.links()?.into_iter().find(|l| l.parent.is_none()).ok_or("Missing group")?;
    if parent(&u, copy.node) != Some(group.node) || parent(&u, original.node) != Some(group.node) {
        return Err("Group did not take both layers".into());
    }
    u.reload(frame)?;
    u.app.drawmod.command("layer.delete", json!({"layer":group.layer,"groupOnly":true}))?;
    u.settle();
    u.equal()?;
    if parent(&u, copy.node) != Some(frame) || parent(&u, original.node) != Some(frame) {
        return Err("Ungroup lost artwork".into());
    }
    u.mode(RightTab::Design)?;
    let other = u.design("node.create", json!({"type":"frame","width":512,"height":384,"x":720,"y":50,"props":{"fill":"#FFFFFF"}}))?;
    let other = figcraft_engine::params::id_of(&other["id"]).ok_or("Missing destination frame")?;
    u.design("node.reparent", json!({"ids":[copy.node],"parent":other}))?;
    u.design("node.set", json!({"ids":[copy.node],"props":{"x":0,"y":0}}))?;
    u.app.session.set_selection(vec![copy.node]);
    u.settle();
    u.mode(RightTab::DrawMod)?;
    if !u.red(40, 12)? || parent(&u, original.node) != Some(frame) {
        return Err("Moving a linked image changed the original".into());
    }
    u.app.session.set_selection(vec![frame]);
    u.settle();
    u.equal()?;
    if u.links()?.len() != 1 || !u.red(40, 12)? || parent(&u, copy.node) != Some(other) {
        return Err("Moving a layer left a ghost or deleted the destination".into());
    }
    u.mode(RightTab::Design)?;
    u.design("edit.duplicate", json!({"ids":[frame],"dx":0,"dy":410}))?;
    let cloned = *u.app.session.selection().first().ok_or("No frame copy")?;
    u.mode(RightTab::DrawMod)?;
    if !u.red(40, 12)? || u.links()?.iter().any(|l| parent(&u, l.node) != Some(cloned)) {
        return Err("Copied frame has foreign links".into());
    }
    u.app.drawmod.command("layer.delete", json!({"layer":original.layer}))?;
    u.settle();
    u.equal()?;
    if parent(&u, original.node) != Some(frame) || u.red(40, 12)? {
        return Err("Deleting in duplicate affected original".into());
    }
    u.click("Create a new layer")?;
    if u.links()?.len() != 1 {
        return Err("Cannot add after deleting last layer in Drawing".into());
    }
    u.reload(cloned)?;
    u.app.session.set_selection(vec![frame]);
    u.settle();
    u.equal()?;
    if !u.red(40, 12)? {
        return Err("Clone overwrote original after reload".into());
    }
    println!("PASS: undo/redo, duplicates, native group, ungroup, move between frames and independent copied canvas.");
    let bg = u.app.drawmod.stored.as_ref().and_then(|s| s.background).ok_or("No frame background")?;
    for on in [false, true] {
        u.app.drawmod.command("layer.setProps", json!({"layer":bg,"visible":on}))?;
        u.settle();
        u.equal()?;
        if u.app.session.doc().map_err(|e| e.to_string())?.get(frame).map_err(|e| e.to_string())?.fills.iter().any(|f| f.visible) != on {
            return Err("Background visibility does not match the frame fill".into());
        }
    }
    u.mode(RightTab::Design)?;
    let shape =
        u.design("node.create", json!({"type":"rectangle","parent":frame,"width":44,"height":25,"x":180,"y":110,"props":{"fill":"#F11219"}}))?;
    let shape = figcraft_engine::params::id_of(&shape["id"]).ok_or("Missing vector")?;
    u.settle();
    u.mode(RightTab::DrawMod)?;
    let vector = u.links()?.into_iter().find(|l| l.node == shape).ok_or("Missing linked vector")?;
    u.app.drawmod.command("layer.delete", json!({"layer":vector.layer}))?;
    u.settle();
    u.equal()?;
    if parent(&u, shape).is_some() || u.red(200, 120)? {
        return Err("Deleted vector came back".into());
    }
    u.app.drawmod.command("edit.undo", json!({}))?;
    u.settle();
    u.equal()?;
    let restored = u.app.session.doc().map_err(|e| e.to_string())?.node(shape).ok_or("Undo lost original vector id")?;
    if !design_art(restored) || restored.width != 44.0 || !u.red(200, 120)? {
        return Err("Undo flattened the vector".into());
    }
    u.mode(RightTab::Design)?;
    let loose = u.design("image.place", json!({"data":base64::engine::general_purpose::STANDARD.encode(&png),"x":150,"y":210}))?;
    let loose = figcraft_engine::params::id_of(&loose["id"]).ok_or("Missing legacy picture")?;
    u.mode(RightTab::DrawMod)?;
    if parent(&u, loose) != Some(frame) || !u.red(60, 175)? || parent(&u, reference) != u.app.session.page().ok() {
        return Err("Selected legacy picture was not recovered independently of external references".into());
    }
    println!("PASS: background visibility, native delete/undo restores the editable Design shape, legacy loose image.");
    u.app.drawmod.command("layer.new.layer", json!({"name":"Fast strokes"}))?;
    u.settle();
    let before = u.app.session.doc().map_err(|e| e.to_string())?.images.len();
    let mut times = Vec::new();
    for k in 0..10 {
        let y = 245 + k * 12;
        u.app.drawmod.command("paint.stroke", json!({"points":[[12,y],[90,y]],"size":6,"color":"#F11219"}))?;
        let start = Instant::now();
        u.step(vec![], vec![]);
        times.push(start.elapsed());
        if k % 3 == 2 {
            u.mode(RightTab::Design)?;
            u.mode(RightTab::DrawMod)?;
        }
    }
    u.reload(frame)?;
    times.sort();
    let after = u.app.session.doc().map_err(|e| e.to_string())?.images.len();
    for k in 0..10 {
        if !u.red(42, 245 + k * 12)? {
            return Err(format!("Fast stroke {k} lost on switch"));
        }
    }
    if after > before + 1 {
        return Err(format!("Board accumulated old layer images ({before} -> {after})"));
    }
    println!("PASS: ten rapid strokes with mode switches and reopen. Median UI pass {:?}, live board images {before} -> {after}.", times[5]);
    Ok(())
}
