//! Regression check for the storage contract used by frame-bound DrawMod.
use base64::Engine as _;
use serde_json::json;

pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    figcraft_ui_egui::drawmod::check_artist_workflow()?;
    if std::env::args().any(|arg| arg == "--artist") {
        return Ok(());
    }
    let mut raster = photocraft_engine::Session::new();
    raster.execute("file.new", json!({"width":1920,"height":1920,"background":"transparent"}))?;
    raster.execute("layer.new.layer", json!({"name":"Original paint"}))?;
    raster.execute("paint.stroke", json!({"points":[[80,80],[1800,1800]],"size":12,"color":"#00c994"}))?;
    let source = &raster.active().ok_or("Missing raster")?.doc;
    let native = photocraft_io::export(source, "pcraft", &Default::default())?.bytes;
    let pixels = photocraft_compose::thumbnail(source, 128).pixels;
    let layers = source.layers.len();
    let mut board = figcraft_engine::Session::new();
    let created = board.execute("node.create", &json!({"type":"frame","width":1920,"height":1920,"props":{"fills":[]}}))?;
    let id = figcraft_engine::params::id_of(&created["id"]).ok_or("Missing frame")?;
    let master = base64::engine::general_purpose::STANDARD.encode(&native);
    board.execute("node.set", &json!({"ids":[id],"props":{"pluginData":{"drawmod.master.pcraft":master,"drawmod.state.v1":json!({"version":1,"master":[1920,1920],"canvas":[1920,1920],"preview":null,"generation":1,"resizes":[]}).to_string()}}}))?;
    let source_node = board.doc()?.node(id).ok_or("Missing source frame")?;
    let mut detached = source_node.clone();
    if !detached.plugin_data.ptr_eq(&source_node.plugin_data) {
        return Err("Layer snapshots copied the heavy master payload".into());
    }
    detached.plugin_data.insert("clone-check".into(), "changed".into());
    if source_node.plugin_data.contains_key("clone-check") {
        return Err("Editing a cloned frame changed the original metadata".into());
    }
    detached.plugin_data.insert("heavy-payload".into(), "x".repeat(1_000_000));
    let started = std::time::Instant::now();
    for _ in 0..2000 {
        std::hint::black_box(detached.clone());
    }
    println!("Shared 1MB frame metadata across 2000 snapshots in {:?}", started.elapsed());
    for (width, height) in [(960, 960), (480, 1200), (1920, 1920), (3840, 3840)] {
        board.execute("node.set", &json!({"ids":[id],"props":{"width":width,"height":height}}))?;
        let archive = figcraft_format::save_bytes(board.doc()?, None)?;
        let (loaded, warnings) = figcraft_format::load_bytes(&archive)?;
        if !warnings.is_empty() {
            return Err(warnings.join("; ").into());
        }
        let saved = loaded.node(id).ok_or("Missing saved frame")?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(saved.plugin_data.get("drawmod.master.pcraft").ok_or("Missing master")?)?;
        if bytes != native {
            return Err("Resizing or saving changed original bytes".into());
        }
        let restored = photocraft_io::import("original.pcraft", &bytes)?;
        if restored.document.layers.len() != layers || photocraft_compose::thumbnail(&restored.document, 128).pixels != pixels {
            return Err("Saved original lost layers or pixels".into());
        }
    }
    let mut app = figcraft_ui_egui::FigApp::new(board, Box::new(figcraft_ui_egui::NoServices));
    app.ui.right_tab = figcraft_ui_egui::RightTab::DrawMod;
    let ctx = egui::Context::default();
    figcraft_ui_egui::framework::install_headless(&ctx);
    figcraft_ui_egui::drawmod::install(&ctx);
    figcraft_ui_egui::drawmod::check_brush_input(&ctx)?;
    figcraft_ui_egui::drawmod::check_board_brush()?;
    figcraft_ui_egui::drawmod::check_board_camera()?;
    figcraft_ui_egui::drawmod::check_tablet_shortcuts_and_exports()?;
    figcraft_ui_egui::drawmod::check_hosted_dialog_input()?;
    figcraft_ui_egui::drawmod::check_viewport_clip(&ctx, &native)?;
    for (width, height) in [(960, 960), (480, 1200), (1920, 1920)] {
        app.session.execute("node.set", &json!({"ids":[id],"props":{"width":width,"height":height}}))?;
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                figcraft_ui_egui::drawmod::panel(&mut app, ui);
                figcraft_ui_egui::drawmod::overlay(&mut app, ui);
            });
            output.textures_delta.clear();
        }
        let frame = app.session.doc()?.node(id).ok_or("Missing integrated frame")?;
        let state: serde_json::Value = serde_json::from_str(frame.plugin_data.get("drawmod.state.v1").ok_or("No integrated metadata")?)?;
        if state["canvas"] != json!([width as f64, height as f64]) || state["preview"].is_null() {
            return Err(format!("DrawMod did not synchronize the canvas: {state}").into());
        }
        if base64::engine::general_purpose::STANDARD.decode(&frame.plugin_data["drawmod.master.pcraft"])? != native {
            return Err("The DrawMod resize path rewrote the original".into());
        }
        let preview = figcraft_engine::params::id_of(&state["preview"]).ok_or("No integrated preview")?;
        if !matches!(&app.session.doc()?.node(preview).ok_or("Missing preview node")?.fills[0].kind,
            figcraft_color::PaintKind::Image(image) if image.crop == Some([1.0,0.0,0.0,1.0,0.0,0.0]))
        {
            return Err("Preview does not preserve independent width/height scaling".into());
        }
    }
    let archive = figcraft_format::save_bytes(app.session.doc()?, None)?;
    let (reopened, warnings) = figcraft_format::load_bytes(&archive)?;
    if !warnings.is_empty() || reopened.images.is_empty() {
        return Err("The integrated board did not preserve its preview asset".into());
    }
    let state: serde_json::Value = serde_json::from_str(&reopened.node(id).ok_or("Missing reopened frame")?.plugin_data["drawmod.state.v1"])?;
    if state["resizes"].as_array().map_or(0, Vec::len) != 3 || state["master"] != json!([1920, 1920]) {
        return Err("The integrated resize history or original dimensions were not saved".into());
    }
    check_shared_canvas(&mut app, &ctx, id)?;
    println!(
        "PASS: 1920px layered master survives shrink, aspect change, restore, enlargement and native FigCraft save/load byte-for-byte; actual DrawMod import/resize/preview path preserves the master and scaling."
    );
    Ok(())
}

