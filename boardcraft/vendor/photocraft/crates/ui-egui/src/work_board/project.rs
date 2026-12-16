//! Project snapshots shared by the UI and its headless integration check.
use photocraft_doc::Document;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Placement {
    pub(crate) id: u64,
    pub(crate) position: [f32; 2],
    pub(crate) width: f32,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Project {
    pub(crate) version: u32,
    pub(crate) camera: [f32; 2],
    pub(crate) zoom: f32,
    pub(crate) documents: Vec<ProjectDocument>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ProjectDocument {
    pub(crate) file: String,
    pub(crate) name: String,
    pub(crate) position: [f32; 2],
    pub(crate) width: f32,
}

pub(crate) type Loaded = (Project, Vec<Document>, Vec<String>);

/// Writes immutable document generations first, then replaces the manifest. Earlier generations
/// stay on disk; an interrupted save never destroys the previous project's documents.
pub(crate) fn save_project(folder: &Path, camera: [f32; 2], zoom: f32, snapshots: Vec<(Placement, Arc<Document>)>) -> Result<String, String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let generation = format!("snapshot-{}", chrono::Utc::now().timestamp_nanos_opt().ok_or("Clock out of range")?);
    std::fs::create_dir(folder.join(&generation)).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    for (i, (placement, doc)) in snapshots.into_iter().enumerate() {
        let file = format!("{generation}/{i}-{}.pcraft", placement.id);
        let exported = photocraft_io::export(&doc, "pcraft", &Default::default()).map_err(|e| e.to_string())?;
        warnings.extend(exported.warnings);
        std::fs::write(folder.join(&file), exported.bytes).map_err(|e| e.to_string())?;
        entries.push(ProjectDocument { file, name: doc.name.clone(), position: placement.position, width: placement.width });
    }
    let project = Project { version: 1, camera, zoom, documents: entries };
    let bytes = serde_json::to_vec_pretty(&project).map_err(|e| e.to_string())?;
    let temporary = folder.join(format!("{generation}.json.tmp"));
    std::fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(temporary, folder.join("board.json")).map_err(|e| e.to_string())?;
    if warnings.is_empty() { Ok("Project snapshot saved".into()) } else { Ok(format!("{}: {}", "Saved with warnings", warnings.join("; "))) }
}

pub(crate) fn load_project(folder: &Path) -> Result<Loaded, String> {
    let bytes = std::fs::read(folder.join("board.json")).map_err(|e| e.to_string())?;
    let project: Project = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if project.version != 1
        || !project.zoom.is_finite()
        || !(0.02..=8.0).contains(&project.zoom)
        || !project.camera.iter().all(|v| v.is_finite())
        || project.documents.len() > 10_000
    {
        return Err("Unsupported or invalid board project".into());
    }
    let folder = folder.canonicalize().map_err(|e| e.to_string())?;
    let mut documents = Vec::new();
    let mut warnings = Vec::new();
    for entry in &project.documents {
        let relative = Path::new(&entry.file);
        if !relative.components().all(|p| matches!(p, Component::Normal(_)))
            || !entry.position.iter().all(|v| v.is_finite())
            || !entry.width.is_finite()
            || !(1.0..=100_000.0).contains(&entry.width)
        {
            return Err("Invalid document placement or path".into());
        }
        let path = folder.join(relative).canonicalize().map_err(|e| e.to_string())?;
        if !path.starts_with(&folder) {
            return Err("Document is outside the project folder".into());
        }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let mut imported = photocraft_io::import(&entry.file, &bytes).map_err(|e| e.to_string())?;
        imported.document.name.clone_from(&entry.name);
        warnings.extend(imported.warnings);
        documents.push(imported.document);
    }
    Ok((project, documents, warnings))
}
