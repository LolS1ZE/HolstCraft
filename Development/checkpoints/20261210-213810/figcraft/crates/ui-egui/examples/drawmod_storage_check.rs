//! Regression check for the storage contract used by frame-bound DrawMod.
use base64::Engine as _;
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut raster = photocraft_engine::Session::new();
    raster.execute("file.new", json!({"width":1920,"height":1920,"background":"transparent"}))?;
    raster.execute("layer.new.layer", json!({"name":"Original paint"}))?;
    raster.execute("paint.stroke", json!({"points":[[80,80],[1800,1800]],"size":12,"color":"#00c994"}))?;
    let source = &raster.active().ok_or("Missing raster")?.doc;
    let native = photocraft_io::export(source, "pcraft", &Default::default())?.bytes;
    let pixels = photocraft_compose::thumbnail(source, 128).pixels;
    let layers = source.layers.len();
    let mut board = figcraft_engine::Session::new();
    let created = board.execute("node.create", &json!({"type":"frame","width":1920,"height":1920}))?;
    let id = figcraft_engine::params::id_of(&created["id"]).ok_or("Missing frame")?;
    let master = base64::engine::general_purpose::STANDARD.encode(&native);
    board.execute("node.set", &json!({"ids":[id],"props":{"pluginData":{"drawmod.master.pcraft":master,"drawmod.state.v1":json!({"version":1,"master":[1920,1920],"canvas":[1920,1920],"preview":null,"generation":1,"resizes":[]}).to_string()}}}))?;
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
    println!(
        "PASS: 1920px layered master survives shrink, aspect change, restore, enlargement and native FigCraft save/load byte-for-byte; raster layers and pixels preserved."
    );
    Ok(())
}
