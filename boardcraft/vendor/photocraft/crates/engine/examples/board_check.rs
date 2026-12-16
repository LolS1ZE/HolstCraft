//! End-to-end storage check, using the exact same project module as the board UI.
#[path = "../../ui-egui/src/work_board/project.rs"]
mod project;

use photocraft_engine::Session;
use project::{Placement, Project, ProjectDocument, load_project, save_project};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let temporary = tempfile::tempdir()?;
    let folder = temporary.path();
    let mut session = Session::new();
    session.execute("file.new", json!({"width":40,"height":30,"background":"white"}))?;
    session.execute("layer.new.layer", json!({"name":"Paint"}))?;
    session.execute("paint.stroke", json!({"points":[[8,15],[32,15]],"size":3,"color":"#ff0000"}))?;
    let first = session.active().ok_or("Missing first document")?.doc.clone();
    let psd = photocraft_io::export(&first, "psd", &Default::default())?;
    let from_psd = photocraft_io::import("sample.psd", &psd.bytes)?;
    if from_psd.document.layers.len() != first.layers.len()
        || photocraft_compose::thumbnail(&from_psd.document, 64).pixels != photocraft_compose::thumbnail(&first, 64).pixels
    {
        return Err("The layered PSD round trip changed the document".into());
    }
    let first = std::sync::Arc::new(from_psd.document);
    session.execute("file.new", json!({"width":32,"height":24,"background":"white"}))?;
    let second = session.active().ok_or("Missing second document")?.doc.clone();
    let snapshots = || {
        vec![
            (Placement { id: first.id.0, position: [-240.0, 10.0], width: 200.0 }, first.clone()),
            (Placement { id: second.id.0, position: [40.0, 10.0], width: 160.0 }, second.clone()),
        ]
    };
    save_project(folder, [70.0, 80.0], 0.75, snapshots())?;
    let old_manifest: Project = serde_json::from_slice(&std::fs::read(folder.join("board.json"))?)?;
    let old_document = folder.join(&old_manifest.documents[0].file);
    let old_bytes = std::fs::read(&old_document)?;
    let (manifest, loaded, warnings) = load_project(folder)?;
    if !warnings.is_empty()
        || loaded.len() != 2
        || loaded[0].layers.len() != first.layers.len()
        || loaded[0].layers.len() <= loaded[1].layers.len()
        || manifest.documents[0].position[0] >= manifest.documents[1].position[0]
    {
        return Err(format!("Layer/placement round trip failed: {warnings:?}").into());
    }
    for (loaded, source) in loaded.iter().zip([&*first, &*second]) {
        if photocraft_compose::thumbnail(loaded, 64).pixels != photocraft_compose::thumbnail(source, 64).pixels {
            return Err("Saved document pixels changed".into());
        }
    }
    save_project(folder, [90.0, 80.0], 1.0, snapshots())?;
    if std::fs::read(old_document)? != old_bytes {
        return Err("Previous snapshot changed".into());
    }
    load_project(folder)?;
    let invalid = Project {
        version: 1,
        camera: [0.0, 0.0],
        zoom: 1.0,
        documents: vec![ProjectDocument { file: "../outside.pcraft".into(), name: "outside".into(), position: [0.0, 0.0], width: 100.0 }],
    };
    std::fs::write(folder.join("board.json"), serde_json::to_vec(&invalid)?)?;
    if load_project(folder).is_ok() {
        return Err("An escaping document path was accepted".into());
    }
    println!("PASS: layered PSD import/export, separate layered documents, pixel round trip, placement, repeated save, previous snapshot, path validation");
    Ok(())
}
