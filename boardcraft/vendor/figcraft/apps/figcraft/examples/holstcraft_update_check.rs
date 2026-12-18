fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = &figcraft_ui_egui::UPDATE_APP;
    let http = craft_update::Http::new("HolstCraft-update-check")?;
    let release = craft_update::check_for_update(app, &http, "0.20.0").map_err(|e|format!("{e:?}"))?.ok_or("No update offered")?;
    if release.tag != "v0.21.0" { return Err("Unexpected release".into()); }
    let stems: Vec<_> = app.stems().collect();
    let asset = craft_update::pick_asset(&release, &stems, craft_update::Platform::current().ok_or("Unknown platform")?, &[craft_update::PackageKind::PortableZip]).ok_or("No Windows portable package")?;
    if asset.0.sha256.is_none() { return Err("Missing checksum".into()); }
    if craft_update::check_for_update(app, &http, figcraft_ui_egui::HOLSTCRAFT_VERSION).map_err(|e|format!("{e:?}"))?.is_some() { return Err("Current version offered itself".into()); }
    println!("PASS: older HolstCraft sees {} and {}, current version is up to date", release.tag, asset.0.name);
    Ok(())
}