fn settle(app: &mut figcraft_ui_egui::FigApp, ctx: &egui::Context) {
    for _ in 0..2 {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            figcraft_ui_egui::drawmod::panel(app, ui);
            figcraft_ui_egui::drawmod::overlay(app, ui);
        });
        output.textures_delta.clear();
    }
}

fn check_shared_canvas(
    app: &mut figcraft_ui_egui::FigApp,
    ctx: &egui::Context,
    frame: figcraft_engine::doc::NodeId,
) -> Result<(), Box<dyn std::error::Error>> {
    app.session.execute("node.set", &json!({"ids":[frame],"props":{"fill":"#E6A244"}}))?;
    settle(app, ctx);
    let node = app.session.doc()?.get(frame)?;
    let state: serde_json::Value = serde_json::from_str(&node.plugin_data["drawmod.state.v1"])?;
    if state["background"].as_u64().is_none() || state["links"].as_array().is_none_or(|a| a.is_empty()) {
        return Err("The frame background or native layers were not mirrored".into());
    }
    let native = base64::engine::general_purpose::STANDARD.decode(&node.plugin_data["drawmod.master.pcraft"])?;
    let imported = photocraft_io::import("canvas.pcraft", &native)?;
    if imported.document.layers.first().is_none_or(|l| l.name != "Background" || !l.locks.all) {
        return Err("The drawing has no protected Background layer".into());
    }
    let png = photocraft_io::export(&imported.document, "png", &Default::default())?.bytes;
    let image = app.session.execute(
        "image.place",
        &json!({"parent":frame,"name":"Dropped image","width":300,"height":200,"data":base64::engine::general_purpose::STANDARD.encode(png)}),
    )?;
    let image = figcraft_engine::params::id_of(&image["id"]).ok_or("Missing placed image")?;
    app.session.execute("select.set", &json!({"ids":[image]}))?;
    settle(app, ctx);
    let node = app.session.doc()?.get(frame)?;
    let state: serde_json::Value = serde_json::from_str(&node.plugin_data["drawmod.state.v1"])?;
    if !state["links"].as_array().is_some_and(|links| links.iter().any(|l| l["node"] == json!(image))) {
        return Err("The dropped Design image was not converted to a drawing layer".into());
    }
    let native = base64::engine::general_purpose::STANDARD.decode(&node.plugin_data["drawmod.master.pcraft"])?;
    let imported = photocraft_io::import("canvas.pcraft", &native)?;
    if !imported.document.layers.iter().any(|l| l.name == "Dropped image") {
        return Err("The placed image is absent from the native drawing".into());
    }
    app.session.execute("node.set", &json!({"ids":[image],"props":{"x":24,"y":12,"opacity":0.6}}))?;
    settle(app, ctx);
    let snapshot = figcraft_format::save_bytes(app.session.doc()?, None)?;
    let (reopened, _) = figcraft_format::load_bytes(&snapshot)?;
    if !reopened.get(image)?.plugin_data.contains_key("holstcraft.layer.v1") {
        return Err("Layer mapping did not survive save/load".into());
    }
    let state: serde_json::Value = serde_json::from_str(&app.session.doc()?.get(frame)?.plugin_data["drawmod.state.v1"])?;
    let layer = state["links"].as_array().and_then(|links| links.last()).and_then(|l| l["layer"].as_u64()).ok_or("Missing clipping layer")?;
    app.drawmod.command("layer.setProps", json!({"layer":layer,"clipped":true}))?;
    settle(app, ctx);
    let state: serde_json::Value = serde_json::from_str(&app.session.doc()?.get(frame)?.plugin_data["drawmod.state.v1"])?;
    if !state["links"].as_array().is_some_and(|links| !links.is_empty() && links.iter().all(|l| l["protected"] == true)) {
        return Err("A clipping stack was not protected in Design".into());
    }
    for link in state["links"].as_array().ok_or("Missing protected links")? {
        let id = figcraft_engine::params::id_of(&link["node"]).ok_or("Missing protected node")?;
        if !app.session.doc()?.get(id)?.locked {
            return Err("A dependent layer is editable in Design".into());
        }
    }
    app.drawmod.command("layer.delete", json!({"layer":layer}))?;
    settle(app, ctx);
    if !app.drawmod.inspect()["error"].as_str().unwrap_or("").is_empty() || app.session.doc()?.node(image).is_some() {
        return Err(format!("Deleting a drawing layer did not synchronize Design: {}", app.drawmod.inspect()).into());
    }
    println!("PASS: Background, image import, layer edits, clipping protection, deletion and saved mappings synchronize.");
    Ok(())
}
