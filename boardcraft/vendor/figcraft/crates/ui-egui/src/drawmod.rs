//! Frame-bound PhotoCraft editing. The full-resolution native document is embedded in the
//! frame's persisted plugin data; resizing the frame never resamples that document.
use crate::{FigApp, RightTab};
use base64::Engine as _;
use egui::{Rect, Ui};
use figcraft_doc::{NodeId, NodeKind};
use photocraft_ui_egui::embedded::{DrawingSnapshot, Editor, LayerImage};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

const META: &str = "drawmod.state.v1";
const MASTER: &str = "drawmod.master.pcraft";
const PREVIEW: &str = "drawmod.preview.v1";
const LAYER: &str = "holstcraft.layer.v1";
const DESIGN: &str = "holstcraft.design.v1";
const GENERATED_IMAGE: &str = "holstcraft.generated-image.v1";

mod artist_check;
#[doc(hidden)]
pub use artist_check::check_artist_workflow;

#[doc(hidden)]
pub fn check_tablet_shortcuts_and_exports() -> Result<(), String> {
    let ctx = egui::Context::default();
    crate::framework::install_headless(&ctx);
    install(&ctx);
    let mut session = figcraft_engine::Session::new();
    let created =
        session.execute("node.create", &json!({"type":"frame","width":160,"height":120,"props":{"fill":"#FFFFFF"}})).map_err(|e| e.to_string())?;
    let id = figcraft_engine::params::id_of(&created["id"]).ok_or("Missing input test frame")?;
    session.execute("select.set", &json!({"ids":[id]})).map_err(|e| e.to_string())?;
    session.execute("view.set", &json!({"cx":80,"cy":60,"zoom":2})).map_err(|e| e.to_string())?;
    let mut app = FigApp::new(session, Box::new(crate::NoServices));
    app.ui.home = false;
    app.ui.right_tab = RightTab::DrawMod;
    let mut clean = Vec::new();
    for step in 0..24 {
        if step == 4 {
            let editor = app.drawmod.editor.as_mut().ok_or("No tablet test editor")?;
            clean = editor.snapshot()?.1;
            editor.command("paint.stroke", json!({"points":[[20,20],[100,80]],"size":12,"color":"#D00000"}))?;
            if editor.snapshot()?.1 == clean {
                return Err("Missing test stroke before tablet undo".into());
            }
        }
        let pos = rect(&app, id).map(|area| area.center()).filter(|pos| pos.is_finite()).unwrap_or(egui::pos2(600.0, 400.0));
        let mut events = vec![egui::Event::PointerMoved(pos)];
        if step == 6 || step == 7 {
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: step == 6,
                modifiers: Default::default(),
            });
        }
        for (at, key, modifiers) in [(9, egui::Key::Escape, egui::Modifiers::NONE), (12, egui::Key::Z, egui::Modifiers::CTRL)] {
            if step == at {
                for pressed in [true, false] {
                    events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
                }
            }
        }
        pen_input(&ctx, 0.0, [0.0, 0.0], 0.0, false);
        let mut input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
            ..Default::default()
        };
        app.before_input(&ctx);
        app.drawmod_raw_input(&ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(editor) = &mut app.drawmod.editor {
                editor.tick(&ctx);
            }
            app.ui(ui);
        });
        output.textures_delta.clear();
        if app.ui.context_menu.is_some() {
            return Err("Pen secondary click opened the Design context menu".into());
        }
    }
    let editor = app.drawmod.editor.as_ref().ok_or("No editor after pen shortcut")?;
    if editor.snapshot()?.1 != clean {
        return Err("A rapid synthetic Ctrl+Z while the pen hovers failed to undo the raster stroke".into());
    }
    for format in ["psd", "tiff", "webp", "ora", "pcraft"] {
        let name = format!("test.{format}");
        let (bytes, warnings) = editor.export_copy_bytes(&name)?;
        // WebP is a flattened image format; the native exporter must report that loss.
        let expected_warnings = if format == "webp" {
            warnings.len() == 1 && warnings[0].contains("flattened")
        } else if format == "ora" {
            warnings.len() == 1 && warnings[0] == "metadata (XMP, EXIF, text) is not saved to OpenRaster"
        } else {
            warnings.is_empty()
        };
        if bytes.is_empty() || !expected_warnings {
            return Err(format!("Export {format}: {warnings:?}"));
        }
        let imported = photocraft_io::import(&name, &bytes).map_err(|e| e.to_string())?;
        if imported.document.size.width != 160 || imported.document.size.height != 120 {
            return Err(format!("{format} export changed image dimensions"));
        }
        if matches!(format, "psd" | "ora" | "pcraft") && imported.document.layers.len() != 2 {
            return Err(format!("{format} export lost the two native layers"));
        }
    }
    let source_id = editor.document_id();
    let original = app.session.doc().map_err(|e| e.to_string())?.get(id).map_err(|e| e.to_string())?.plugin_data[MASTER].clone();
    app.ui.right_tab = RightTab::Design;
    app.drawmod.native_ui = true;
    app.drawmod.native_source = source_id;
    app.drawmod.command("file.new", json!({"width":64,"height":32,"background":"white"}))?;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.ui(ui));
    output.textures_delta.clear();
    if app.session.doc().map_err(|e| e.to_string())?.get(id).map_err(|e| e.to_string())?.plugin_data[MASTER] != original || frame(&app) == Some(id) {
        return Err("A new raster automation document overwrote the source canvas".into());
    }
    for preset in [None, Some("figcraft"), Some("dark"), Some("light"), Some("medium"), Some("studio")] {
        app.session.prefs.raster_workspace["appearance"] = preset.map_or(serde_json::Value::Null, |preset| json!({"preset":preset,"custom":false}));
        for base in [crate::theme::Tokens::dark(), crate::theme::Tokens::light()] {
            let t = application_colors(&app, base);
            crate::theme::apply(&ctx, t);
            crate::theme::set_canvas_page(&ctx, t.canvas);
            let blue = egui::Color32::from_rgb(42, 85, 212);
            if [t.accent, t.accent_hover, t.accent_text, t.focus, crate::theme::canvas_accent(&ctx)].iter().any(|color| *color != blue) {
                return Err(format!("Preset {preset:?} retains a non-blue application accent"));
            }
            if t.selected_row.g() > t.selected_row.b() || t.selected_row_child.g() > t.selected_row_child.b() {
                return Err(format!("Preset {preset:?} retains green layer selection"));
            }
        }
    }
    println!(
        "PASS: pen-hover secondary click stays in raster UI, rapid synthetic Ctrl+Z undoes paint; PSD/TIFF/WebP/ORA/pcraft export round trips; new documents get separate canvases."
    );
    Ok(())
}

#[doc(hidden)]
pub fn check_board_camera() -> Result<(), String> {
    let ctx = egui::Context::default();
    crate::framework::install_headless(&ctx);
    install(&ctx);
    let mut session = figcraft_engine::Session::new();
    let created =
        session.execute("node.create", &json!({"type":"frame","width":400,"height":300,"props":{"fill":"#FFFFFF"}})).map_err(|e| e.to_string())?;
    let id = figcraft_engine::params::id_of(&created["id"]).ok_or("Missing camera test frame")?;
    session.execute("select.set", &json!({"ids":[id]})).map_err(|e| e.to_string())?;
    let mut app = FigApp::new(session, Box::new(crate::NoServices));
    app.ui.home = false;
    app.ui.right_tab = RightTab::DrawMod;
    let mut checked = 0;
    let mut painted = Vec::new();
    for step in 0..50 {
        if step >= 4 {
            if step == 4 {
                let editor = app.drawmod.editor.as_mut().ok_or("Missing camera editor")?;
                editor.command("paint.stroke", json!({"points":[[20,20],[180,100]],"size":12,"color":"#D00000"}))?;
                painted = editor.snapshot()?.1;
            }
            let angle = [0.0, 13.0, 45.0, 90.0, 137.0, 180.0, 270.0, 359.0, -37.0][(step / 3) % 9];
            app.session.execute("node.set", &json!({"ids":[id],"props":{"rotation":angle,"x":200.25,"y":250.75}})).map_err(|e| e.to_string())?;
            app.ui.right_tab = if step % 10 == 0 { RightTab::Design } else { RightTab::DrawMod };
            let zoom = [0.35, 0.7, 1.33, 2.5, 6.0][(step / 4) % 5];
            app.session
                .execute("view.set", &json!({"zoom":zoom,"cx":120.25+(step as f64*7.3),"cy":75.75+(step as f64*3.1)}))
                .map_err(|e| e.to_string())?;
        }
        let pos = app.canvas.rect.center();
        let mut events = if step >= 8 {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(13.5, -19.25),
                    modifiers: if step % 2 == 0 { egui::Modifiers::CTRL } else { egui::Modifiers::NONE },
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                },
            ]
        } else {
            Vec::new()
        };
        if (26..=34).contains(&step) {
            let pos = pos + egui::vec2((step as f32 - 26.0) * 11.25, (step as f32 - 26.0) * -7.5);
            events = vec![egui::Event::PointerMoved(pos)];
            if step == 26 || step == 34 {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Middle,
                    pressed: step == 26,
                    modifiers: Default::default(),
                });
            }
        }
        let mut input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(if step < 25 { 1.0 } else { 1.25 });
        app.before_input(&ctx);
        app.drawmod_raw_input(&ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(editor) = &mut app.drawmod.editor {
                editor.tick(&ctx);
            }
            app.ui(ui);
        });
        output.textures_delta.clear();
        if step >= 4
            && app.ui.right_tab == RightTab::DrawMod
            && let Some(area) = rect(&app, id)
            && area.intersects(app.canvas.rect)
        {
            let actual = app.drawmod.editor.as_ref().and_then(Editor::canvas_mapping).ok_or("No native camera mapping")?;
            for (actual, expected) in actual.into_iter().zip(corners(&app, id).ok_or("Rotated canvas has no geometry")?) {
                let error = egui::pos2(actual[0], actual[1]).distance(expected);
                if error > 0.1 {
                    return Err(format!("Drawing camera jumps away from board at step {step}: {actual:?} vs {expected:?} ({error}px)"));
                }
            }
            checked += 1;
        }
        if step >= 4 && app.drawmod.editor.as_ref().ok_or("Lost rotated editor")?.snapshot()?.1 != painted {
            return Err(format!("Canvas rotation/mode switch changed drawing pixels at step {step}"));
        }
        if step >= 4 && app.ui.right_tab == RightTab::Design {
            let board = preview(&mut app).ok_or("Missing Design preview after rotation")?;
            let pixels = figcraft_render::render_node(&board, id, 0.5).ok_or("Rotated canvas did not render in Design")?;
            let png = figcraft_render::encode_png(&pixels)?;
            let image = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
            if !image.pixels().any(|p| p[0] > 120 && p[1] < 80 && p[2] < 80 && p[3] > 128) {
                return Err(format!("Paint disappeared from the actual Design render at step {step}"));
            }
        }
    }
    if checked < 20 {
        return Err("Camera test did not cover enough visible views".into());
    }
    // A Design mirror is expressed in frame-local coordinates, including when that frame
    // has a different aspect ratio or is itself rotated. Check actual transformed paint.
    let centroid = |bytes: &[u8]| -> Result<(f64, f64), String> {
        let pixels = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgba8();
        let mut sum = [0.0; 3];
        for (x, y, p) in pixels.enumerate_pixels() {
            if p[0] > 120 && p[1] < 80 && p[2] < 80 && p[3] > 128 {
                sum[0] += x as f64 + 0.5;
                sum[1] += y as f64 + 0.5;
                sum[2] += 1.0;
            }
        }
        if sum[2] == 0.0 {
            return Err("Transformed paint disappeared".into());
        }
        Ok((sum[0] / sum[2], sum[1] / sum[2]))
    };
    let before = centroid(&painted)?;
    let link = app.drawmod.stored.as_ref().and_then(|s| s.links.first()).ok_or("Missing Design layer mirror")?.node;
    app.session.execute("node.set", &json!({"ids":[id],"props":{"width":800,"height":300,"rotation":37}})).map_err(|e| e.to_string())?;
    app.session
        .execute("node.set", &json!({"ids":[link],"props":{"x":100,"y":80,"width":200,"height":120,"rotation":30}}))
        .map_err(|e| e.to_string())?;
    let transform = app.session.doc().map_err(|e| e.to_string())?.get(link).map_err(|e| e.to_string())?.transform;
    let expected = transform * figcraft_geom::Point::new(before.0 * 200.0 / 400.0, before.1 * 120.0 / 300.0);
    let mut state = std::mem::take(&mut app.drawmod);
    sync_host(&mut app, &mut state)?;
    flush(&mut app, &mut state)?;
    app.drawmod = state;
    let actual = centroid(&app.drawmod.editor.as_ref().ok_or("Missing transformed editor")?.snapshot()?.1)?;
    if (actual.0 - expected.x * 400.0 / 800.0).abs() > 2.0 || (actual.1 - expected.y).abs() > 2.0 {
        return Err(format!("Design layer geometry disagrees with raster paint: {actual:?} vs {expected:?}"));
    }
    let target = app.session.doc().map_err(|e| e.to_string())?.world_transform(id) * figcraft_geom::Point::new(520.0, 200.0);
    app.session.execute("view.set", &json!({"cx":target.x,"cy":target.y,"zoom":2})).map_err(|e| e.to_string())?;
    for step in 0..16 {
        let [o, x, y] = corners(&app, id).ok_or("Missing rotated brush geometry")?;
        let pos = o + (x - o) * ((250.0 + step as f32) / 400.0) + (y - o) * (200.0 / 300.0);
        let mut events = vec![egui::Event::PointerMoved(pos)];
        if step == 3 || step == 11 {
            events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: step == 3, modifiers: Default::default() });
        }
        let mut input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
            ..Default::default()
        };
        app.before_input(&ctx);
        app.drawmod_raw_input(&ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(editor) = &mut app.drawmod.editor {
                editor.tick(&ctx);
            }
            app.ui(ui);
        });
        output.textures_delta.clear();
    }
    let painted = app.drawmod.editor.as_ref().ok_or("Missing rotated brush editor")?.snapshot()?.1;
    let pixels = image::load_from_memory(&painted).map_err(|e| e.to_string())?.to_rgba8();
    if pixels.get_pixel(258, 200).0[..3].iter().any(|channel| *channel > 80) {
        return Err("Mouse brush on rotated canvas missed its document coordinate".into());
    }
    println!("PASS: rotated canvas follows board pan/zoom at arbitrary angles; mode switches preserve painted pixels.");
    Ok(())
}

#[doc(hidden)]
pub fn check_hosted_dialog_input() -> Result<(), String> {
    let ctx = egui::Context::default();
    crate::framework::install_headless(&ctx);
    install(&ctx);
    ctx.enable_accesskit();
    let mut session = figcraft_engine::Session::new();
    let created =
        session.execute("node.create", &json!({"type":"frame","width":160,"height":120,"props":{"fill":"#FFFFFF"}})).map_err(|e| e.to_string())?;
    let id = figcraft_engine::params::id_of(&created["id"]).ok_or("Missing dialog test frame")?;
    session.execute("select.set", &json!({"ids":[id]})).map_err(|e| e.to_string())?;
    let mut app = FigApp::new(session, Box::new(crate::NoServices));
    app.ui.home = false;
    app.ui.right_tab = RightTab::DrawMod;
    for dialog in ["edit.contentAwareFill", "filter.blur.gaussianBlur", "image.adjustments.brightnessContrast"] {
        let mut cancel = None;
        for step in 0..18 {
            if step == 4 {
                let editor = app.drawmod.editor.as_mut().ok_or("Missing dialog editor")?;
                if dialog == "edit.contentAwareFill" {
                    editor.command("layer.new.layer", json!({"name":"Fill source"}))?;
                    editor.command("paint.stroke", json!({"points":[[0,30],[160,30]],"size":40,"color":"#237A45"}))?;
                }
                editor.command("select.rect", json!({"x":65,"y":25,"width":20,"height":20}))?;
                editor.menu_command(dialog, json!({}))?;
            }
            let mut events = Vec::new();
            if step == 13 || step == 14 {
                let pos = cancel.ok_or("Content-Aware Fill Cancel button not exposed")?;
                events.push(egui::Event::PointerMoved(pos));
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 13,
                    modifiers: Default::default(),
                });
            }
            let mut input = egui::RawInput {
                events,
                focused: true,
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
                time: Some(ctx.input(|i| i.time) + 1.0 / 30.0),
                ..Default::default()
            };
            app.before_input(&ctx);
            app.drawmod_raw_input(&ctx, &mut input);
            let mut output = ctx.run_ui(input, |ui| {
                if let Some(editor) = &mut app.drawmod.editor {
                    editor.tick(&ctx);
                }
                app.ui(ui);
            });
            output.textures_delta.clear();
            if let Some(tree) = output.platform_output.accesskit_update {
                for (_, node) in tree.nodes {
                    if node.label() == Some("Cancel")
                        && let Some(bounds) = node.bounds()
                    {
                        cancel = Some(egui::pos2(((bounds.x0 + bounds.x1) / 2.0) as f32, ((bounds.y0 + bounds.y1) / 2.0) as f32));
                    }
                }
            }
        }
        if app.drawmod.editor.as_ref().is_none_or(|editor| editor.open_dialogs() != 0) {
            return Err(format!(
                "{dialog} did not respond to Cancel at {cancel:?}; hit {:?}, modal {:?}",
                cancel.and_then(|pos| ctx.layer_id_at(pos)),
                ctx.memory(|m| m.top_modal_layer())
            ));
        }
    }
    for output in ["new", "duplicate"] {
        let before = app.drawmod.editor.as_ref().ok_or("Missing fill editor")?.layer_images(None)?.len();
        let editor = app.drawmod.editor.as_mut().ok_or("Missing fill editor")?;
        let source = editor.layer_images(None)?.into_iter().find(|layer| layer.name == "Fill source").ok_or("Missing fill source")?.id;
        editor.command("layer.select", json!({"layer":source}))?;
        editor.command("select.rect", json!({"x":65,"y":25,"width":12,"height":12}))?;
        editor.command("edit.contentAwareFill", json!({"output":output}))?;
        for _ in 0..3 {
            let mut input =
                egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))), ..Default::default() };
            app.before_input(&ctx);
            app.drawmod_raw_input(&ctx, &mut input);
            let mut pass = ctx.run_ui(input, |ui| app.ui(ui));
            pass.textures_delta.clear();
        }
        let editor = app.drawmod.editor.as_ref().ok_or("Missing fill editor")?;
        let background = app.drawmod.stored.as_ref().ok_or("Missing layer map")?.background;
        let layers = editor.layer_images(background)?;
        if editor.layer_images(None)?.len() != before + 1 {
            return Err(format!("Fill output {output} created no layer"));
        }
        let stored = app.drawmod.stored.as_ref().ok_or("Missing synchronized layer map")?;
        for layer in layers {
            let link = stored.links.iter().find(|link| link.layer == layer.id).ok_or("Fill-created layer has no Design mirror")?;
            let node = app.session.doc().map_err(|e| e.to_string())?.get(link.node).map_err(|e| e.to_string())?;
            if node.name != layer.name || node.fills.is_empty() {
                return Err("Fill-created layer lost its Design name or pixels".into());
            }
        }
    }
    println!("PASS: hosted Content-Aware Fill Cancel click and fill-created new/duplicate layer mirrors.");
    Ok(())
}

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

pub fn check_brush_input(ctx: &egui::Context) -> Result<(), String> {
    for pen in [false, true] {
        let mut editor = Editor::new(ctx);
        editor.create(400, 400)?;
        let before = editor.snapshot()?.1;
        let area = Rect::from_min_max(egui::pos2(400.0, 200.0), egui::pos2(800.0, 600.0));
        for step in 0..12 {
            let pos = egui::pos2(460.0 + step as f32 * 12.0, 270.0 + step as f32 * 10.0);
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if step == 2 || step == 9 {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 2,
                    modifiers: Default::default(),
                });
            }
            if pen {
                pen_input(ctx, 0.7, [0.1, 0.2], 0.0, false);
            } else {
                pen_left(ctx);
            }
            let mut input = egui::RawInput {
                events,
                focused: true,
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
                time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
                ..Default::default()
            };
            editor.raw_input(ctx, &mut input);
            let mut output = ctx.run_ui(input, |ui| {
                editor.tick(ctx);
                let mut child = ui.new_child(egui::UiBuilder::new().id_salt("brush-input-regression").max_rect(area));
                child.set_clip_rect(area);
                editor.canvas(&mut child, area);
            });
            output.textures_delta.clear();
        }
        if editor.snapshot()?.1 == before {
            return Err(format!("Brush did not paint (pen={pen}): {}", editor.inspect()));
        }
    }
    pen_left(ctx);
    Ok(())
}

pub fn check_board_brush() -> Result<(), String> {
    check_design_art()?;
    struct Recovery(std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>);
    impl crate::Services for Recovery {
        fn copy_unsaved(&mut self, session: &figcraft_engine::Session) -> bool {
            let Ok(doc) = session.doc() else { return false };
            let Ok(bytes) = figcraft_format::save_bytes(doc, None) else { return false };
            let Ok(mut saved) = self.0.lock() else { return false };
            saved.push(bytes);
            true
        }
    }
    let saved = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let ctx = egui::Context::default();
    crate::framework::install_headless(&ctx);
    install(&ctx);
    let mut session = figcraft_engine::Session::new();
    let created =
        session.execute("node.create", &json!({"type":"frame","width":400,"height":400,"props":{"fill":"#FFFFFF"}})).map_err(|e| e.to_string())?;
    let id = figcraft_engine::params::id_of(&created["id"]).ok_or("Missing brush test frame")?;
    session.execute("select.set", &json!({"ids":[id]})).map_err(|e| e.to_string())?;
    session.execute("view.set", &json!({"zoom":1,"cx":200,"cy":200})).map_err(|e| e.to_string())?;
    let mut app = FigApp::new(session, Box::new(Recovery(saved.clone())));
    app.ui.home = false;
    app.ui.right_tab = RightTab::DrawMod;
    let mut before = Vec::new();
    for step in 0..22 {
        let area = rect(&app, id).unwrap_or(Rect::from_min_size(egui::pos2(400.0, 200.0), egui::vec2(400.0, 400.0)));
        let pos = area.center() + egui::vec2((step as f32 - 14.0) * 8.0, (step as f32 - 14.0) * 6.0);
        let mut events = Vec::new();
        if step >= 8 {
            events.push(egui::Event::PointerMoved(pos));
        }
        if step == 10 || step == 18 {
            events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: step == 10, modifiers: Default::default() });
        }
        let mut input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
            ..Default::default()
        };
        app.before_input(&ctx);
        app.drawmod_raw_input(&ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(editor) = &mut app.drawmod.editor {
                editor.tick(&ctx);
            }
            app.ui(ui);
        });
        output.textures_delta.clear();
        if step == 6 {
            app.drawmod = State::default();
        }
        if step == 8 {
            before = app.drawmod.editor.as_ref().ok_or("No board editor")?.snapshot()?.1;
            let cached = preview(&mut app).ok_or("No cached board")?;
            {
                let ds = app.session.ds_mut().map_err(|e| e.to_string())?;
                ds.view.cx += 0.001;
                ds.revision += 1;
            }
            let moved = preview(&mut app).ok_or("No moved board")?;
            if !std::sync::Arc::ptr_eq(&cached, &moved) {
                return Err("Moving the camera rebuilt the board document".into());
            }
        }
    }
    let editor = app.drawmod.editor.as_ref().ok_or("No board editor")?;
    if editor.snapshot()?.1 == before {
        return Err(format!("Composed board refused brush input: {}", app.drawmod.inspect()));
    }
    // A final edit after the last canvas pass must be included in the mode-switch save.
    let metadata: serde_json::Value =
        serde_json::from_str(&app.session.doc().map_err(|e| e.to_string())?.get(id).map_err(|e| e.to_string())?.plugin_data[META])
            .map_err(|e| e.to_string())?;
    let background = metadata["background"].as_u64().ok_or("No Background for synchronization check")?;
    app.drawmod.command("layer.setProps", json!({"layer":background,"locked":false}))?;
    app.drawmod.command("layer.select", json!({"layer":background}))?;
    app.drawmod.command("paint.stroke", json!({"points":[[12,12],[90,12]],"size":10,"color":"#000000"}))?;
    app.ui.right_tab = RightTab::Design;
    sync_mode(&mut app, &ctx);
    let copies = saved.lock().map_err(|e| e.to_string())?;
    let bytes = copies.last().ok_or("Switching mode did not request autosave")?;
    let (reopened, _) = figcraft_format::load_bytes(bytes).map_err(|e| e.to_string())?;
    let pixels = figcraft_render::render_node(&reopened, id, 1.0).ok_or("No Design render after mode switch")?;
    let offset = (12 * pixels.width() as usize + 40) * 4;
    let pixel = pixels.data().get(offset..offset + 4).ok_or("No synchronized stroke pixel")?;
    if pixel[0] > 100 || pixel[1] > 100 || pixel[2] > 100 || pixel[3] < 200 {
        return Err("The last drawing edit was missing in the Design autosave".into());
    }
    drop(copies);
    let count = app.session.doc().map_err(|e| e.to_string())?.nodes().count();
    choose_canvas(&mut app);
    if app.session.doc().map_err(|e| e.to_string())?.nodes().count() != count {
        return Err("Choosing Canvas created a fixed square".into());
    }
    for step in 0..10 {
        let progress = ((step as f32 - 2.0) / 5.0).clamp(0.0, 1.0);
        let pos = app.canvas.rect.min + egui::vec2(80.0 + 240.0 * progress, 90.0 + 120.0 * progress);
        let mut events = vec![egui::Event::PointerMoved(pos)];
        if step == 2 || step == 7 {
            events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: step == 2, modifiers: Default::default() });
        }
        let mut input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
            time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
            ..Default::default()
        };
        app.before_input(&ctx);
        app.drawmod_raw_input(&ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| app.ui(ui));
        output.textures_delta.clear();
    }
    let selected = app.session.selection().first().copied().ok_or("No dragged canvas")?;
    let canvas = app.session.doc().map_err(|e| e.to_string())?.get(selected).map_err(|e| e.to_string())?;
    if canvas.plugin_data.get("holstcraft.canvas").map(String::as_str) != Some("true") || canvas.width <= canvas.height * 1.5 || canvas.width >= 600.0
    {
        return Err(format!("Canvas did not retain the drawn rectangle: {} x {}", canvas.width, canvas.height));
    }
    Ok(())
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
    #[serde(default)]
    background_fill: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hidden_fills: Option<Vec<bool>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frame: Option<NodeId>,
}

#[derive(Clone, Serialize, Deserialize)]
struct LayerLink {
    layer: u64,
    node: NodeId,
    protected: bool,
    #[serde(default)]
    design: Option<u64>,
    /// Signature of the board image and its placement in original canvas coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<u64>,
}

#[derive(Default)]
pub struct State {
    native_ui: bool,
    native_source: Option<u64>,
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
    hidden_source: Option<std::sync::Weak<figcraft_doc::Document>>,
    host_revision: u64,
    host_document: Option<std::sync::Weak<figcraft_doc::Document>>,
    background_key: String,
    canvas_tool: Option<Vec<NodeId>>,
    last_mode: Option<bool>,
    host_selection: Vec<NodeId>,
    native_selection: Vec<u64>,
    pixels: HashMap<u64, u64>,
    pending: Option<PendingDrawing>,
    links_changed: bool,
    design_revision: Option<u64>,
    removed: HashMap<u64, RemovedLayer>,
}

pub(crate) fn drop_frame(app: &FigApp, x: f64, y: f64) -> Option<(NodeId, figcraft_geom::Point)> {
    let doc = app.session.doc().ok()?;
    let point = figcraft_geom::Point::new(x, y);
    let id = figcraft_engine::drop::drop_parent(doc, app.session.page().ok()?, point, &[])?;
    let local = doc.world_transform(id).inverse() * point;
    (matches!(doc.node(id)?.kind, NodeKind::Frame) && local.x.is_finite() && local.y.is_finite()).then_some((id, local))
}

pub(crate) fn paste_destination(app: &FigApp, at: Option<(f64, f64)>, w: f64, h: f64) -> Option<(NodeId, f64, f64, f64, f64)> {
    if let Some((x, y)) = at {
        let (id, p) = drop_frame(app, x, y)?;
        return Some((id, p.x, p.y, w, h));
    }
    let selection = app.session.selection();
    let [selected] = selection.as_slice() else { return None };
    let doc = app.session.doc().ok()?;
    let target = doc.node(*selected)?;
    let id = frame(app)?;
    let canvas = doc.node(id)?;
    if canvas.locked
        || !canvas.visible
        || (*selected != id
            && !target.plugin_data.contains_key(LAYER)
            && !target.fills.iter().any(|f| matches!(f.kind, figcraft_color::PaintKind::Image(_))))
    {
        return None;
    }
    let scale = (canvas.width / w).min(canvas.height / h).min(1.0);
    let (width, height) = (w * scale, h * scale);
    Some((id, (canvas.width - width) / 2.0, (canvas.height - height) / 2.0, width, height))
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

fn corners(app: &FigApp, id: NodeId) -> Option<[egui::Pos2; 3]> {
    let doc = app.session.doc().ok()?;
    let n = doc.node(id)?;
    let m = doc.world_transform(id).as_coeffs();
    let x = egui::vec2(m[0] as f32, m[1] as f32);
    let y = egui::vec2(m[2] as f32, m[3] as f32);
    if !x.is_finite() || !y.is_finite() || x.length() < 1e-8 || y.length() < 1e-8 || x.dot(y).abs() > x.length() * y.length() * 1e-5 {
        return None;
    }
    Some([
        app.to_screen(m[4], m[5]),
        app.to_screen(m[4] + n.width * m[0], m[5] + n.width * m[1]),
        app.to_screen(m[4] + n.height * m[2], m[5] + n.height * m[3]),
    ])
}

fn rect(app: &FigApp, id: NodeId) -> Option<Rect> {
    let [o, x, y] = corners(app, id)?;
    Some(Rect::from_points(&[o, x, y, x + (y - o)]))
}

fn prepare(app: &mut FigApp, ui: &Ui, state: &mut State) -> Result<(), String> {
    let id = frame(app).ok_or("Select a frame to draw in it")?;
    if corners(app, id).is_none() {
        return Err("This canvas has a singular or skewed transform; its saved drawing remains visible".into());
    }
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
        state.error.clear();
        return Ok(());
    }
    let mut editor = Editor::new(ui.ctx());
    editor.configure(&app.session.prefs.raster_workspace["native"]);
    let mut stored = if meta.is_empty() {
        let master = [current[0].round() as u32, current[1].round() as u32];
        editor.create(master[0], master[1])?;
        Stored {
            version: 1,
            master,
            canvas: current,
            preview: None,
            generation: 0,
            resizes: Vec::new(),
            background: None,
            links: Vec::new(),
            background_fill: String::new(),
            hidden_fills: None,
            frame: Some(id),
        }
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
    state.pending = None;
    state.removed.clear();
    state.host_selection.clear();
    state.native_selection = editor.selected_layers();
    state.pixels = pixel_keys(&editor.layer_images(stored.background)?);
    state.design_revision = None;
    state.links_changed = meta.is_empty() || stored.frame.is_some_and(|owner| owner != id);
    // FigCraft remaps node ids when copying a frame. Reconnect only the
    // descendants of the copy, never the originals referenced in its JSON.
    if stored.frame != Some(id) && !stored.links.is_empty() {
        let mut children = HashMap::new();
        for child in doc.subtree(id).into_iter().skip(1) {
            let Some(n) = doc.node(child) else { continue };
            if let Some(layer) = n.plugin_data.get(LAYER).or_else(|| n.plugin_data.get(DESIGN)).and_then(|v| v.parse::<u64>().ok()) {
                children.entry(layer).or_insert(child);
            }
        }
        for link in &mut stored.links {
            if !doc.is_ancestor(id, link.node)
                && let Some(local) = children.get(&link.layer)
            {
                link.node = *local;
                state.links_changed = true;
            }
        }
    }
    stored.frame = Some(id);
    state.prefs_revision = editor.settings_revision();
    state.editor = Some(editor);
    state.owner = Some((uid, id));
    state.background_key = stored.background_fill.clone();
    state.stored = Some(stored);
    state.meta = meta;
    state.error.clear();
    state.host_revision = u64::MAX;
    state.host_document = None;
    sync_host(app, state)?;
    Ok(())
}

// Design owns these objects. Render their subtrees together so paths, strokes,
// groups and masks survive without replacing the editable nodes with bitmaps.
fn design_art(node: &figcraft_doc::Node) -> bool {
    !node.plugin_data.contains_key(PREVIEW)
        && !node.plugin_data.contains_key(LAYER)
        && !node.fills.iter().any(|fill| matches!(fill.kind, figcraft_color::PaintKind::Image(_)))
}

fn check_design_art() -> Result<(), String> {
    let ctx = egui::Context::default();
    crate::framework::install_headless(&ctx);
    install(&ctx);
    let mut session = figcraft_engine::Session::new();
    let frame =
        session.execute("node.create", &json!({"type":"frame","width":160,"height":120,"props":{"fill":"#0000FF"}})).map_err(|e| e.to_string())?;
    let id = &frame["id"];
    let mut ids = Vec::new();
    for (x, y, w, h) in [(20, 20, 20, 80), (40, 50, 80, 20), (120, 20, 20, 80)] {
        let shape = session
            .execute("node.create", &json!({"type":"rectangle","parent":id,"x":x,"y":y,"width":w,"height":h,"props":{"fill":"#DDDDDD"}}))
            .map_err(|e| e.to_string())?;
        ids.push(shape["id"].clone());
    }
    session.execute("select.set", &json!({"ids":[ids[0]]})).map_err(|e| e.to_string())?;
    let mut app = FigApp::new(session, Box::new(crate::NoServices));
    app.ui.right_tab = RightTab::DrawMod;
    for hidden in [false, true, false] {
        app.session.execute("node.set", &json!({"ids":[ids[1]],"props":{"visible":!hidden}})).map_err(|e| e.to_string())?;
        ctx.run_ui(Default::default(), |ui| panel(&mut app, ui)).textures_delta.clear();
        let mut state = std::mem::take(&mut app.drawmod);
        flush(&mut app, &mut state)?;
        app.drawmod = state;
        let png = app.drawmod.editor.as_ref().ok_or("Missing vector test editor")?.snapshot()?.1;
        let image = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
        for (x, gray) in [(30, true), (80, !hidden), (130, true), (150, false)] {
            let p = image.get_pixel(x, 60);
            if (p[0] > 170) != gray || p[2] < 170 || p[3] < 240 {
                return Err(format!("Design shape missing at {x}: {p:?}"));
            }
        }
        let mut state = std::mem::take(&mut app.drawmod);
        let stored = state.stored.as_ref().ok_or("Missing vector links")?;
        let mut order: Vec<_> = stored.links.iter().map(|l| l.layer).collect();
        let shapes: Vec<_> = stored.links.iter().filter(|l| l.design.is_some()).collect();
        if shapes.len() != 3 {
            return Err("Missing individual Design layers".into());
        }
        let first = shapes[0].node;
        let second = shapes[1].node;
        let geometry = |app: &FigApp, id| app.session.doc().ok()?.node(id).filter(|n| design_art(n)).map(|n| (n.width, n.height, n.transform));
        let before = [first, second].map(|id| geometry(&app, id));
        let a = order.iter().position(|v| *v == shapes[0].layer).ok_or("Missing first")?;
        let b = order.iter().position(|v| *v == shapes[1].layer).ok_or("Missing second")?;
        order.swap(a, b);
        state.editor.as_mut().ok_or("Missing editor")?.host_order(&order, stored.background)?;
        flush(&mut app, &mut state)?;
        let doc = app.session.doc().map_err(|e| e.to_string())?;
        let children = &doc.get(state.owner.ok_or("Missing owner")?.1).map_err(|e| e.to_string())?.children;
        if children[a] != second || children[b] != first || before.contains(&None) || before != [first, second].map(|id| geometry(&app, id)) {
            return Err(format!("Drawing reorder lost editable Design geometry: {children:?}, wanted {second:?} at {a}, {first:?} at {b}"));
        }
    }
    println!("PASS: Design shapes survive Drawing reload, reordering and visibility edits.");
    Ok(())
}

fn host_png(app: &FigApp, frame: NodeId, child: Option<NodeId>, master: [u32; 2]) -> Result<Vec<u8>, String> {
    let mut doc = app.session.doc().map_err(|e| e.to_string())?.clone();
    let original = doc.node(frame).ok_or("Missing canvas")?.clone();
    let sx = master[0] as f64 / original.width;
    let sy = master[1] as f64 / original.height;
    if let Some(id) = child
        && let Some(n) = doc.node_mut(id)
    {
        let [a, b, c, d, e, f] = n.transform.as_coeffs();
        n.transform = figcraft_geom::Affine::new([a * sx, b * sy, c * sx, d * sy, e * sx, f * sy]);
        // Visibility and opacity belong to the native layer, never bake them into pixels.
        n.visible = true;
        n.opacity = 1.0;
    }
    let children = child.into_iter().collect();
    let canvas = doc.get_mut(frame).map_err(|e| e.to_string())?;
    canvas.transform = figcraft_geom::Affine::IDENTITY;
    canvas.parent = None;
    canvas.width = master[0] as f64;
    canvas.height = master[1] as f64;
    canvas.visible = true;
    canvas.opacity = 1.0;
    canvas.strokes.clear();
    canvas.effects.clear();
    canvas.clip = true;
    canvas.children = children;
    if child.is_some() {
        canvas.fills.clear();
    }
    let pixels = figcraft_render::render_area(&doc, &[frame], figcraft_geom::Rect::new(0.0, 0.0, master[0] as f64, master[1] as f64), 1.0)
        .ok_or("Could not render canvas layer")?;
    figcraft_render::encode_png(&pixels)
}

fn pixel_keys(layers: &[LayerImage]) -> HashMap<u64, u64> {
    layers.iter().filter_map(|l| Some((l.id, l.generation?))).collect()
}

fn signature(data: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut hash);
    hash.finish()
}

// The frame's own rotation and page position never change its pixels. Compare
// relative coordinates, allowing for rounding when Scale constraints resize it.
fn image_key(node: &figcraft_doc::Node, [w, h]: [f64; 2]) -> Result<u64, String> {
    let [a, b, c, d, e, f] = node.transform.as_coeffs();
    let normal = [a * node.width / w, b * node.width / h, c * node.height / w, d * node.height / h, e / w, f / h].map(|v| (v * 1.0e9).round() as i64);
    serde_json::to_vec(&(&node.fills, &node.strokes, &node.effects, normal)).map(|bytes| signature(&bytes)).map_err(|e| e.to_string())
}

fn selected_from_design(app: &FigApp, state: &mut State) -> Result<(), String> {
    let nodes = app.session.selection();
    if state.host_selection == nodes {
        return Ok(());
    }
    let Some(stored) = &state.stored else { return Ok(()) };
    let Some(editor) = &mut state.editor else { return Ok(()) };
    let layers: Vec<_> = nodes.iter().filter_map(|id| stored.links.iter().find(|l| l.node == *id).map(|l| l.layer)).collect();
    if !layers.is_empty() && layers != editor.selected_layers() {
        editor.command("layer.select", json!({"layers":layers}))?;
    }
    state.native_selection = editor.selected_layers();
    state.host_selection = nodes;
    Ok(())
}

fn selected_from_drawing(app: &mut FigApp, state: &mut State) {
    if app.ui.right_tab != RightTab::DrawMod {
        return;
    }
    let (Some(editor), Some(stored), Some((uid, id))) = (&state.editor, &state.stored, state.owner) else { return };
    if !app.session.ds().is_ok_and(|d| d.uid == uid) || frame(app) != Some(id) {
        return;
    }
    let layers = editor.selected_layers();
    if layers == state.native_selection {
        return;
    }
    let mut nodes: Vec<_> = layers.iter().filter_map(|l| stored.links.iter().find(|link| link.layer == *l).map(|link| link.node)).collect();
    if nodes.is_empty() {
        nodes.push(id);
    }
    if nodes != app.session.selection() {
        app.session.set_selection(nodes.clone());
    }
    state.native_selection = layers;
    state.host_selection = nodes;
}

fn sync_host(app: &mut FigApp, state: &mut State) -> Result<(), String> {
    let ds = app.session.ds().map_err(|e| e.to_string())?;
    let source = std::sync::Arc::downgrade(&ds.doc);
    if state.host_document.as_ref().is_some_and(|previous| previous.ptr_eq(&source)) {
        return selected_from_design(app, state);
    }
    // Never import a transient drag position or a half-completed layer tree.
    if ds.interaction.is_some() {
        return Ok(());
    }
    let (_, frame) = state.owner.ok_or("Missing canvas")?;
    let doc = &ds.doc;
    let canvas = doc.node(frame).ok_or("Missing canvas")?;
    let size = [canvas.width, canvas.height];
    let stored = state.stored.as_mut().ok_or("Missing raster state")?;
    let editor = state.editor.as_mut().ok_or("Missing raster editor")?;
    let was_clean = editor.revision() == state.saved_revision;
    let previous_doc = state.host_document.as_ref().and_then(std::sync::Weak::upgrade);
    let background_key = serde_json::to_string(&canvas.fills).map_err(|e| e.to_string())?;
    if state.background_key != background_key && (!canvas.fills.is_empty() || stored.background.is_some()) {
        stored.hidden_fills = None;
        let png = host_png(app, frame, None, stored.master)?;
        stored.background = Some(editor.host_background(stored.background, &png)?);
    }
    state.background_key = background_key;
    stored.background_fill = state.background_key.clone();

    // A Design deletion or a move to a different frame retires only this
    // canvas's native layer. Never delete the detached board node on writeback.
    let parents: HashMap<_, _> = stored.links.iter().map(|l| (l.layer, l.node)).collect();
    let belongs = |link: &LayerLink| {
        let parent = link.parent.and_then(|id| parents.get(&id).copied()).unwrap_or(frame);
        doc.node(link.node).is_some_and(|n| n.parent == Some(parent)) && doc.is_ancestor(frame, link.node)
    };
    for link in &stored.links {
        if !belongs(link) {
            editor.host_remove(link.layer)?;
            state.links_changed = true;
        } else if link.parent.is_some()
            && let Some(n) = doc.node(link.node)
        {
            editor.host_layer(link.layer, &n.name, n.visible, n.opacity, None)?;
        }
    }
    stored.links.retain(belongs);
    let mut placed = Vec::new();
    for &id in &canvas.children {
        let Some(node) = doc.node(id) else { continue };
        if node.plugin_data.contains_key(PREVIEW) {
            continue;
        }
        let link = stored.links.iter_mut().find(|l| l.node == id);
        // The parent and its link table own the relationship. A duplicated or
        // moved bitmap can carry another layer's tag, but it gets its own id.
        let previous = link.as_ref().map(|l| l.layer);
        let protected = link.as_ref().is_some_and(|l| l.protected);
        if let Some(old) = &link
            && old.design.is_some()
            && let Some(before) = &previous_doc
            && before.node(frame).is_some_and(|n| n.width == canvas.width && n.height == canvas.height)
            && doc.subtree(id).iter().all(|i| doc.node(*i) == before.node(*i))
        {
            continue;
        }
        if protected && link.as_ref().is_some_and(|l| l.design.is_none()) {
            if let Some(layer) = previous {
                editor.host_layer(layer, &node.name, node.visible, node.opacity, None)?;
            }
            continue;
        }
        let next;
        if design_art(node) {
            let png = host_png(app, frame, Some(id), stored.master)?;
            let key = signature(&png);
            let layer = if let Some(old) = &link
                && old.design == Some(key)
            {
                editor.host_layer(old.layer, &node.name, node.visible, node.opacity, None)?;
                old.layer
            } else {
                editor.design_layer(previous, &node.name, &png, node.visible, node.opacity)?
            };
            next = LayerLink { layer, node: id, protected, design: Some(key), source: None, parent: None };
        } else {
            let key = image_key(node, size)?;
            let layer = if let Some(old) = &link
                && (old.source == Some(key)
                    || (old.source.is_none()
                        && old.design.is_none()
                        && node.transform == figcraft_geom::Affine::IDENTITY
                        && [node.width, node.height] == size))
            {
                editor.host_layer(old.layer, &node.name, node.visible, node.opacity, Some(node.locked))?;
                old.layer
            } else {
                let png = host_png(app, frame, Some(id), stored.master)?;
                let layer = editor.host_image(previous, &node.name, &png, node.visible, node.opacity, node.locked)?;
                placed.push(layer);
                layer
            };
            next = LayerLink { layer, node: id, protected, design: None, source: Some(key), parent: None };
        }
        if let Some(old) = link {
            if old.source != next.source || old.design != next.design {
                state.links_changed = true;
            }
            *old = next;
        } else {
            state.links_changed = true;
            stored.links.push(next);
        }
    }
    if !placed.is_empty() {
        for (id, key) in pixel_keys(&editor.layer_images(stored.background)?) {
            if placed.contains(&id) {
                state.pixels.insert(id, key);
            }
        }
    }
    if !stored.links.is_empty() && !stored.links.iter().any(|l| l.protected) {
        let order: Vec<_> = canvas.children.iter().filter_map(|id| stored.links.iter().find(|l| l.node == *id).map(|l| l.layer)).collect();
        editor.host_order(&order, stored.background)?;
    }
    if was_clean && !state.meta.is_empty() && (state.links_changed || editor.revision() != state.saved_revision || size != stored.canvas) {
        state.design_revision = Some(editor.revision());
    }
    state.host_revision = ds.revision;
    state.host_document = Some(source);
    selected_from_design(app, state)
}

struct EncodedDrawing {
    native: Option<String>,
    preview: Option<Vec<u8>>,
    images: HashMap<u64, Vec<u8>>,
}

// Keep only a weak reference into the board's existing undo history. Undoing
// a native deletion can then restore editable paths and original image bounds
// under the same node id, without retaining an extra copy of any document.
struct RemovedLayer {
    link: LayerLink,
    document: std::sync::Weak<figcraft_doc::Document>,
    generation: Option<u64>,
}

fn restore_node(doc: &mut figcraft_doc::Document, parent: NodeId, link: &LayerLink, source: &figcraft_doc::Document) -> Result<bool, String> {
    let ids = if link.design.is_some() { source.subtree(link.node) } else { vec![link.node] };
    if ids.is_empty() || ids.iter().any(|id| doc.node(*id).is_some()) {
        return Ok(false);
    }
    for id in ids {
        let mut n = source.get(id).map_err(|e| e.to_string())?.clone();
        let mut images = std::collections::BTreeSet::new();
        figcraft_doc::node_images(&n, &mut images);
        for key in images {
            if let Some(data) = source.images.get(&key) {
                doc.images.entry(key).or_insert_with(|| data.clone());
            }
        }
        let target = if id == link.node { parent } else { n.parent.ok_or("Missing Design parent")? };
        n.children.clear();
        doc.insert(n, target, None).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

struct PendingDrawing {
    revision: u64,
    task: std::thread::JoinHandle<Result<EncodedDrawing, String>>,
}

struct EncodePlan {
    drawing: DrawingSnapshot,
    background: Option<u64>,
    native: bool,
    composite: bool,
    changed: Vec<u64>,
}
impl EncodePlan {
    fn encode(self) -> Result<EncodedDrawing, String> {
        let native = if self.native { Some(base64::engine::general_purpose::STANDARD.encode(self.drawing.native_bytes()?)) } else { None };
        let preview = self.composite.then(|| self.drawing.composite_png(self.background)).transpose()?;
        let mut images = HashMap::new();
        for id in self.changed {
            images.insert(id, self.drawing.layer_png(id)?);
        }
        Ok(EncodedDrawing { native, preview, images })
    }
}

fn mirror_image(doc: &mut figcraft_doc::Document, node: NodeId, png: Vec<u8>, size: [f64; 2]) -> Result<(), String> {
    let (hash, _, _) = figcraft_format::add_image(doc, png).map_err(|e| e.to_string())?;
    let mut paint = figcraft_color::Paint::image(hash.clone(), figcraft_color::ImageScaleMode::Crop);
    if let figcraft_color::PaintKind::Image(image) = &mut paint.kind {
        image.crop = Some([1., 0., 0., 1., 0., 0.]);
    }
    let n = doc.get_mut(node).map_err(|e| e.to_string())?;
    n.plugin_data.insert(GENERATED_IMAGE.into(), hash);
    n.fills = vec![paint];
    n.width = size[0];
    n.height = size[1];
    n.transform = figcraft_geom::Affine::IDENTITY;
    Ok(())
}

fn mirror_node(doc: &mut figcraft_doc::Document, parent: NodeId, size: [f64; 2], name: &str) -> Result<NodeId, String> {
    let id = doc.alloc_id();
    doc.insert(figcraft_doc::Node::new(id, NodeKind::Rectangle, name, size[0], size[1]), parent, None).map_err(|e| e.to_string())?;
    Ok(id)
}

fn apply_drawing(
    doc: &mut figcraft_doc::Document,
    frame: NodeId,
    stored: &mut Stored,
    drawing: &DrawingSnapshot,
    layers: &[LayerImage],
    mut encoded: EncodedDrawing,
    removed: &HashMap<u64, RemovedLayer>,
) -> Result<String, String> {
    use figcraft_doc::{Constraints, HConstraint, VConstraint};
    let scale = Constraints { horizontal: HConstraint::Scale, vertical: VConstraint::Scale };
    let size = stored.canvas;
    let composite = layers.iter().any(|l| l.protected);
    let belongs = |doc: &figcraft_doc::Document, id| doc.node(id).is_some_and(|n| n.parent == Some(frame));
    let old = std::mem::take(&mut stored.links);
    // Drop only superseded renders produced by this bridge. Other layers,
    // references and styles may still use the same content-addressed image.
    let superseded: Vec<_> =
        old.iter().map(|l| l.node).chain(stored.preview).filter_map(|id| doc.node(id)?.plugin_data.get(GENERATED_IMAGE).cloned()).collect();
    // Only interdependent stacks require a separate flattened image. Old files
    // can still contain the original preview. It must never overlay simple layers.
    stored.preview = stored.preview.filter(|p| belongs(doc, *p));
    if let Some(png) = encoded.preview {
        let id = match stored.preview {
            Some(p) => p,
            None => mirror_node(doc, frame, size, "Сводное изображение")?,
        };
        mirror_image(doc, id, png, size)?;
        stored.preview = Some(id);
    }
    if let Some(id) = stored.preview {
        let n = doc.get_mut(id).map_err(|e| e.to_string())?;
        n.locked = true;
        n.visible = composite;
        n.width = size[0];
        n.height = size[1];
        n.constraints = scale;
        n.plugin_data.insert(PREVIEW.into(), "true".into());
    }
    let mut parents = HashMap::new();
    let mut next_index = HashMap::new();
    for layer in layers {
        let parent = match layer.parent {
            Some(p) => *parents.get(&p).ok_or("Missing native layer group")?,
            None => frame,
        };
        let mut old_link = old.iter().find(|l| l.layer == layer.id && doc.is_ancestor(frame, l.node) && l.node != frame);
        if old_link.is_none()
            && let Some(saved) = removed.get(&layer.id)
            && let Some(source) = saved.document.upgrade()
            && restore_node(doc, parent, &saved.link, &source)?
        {
            old_link = Some(&saved.link);
            if saved.link.design.is_some() || (layer.generation.is_some() && layer.generation == saved.generation) {
                encoded.images.remove(&layer.id);
            }
        }
        let id = match old_link {
            Some(l) => l.node,
            None => mirror_node(doc, parent, size, &layer.name)?,
        };
        if layer.group {
            doc.get_mut(id).map_err(|e| e.to_string())?.kind = NodeKind::Group;
            parents.insert(layer.id, id);
        }
        if doc.node(id).is_some_and(|n| n.parent != Some(parent)) {
            doc.reparent(id, parent, None).map_err(|e| e.to_string())?;
        }
        let design = old_link.and_then(|l| l.design);
        if let Some(png) = encoded.images.remove(&layer.id) {
            mirror_image(doc, id, png, size)?;
        }
        let n = doc.get_mut(id).map_err(|e| e.to_string())?;
        n.name.clone_from(&layer.name);
        n.visible = layer.visible;
        n.opacity = layer.opacity;
        let mut source = None;
        if design.is_none() {
            if !layer.group && matches!(n.kind, NodeKind::Group) {
                n.kind = NodeKind::Rectangle;
            }
            if composite {
                n.fills.clear();
            }
            n.locked = layer.protected || layer.locked;
            n.constraints = scale;
            n.plugin_data.remove(DESIGN);
            n.plugin_data.insert(LAYER.into(), layer.id.to_string());
            n.plugin_data.insert("holstcraft.protected".into(), layer.protected.to_string());
            if !composite {
                source = Some(image_key(n, size)?);
            }
        } else {
            n.plugin_data.insert(DESIGN.into(), layer.id.to_string());
        }
        stored.links.push(LayerLink { layer: layer.id, node: id, protected: layer.protected, design, source, parent: layer.parent });
        let index = next_index.entry(parent).or_insert(0usize);
        if doc.node(parent).is_some_and(|n| n.children.get(*index) != Some(&id)) {
            doc.reorder(id, *index).map_err(|e| e.to_string())?;
        }
        *index += 1;
    }
    // Reparent survivors first. Ungrouping must not delete the promoted children.
    for link in &old {
        if link.node != frame && doc.is_ancestor(frame, link.node) && !drawing.has_layer(link.layer) {
            doc.remove(link.node).map_err(|e| e.to_string())?;
        }
    }
    if !superseded.is_empty() {
        let used = figcraft_doc::used_images(doc);
        for hash in superseded {
            if !used.contains(&hash) {
                doc.images.remove(&hash);
            }
        }
    }
    let n = doc.get_mut(frame).map_err(|e| e.to_string())?;
    if let Some(bg) = stored.background {
        match drawing.background_visible(bg) {
            Some(false) if stored.hidden_fills.is_none() => {
                stored.hidden_fills = Some(n.fills.iter().map(|p| p.visible).collect());
                for paint in &mut n.fills {
                    paint.visible = false;
                }
            }
            Some(true) => {
                if let Some(visible) = stored.hidden_fills.take() {
                    for (paint, on) in n.fills.iter_mut().zip(visible) {
                        paint.visible = on;
                    }
                }
            }
            None if stored.hidden_fills.is_none() => {
                // Once unlocked the former Background is a regular pixel layer.
                // Keep the frame's fill definitions for a subsequent Undo.
                stored.hidden_fills = Some(n.fills.iter().map(|p| p.visible).collect());
                for paint in &mut n.fills {
                    paint.visible = false;
                }
            }
            _ => {}
        }
        stored.background_fill = serde_json::to_string(&n.fills).map_err(|e| e.to_string())?;
    }
    let meta = serde_json::to_string(stored).map_err(|e| e.to_string())?;
    n.plugin_data.insert(META.into(), meta.clone());
    if let Some(native) = encoded.native {
        n.plugin_data.insert(MASTER.into(), native);
    }
    Ok(meta)
}

fn flush(app: &mut FigApp, state: &mut State) -> Result<(), String> {
    let active = app.session.active;
    if let Some((uid, _)) = state.owner
        && let Some(index) = app.session.docs.iter().position(|d| d.uid == uid)
    {
        app.session.active = index;
    }
    let result = write_drawing(app, state, None);
    app.session.active = active;
    result
}

/// Save pixels and metadata together, as one undoable board edit. During brush
/// input only one encoder may run. If it falls behind, skip obsolete snapshots.
/// Explicit saves and mode/frame changes synchronously drain the latest revision.
fn write_drawing(app: &mut FigApp, state: &mut State, background_worker: Option<&egui::Context>) -> Result<(), String> {
    let Some((uid, id)) = state.owner else { return Ok(()) };
    let ds = app.session.ds().map_err(|e| e.to_string())?;
    if ds.uid != uid {
        return Ok(());
    }
    let Some(node) = ds.doc.node(id) else { return Ok(()) };
    let editor = state.editor.as_ref().ok_or("No drawing editor")?;
    let revision = editor.revision();
    let canvas = [node.width, node.height];
    let stored = state.stored.as_ref().ok_or("No original drawing")?;
    let changed = revision != state.saved_revision;
    if !changed && !state.links_changed && stored.canvas == canvas {
        selected_from_drawing(app, state);
        return Ok(());
    }
    if ds.interaction.is_some() {
        if background_worker.is_some() {
            return Ok(());
        }
        return Err("Finish the current board gesture before saving the canvas".into());
    }
    let mut stored = stored.clone();
    let drawing = editor.drawing()?;
    let layers = drawing.layers(stored.background);
    let size = editor.size().ok_or("Missing raster dimensions")?;
    let resize = size != stored.master;
    let legacy_preview = !state.meta.is_empty() && stored.preview.is_none() && stored.links.is_empty() && !state.links_changed;
    let composite = layers.iter().any(|l| l.protected);
    let mut dirty = Vec::new();
    for layer in &layers {
        let link = stored.links.iter().find(|l| l.layer == layer.id);
        if layer.protected || link.is_some_and(|l| l.design.is_some()) {
            continue;
        }
        let current = layer.generation.is_some() && layer.generation == state.pixels.get(&layer.id).copied();
        let image = link
            .and_then(|l| ds.doc.node(l.node))
            .is_some_and(|n| n.parent == Some(id) && n.fills.iter().any(|f| matches!(f.kind, figcraft_color::PaintKind::Image(_))));
        if resize || !current || !image {
            dirty.push(layer.id);
        }
    }
    let plan = EncodePlan {
        drawing: drawing.clone(),
        background: stored.background,
        native: changed || !node.plugin_data.contains_key(MASTER),
        composite: composite || legacy_preview,
        changed: dirty,
    };
    let just_pixels = !state.links_changed
        && canvas == stored.canvas
        && !resize
        && (!plan.changed.is_empty() || composite)
        && layers.len() == stored.links.len()
        && layers.iter().zip(&stored.links).all(|(layer, link)| {
            layer.id == link.layer
                && layer.protected == link.protected
                && layer.parent == link.parent
                && ds.doc.node(link.node).is_some_and(|n| {
                    n.name == layer.name
                        && n.visible == layer.visible
                        && n.opacity == layer.opacity
                        && (link.design.is_some() || n.locked == (layer.locked || layer.protected))
                })
        });
    if let Some(ctx) = background_worker
        && just_pixels
    {
        if state.pending.as_ref().is_some_and(|task| !task.task.is_finished()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
            return Ok(());
        }
        if state.pending.as_ref().is_none_or(|task| task.revision != revision) {
            let wake = ctx.clone();
            let task = std::thread::Builder::new()
                .name("holstcraft-canvas".into())
                .stack_size(figcraft_render::RENDER_STACK)
                .spawn(move || {
                    let result = plan.encode();
                    wake.request_repaint();
                    result
                })
                .map_err(|e| e.to_string())?;
            state.pending = Some(PendingDrawing { revision, task });
            return Ok(());
        }
    }
    let encoded = if let Some(task) = state.pending.take().filter(|task| task.revision == revision && just_pixels) {
        task.task.join().map_err(|_| "Canvas encoder interrupted")??
    } else {
        plan.encode()?
    };
    if stored.canvas != canvas {
        stored.resizes.push(Resize { from: stored.canvas, to: canvas });
        stored.canvas = canvas;
    }
    stored.master = size;
    stored.generation = stored.generation.wrapping_add(1);
    state.removed.retain(|_, saved| saved.document.strong_count() > 0);
    for link in &stored.links {
        if !drawing.has_layer(link.layer) && ds.doc.is_ancestor(id, link.node) {
            state.removed.insert(
                link.layer,
                RemovedLayer { link: link.clone(), document: std::sync::Arc::downgrade(&ds.doc), generation: state.pixels.get(&link.layer).copied() },
            );
        }
    }
    let mut meta = String::new();
    app.session.begin_interaction("Drawing layers").map_err(|e| e.to_string())?;
    let result = app.session.preview(|doc, selection| {
        meta = apply_drawing(doc, id, &mut stored, &drawing, &layers, encoded, &state.removed).map_err(figcraft_engine::EngineError::Other)?;
        let had_selection = !selection.is_empty();
        selection.retain(|n| doc.node(*n).is_some());
        if had_selection && selection.is_empty() {
            selection.push(id);
        }
        Ok(())
    });
    if let Err(e) = result {
        let _ = app.session.cancel_interaction();
        return Err(e.to_string());
    }
    if state.design_revision == Some(revision) && !app.session.live_doc(uid) {
        // The Design edit already owns its undo record. The derived native
        // data travels with it, including on redo. Never consume a user
        // gesture here: the guard above required an idle session.
        app.session.ds_mut().map_err(|e| e.to_string())?.interaction.take();
    } else {
        app.session.commit_interaction().map_err(|e| e.to_string())?;
    }
    state.design_revision = None;
    state.meta = meta;
    state.background_key = stored.background_fill.clone();
    state.stored = Some(stored);
    state.saved_revision = revision;
    state.pixels = pixel_keys(&layers);
    state.links_changed = false;
    state.host_revision = app.session.ds().map_err(|e| e.to_string())?.revision;
    state.host_document = Some(std::sync::Arc::downgrade(&app.session.ds().map_err(|e| e.to_string())?.doc));
    state.hidden = None;
    selected_from_drawing(app, state);
    Ok(())
}
pub fn panel(app: &mut FigApp, ui: &mut Ui) {
    // Older builds dropped files on the page even when they were positioned
    // inside a frame. Only adopt a selected image, never neighbouring references.
    if app.ui.right_tab == RightTab::DrawMod
        && app.drawmod.last_mode != Some(true)
        && frame(app).is_none()
        && let [selected] = app.session.selection()[..]
        && let Ok(ds) = app.session.ds()
        && let Some(n) = ds.doc.node(selected)
        && n.parent == Some(ds.page)
        && !n.locked
        && n.visible
        && matches!(n.kind, NodeKind::Rectangle)
        && n.fills.iter().any(|f| matches!(f.kind, figcraft_color::PaintKind::Image(_)))
        && let Some(bounds) = ds.doc.world_bounds(selected)
        && let Some((parent, _)) = drop_frame(app, bounds.center().x, bounds.center().y)
        && ds.doc.world_bounds(parent).is_some_and(|r| r.contains(bounds.origin()))
    {
        app.run("node.reparent", json!({"ids":[selected],"parent":parent}));
    }
    // Deleting the selected Design row leaves no selection. Keep the editor
    // bound to its live frame, including after deleting its last artwork.
    if app.ui.right_tab == RightTab::DrawMod
        && app.session.selection().is_empty()
        && let Ok(ds) = app.session.ds()
    {
        let current =
            app.drawmod.owner.filter(|(uid, id)| *uid == ds.uid && ds.doc.node(*id).is_some() && ds.doc.is_ancestor(ds.page, *id)).map(|(_, id)| id);
        let target = current.or_else(|| {
            let mut frames = ds.doc.nodes().filter(|n| n.visible && n.parent == Some(ds.page) && matches!(n.kind, NodeKind::Frame));
            let first = frames.next()?.id;
            frames.next().is_none().then_some(first)
        });
        if let Some(id) = target {
            app.session.set_selection(vec![id]);
        }
    }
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
        Self { preset: "figcraft".into(), custom: true, colors: [[30, 30, 30], [43, 43, 43], [42, 85, 212], [245, 245, 245]] }
    }
}

fn palette(appearance: &Appearance) -> [[u8; 3]; 4] {
    if appearance.custom {
        if appearance.preset == "figcraft" && appearance.colors == [[30, 30, 30], [43, 43, 43], [0, 201, 146], [245, 245, 245]] {
            return Appearance::default().colors;
        }
        return appearance.colors;
    }
    match appearance.preset.as_str() {
        "light" => [[214, 214, 214], [240, 240, 240], [42, 85, 212], [30, 30, 30]],
        "medium" => [[128, 128, 128], [184, 184, 184], [42, 85, 212], [20, 20, 20]],
        "studio" => [[14, 14, 15], [30, 30, 34], [42, 85, 212], [240, 240, 245]],
        _ => [[40, 40, 40], [53, 53, 53], [42, 85, 212], [245, 245, 245]],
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

pub(crate) fn choose_canvas(app: &mut FigApp) {
    let existing = app.session.doc().map(|d| d.nodes().map(|n| n.id).collect()).unwrap_or_default();
    crate::toolbar::choose(app, figcraft_engine::ToolId::Frame);
    app.drawmod.canvas_tool = Some(existing);
}

pub(crate) fn sync_mode(app: &mut FigApp, ctx: &egui::Context) {
    let drawing = app.ui.right_tab == RightTab::DrawMod;
    let mut state = std::mem::take(&mut app.drawmod);
    let previous = state.last_mode.replace(drawing);
    if previous.is_none() || previous == Some(drawing) {
        app.drawmod = state;
        return;
    }
    if previous == Some(true) {
        if let Some(editor) = &mut state.editor {
            editor.finish_pending();
        }
        if let Err(error) = flush(app, &mut state) {
            state.error = error;
            state.last_mode = Some(true);
            app.ui.right_tab = RightTab::DrawMod;
            app.drawmod = state;
            app.toast("Не удалось сохранить рисунок. Режим рисования оставлен открытым.");
            return;
        }
    }
    state.hidden = None;
    app.drawmod = state;
    app.canvas.invalidate_content();
    ctx.request_repaint();
    if app.has_native_path() {
        app.save_in_background();
    } else if !app.services.copy_unsaved(&app.session) {
        app.toast("Автосохранение восстановления пока не завершено. Доску можно сохранить через Ctrl+S.");
    }
}

pub(crate) fn complete_canvas(app: &mut FigApp, ui: &Ui) {
    let Some(existing) = &app.drawmod.canvas_tool else { return };
    if ui.input(|i| i.pointer.primary_released()) {
        let created: Vec<_> = app
            .session
            .selection()
            .iter()
            .copied()
            .filter(|id| !existing.contains(id) && app.session.doc().is_ok_and(|d| d.node(*id).is_some_and(|n| matches!(n.kind, NodeKind::Frame))))
            .collect();
        if !created.is_empty() {
            app.run("node.set", json!({"ids":created,"props":{"name":"Холст","pluginData":{"holstcraft.canvas":"true"}}}));
            app.drawmod.canvas_tool = None;
        }
    }
    if app.session.tool.tool != figcraft_engine::ToolId::Frame {
        app.drawmod.canvas_tool = None;
    }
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
    if !app.drawmod.error.is_empty() {
        // A disabled, empty PhotoCraft document used to look like a functioning
        // workspace even though no layer could be created in it.
        egui::Panel::top("drawing-selection").resizable(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Дизайн").clicked() {
                    app.ui.right_tab = RightTab::Design;
                }
                if frame(app).is_none() {
                    ui.label("Выберите фрейм или холст на доске, чтобы начать рисовать.");
                } else {
                    ui.label(&app.drawmod.error);
                }
            });
        });
        crate::canvas::show(app, ui, worker);
        return;
    }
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
            if let Some(points) = corners(app, id) {
                surface.canvas_transformed(&mut child, points);
            }
        }
    });
    if editor.settings_revision() != app.drawmod.prefs_revision {
        app.session.prefs.raster_workspace["native"] = editor.settings();
        app.session.prefs_unsaved = true;
        app.drawmod.prefs_revision = editor.settings_revision();
    }
    app.drawmod.editor = Some(editor);
    let mut state = std::mem::take(&mut app.drawmod);
    if state.error.is_empty()
        && !ui.input(|i| i.pointer.any_down())
        && let Err(error) = write_drawing(app, &mut state, Some(&ctx))
    {
        state.error = error;
    }
    app.drawmod = state;
}

fn sync_design_edit(app: &mut FigApp, ui: &Ui) {
    let Some((uid, frame)) = app.drawmod.owner else { return };
    let Ok(ds) = app.session.ds() else { return };
    if uid != ds.uid
        || ds.interaction.is_some()
        || ds.preview.is_some()
        || ds.text_edit.is_some()
        || ui.input(|i| i.pointer.any_down())
        || app.drawmod.last_mode != Some(false)
        || app.drawmod.native_ui
        || app.drawmod.pending.is_some()
        || app.session.active_read_only().is_some()
    {
        return;
    }
    let source = std::sync::Arc::downgrade(&ds.doc);
    if app.drawmod.host_document.as_ref().is_some_and(|p| p.ptr_eq(&source)) {
        return;
    }
    let Some(node) = ds.doc.node(frame) else {
        return;
    };
    if node.plugin_data.get(META) != Some(&app.drawmod.meta) || node.width < 1. || node.height < 1. {
        return;
    }
    // Reconcile edits in the open frame at the end of the Design gesture.
    // Other canvases are reconciled on demand when opened or exported.
    let mut state = std::mem::take(&mut app.drawmod);
    let result = sync_host(app, &mut state).and_then(|_| flush(app, &mut state));
    if let Err(e) = result {
        if state.error != e {
            app.toast(&e);
        }
        state.error = e;
    }
    app.drawmod = state;
}

pub(crate) fn finish_ui(app: &mut FigApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if app.ui.right_tab != RightTab::DrawMod && !app.drawmod.native_ui {
        sync_design_edit(app, ui);
        return;
    }
    app.drawmod.dialogs(ui);
    let requests = app.drawmod.editor.as_mut().map(Editor::take_requests).unwrap_or_default();
    let replaced = app.drawmod.native_ui
        && app.drawmod.native_source.is_some()
        && app.drawmod.editor.as_ref().and_then(Editor::document_id) != app.drawmod.native_source;
    if replaced && !app.drawmod.editor.as_ref().is_some_and(Editor::file_busy) {
        let result = (|| -> Result<(), String> {
            let editor = app.drawmod.editor.as_ref().ok_or("Missing automation result")?;
            let bytes = editor.native_bytes()?;
            let size = editor.size().ok_or("Missing automation result size")?;
            app.drawmod.owner = None;
            app.drawmod.editor = None;
            app.drawmod.stored = None;
            app.drawmod.native_source = None;
            new_frame(app);
            app.ui.right_tab = RightTab::Design;
            let id = frame(app).ok_or("Missing result canvas")?;
            app.run("node.set", json!({"ids":[id],"props":{"width":size[0],"height":size[1],"fills":[]}}));
            panel(app, ui);
            let mut state = std::mem::take(&mut app.drawmod);
            let result = (|| -> Result<(), String> {
                state.editor.as_mut().ok_or("Missing result editor")?.import(&bytes)?;
                if let Some(stored) = &mut state.stored {
                    stored.master = size;
                    stored.background = None;
                    stored.links.clear();
                    stored.background_fill.clear();
                }
                state.background_key.clear();
                state.host_document = None;
                state.saved_revision = u64::MAX;
                sync_host(app, &mut state)?;
                flush(app, &mut state)
            })();
            app.drawmod = state;
            result
        })();
        if let Err(error) = result {
            app.toast(&error);
        }
    } else if !replaced && app.drawmod.native_ui && app.drawmod.owner.is_some() {
        let mut state = std::mem::take(&mut app.drawmod);
        if let Err(error) = flush(app, &mut state) {
            app.toast(&error);
            state.error = error;
        }
        app.drawmod = state;
    }
    app.drawmod.native_ui = app.drawmod.editor.as_ref().is_some_and(Editor::file_busy);
    for (command, _) in requests {
        match command.as_str() {
            "help.checkForUpdates" | "app.checkForUpdates" => crate::menus::invoke(app, "help.checkForUpdates"),
            "file.new" => {
                app.ui.right_tab = RightTab::Design;
                crate::menus::invoke(app, "file.new");
            }
            "file.open" => {
                app.ui.right_tab = RightTab::Design;
                crate::menus::invoke(app, "file.open");
                ctx.request_repaint();
            }
            "file.save" | "file.saveAs" => {
                let mut state = std::mem::take(&mut app.drawmod);
                if let Some(editor) = &mut state.editor {
                    editor.finish_pending();
                }
                let saved = flush(app, &mut state);
                app.drawmod = state;
                if let Err(e) = saved {
                    app.toast(&e);
                    continue;
                }
                crate::menus::invoke(app, &command);
            }
            "file.close" | "file.exit" => app.ui.right_tab = RightTab::Design,
            _ => {}
        }
    }
}

pub(crate) fn raster_file_command(app: &mut FigApp, ui: &mut Ui, command: &str) {
    panel(app, ui);
    app.drawmod.native_source = app.drawmod.editor.as_ref().and_then(Editor::document_id);
    let result = app
        .drawmod
        .editor
        .as_mut()
        .ok_or_else(|| "Выберите холст для этой команды".to_owned())
        .and_then(|editor| editor.menu_command(command, json!({})));
    match result {
        Ok(()) => app.drawmod.native_ui = true,
        Err(error) => app.toast(&error),
    }
}

pub(crate) fn open_export(app: &mut FigApp, ui: &mut Ui, copy: bool) {
    app.drawmod.native_source = None;
    let result = (|| -> Result<(), String> {
        let id = frame(app).ok_or("Выберите холст или фрейм для экспорта")?;
        let native = app.session.doc().map_err(|e| e.to_string())?.get(id).map_err(|e| e.to_string())?.plugin_data.contains_key(MASTER);
        if native {
            panel(app, ui);
        } else {
            let pixels = figcraft_render::render_node(app.session.doc().map_err(|e| e.to_string())?, id, 1.0)
                .ok_or("Не удалось подготовить изображение фрейма")?;
            let png = figcraft_render::encode_png(&pixels)?;
            let mut editor = Editor::new(ui.ctx());
            editor.configure(&app.session.prefs.raster_workspace["native"]);
            editor.import_named("Frame.png", &png)?;
            app.drawmod.editor = Some(editor);
            app.drawmod.owner = None;
            app.drawmod.stored = None;
        }
        app.drawmod
            .editor
            .as_mut()
            .ok_or("Нет изображения для экспорта")?
            .menu_command(if copy { "file.saveACopy" } else { "file.export.exportAs" }, json!({}))?;
        app.drawmod.native_ui = true;
        Ok(())
    })();
    if let Err(error) = result {
        app.toast(&error);
    }
}

pub(crate) fn design_file_menu(app: &mut FigApp, ui: &mut Ui, t: &crate::theme::Tokens) -> bool {
    let chosen = crate::menus::submenu(ui, "holstcraft-file", "Файл", t, |ui| {
        for (id, label, key) in [
            ("file.new", "Новая доска", "Ctrl+N"),
            ("file.open", "Открыть доску…", "Ctrl+O"),
            ("holstcraft.import", "Импорт изображения со слоями…", ""),
            ("file.placeImage", "Разместить изображение…", ""),
            ("file.save", "Сохранить доску", "Ctrl+S"),
            ("file.saveAs", "Сохранить доску как…", "Ctrl+Shift+S"),
            ("file.close", "Закрыть доску", ""),
        ] {
            if crate::menus::item(ui, label, key, true, false, t) {
                return Some(id.to_owned());
            }
        }
        crate::menus::separator(ui);
        if frame(app).is_some() {
            panel(app, ui);
            let rows = app.drawmod.editor.as_ref().map(Editor::file_rows).unwrap_or_default();
            let mut groups = Vec::<String>::new();
            for (group, _, _, _) in &rows {
                if !groups.contains(group) {
                    groups.push(group.clone());
                }
            }
            for group in groups {
                let mut show = |ui: &mut Ui| {
                    for (_, id, label, enabled) in rows.iter().filter(|row| row.0 == group) {
                        if crate::menus::item(ui, label, "", *enabled, false, t) {
                            return Some(id.clone());
                        }
                    }
                    None
                };
                if group.is_empty() {
                    if let Some(id) = show(ui) {
                        return Some(id);
                    }
                } else if let Some(id) = crate::menus::submenu(ui, &format!("native-file-{group}"), &group, t, &mut show) {
                    return Some(id);
                }
            }
        }
        None
    });
    if let Some(command) = chosen {
        if command == "holstcraft.import" {
            if frame(app).is_none() {
                new_frame(app);
            }
            panel(app, ui);
            import_dialog(app, ui.ctx());
        } else if matches!(command.as_str(), "file.new" | "file.open" | "file.save" | "file.saveAs" | "file.close" | "file.placeImage") {
            crate::menus::invoke(app, &command);
        } else {
            raster_file_command(app, ui, &command);
        }
        return true;
    }
    false
}

impl State {
    pub(crate) fn has_editor(&self) -> bool {
        self.editor.is_some()
    }
    pub(crate) fn owns_input(&self) -> bool {
        self.native_ui
    }
    pub(crate) fn dialogs(&mut self, ui: &mut Ui) {
        if let Some(editor) = &mut self.editor {
            editor.dialogs(ui);
        }
    }
    pub fn command(&mut self, id: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
        self.editor.as_mut().ok_or("No drawing editor")?.command(id, params)
    }
    pub(crate) fn cancel_canvas_tool(&mut self) {
        self.canvas_tool = None;
    }
    pub(crate) fn open_settings(&mut self) {
        self.settings_open = true;
    }
    pub fn inspect(&self) -> serde_json::Value {
        json!({"owner":self.owner,"error":self.error,"warnings":self.warnings,"editor":self.editor.as_ref().map(Editor::inspect)})
    }
}

pub fn preview(app: &mut FigApp) -> Option<std::sync::Arc<figcraft_doc::Document>> {
    let ds = app.session.ds().ok()?;
    let active = (app.ui.right_tab == RightTab::DrawMod && app.drawmod.error.is_empty())
        .then(|| frame(app).filter(|id| corners(app, *id).is_some()))
        .flatten()
        .unwrap_or(NodeId(0));
    let source = std::sync::Arc::downgrade(&ds.doc);
    if let Some((uid, _, previous, doc)) = &app.drawmod.hidden {
        if (*uid, *previous) == (ds.uid, active) && app.drawmod.hidden_source.as_ref().is_some_and(|p| p.ptr_eq(&source)) {
            return Some(doc.clone());
        }
    }
    if active == NodeId(0) && !ds.doc.nodes().any(|n| n.plugin_data.contains_key(META)) {
        return None;
    }
    let frames: Vec<_> = ds.doc.nodes().filter_map(|n| serde_json::from_str::<Stored>(n.plugin_data.get(META)?).ok().map(|s| (n.id, s))).collect();
    let mut doc = (*ds.doc).clone();

    // Draw the active frame once, including on the very first pass, before
    // any link metadata has been saved. Transparent holes must not reveal a
    // stale copy of the exact same artwork under the live editor.
    if let Some(n) = doc.node_mut(active) {
        n.children.clear();
        n.fills.clear();
    }

    for (id, stored) in frames {
        let composite = stored.links.iter().any(|l| l.protected);
        if let Some(preview) = stored.preview {
            if let Some(node) = doc.node_mut(preview).filter(|n| n.parent == Some(id)) {
                node.visible = id != active && (composite || (stored.links.is_empty() && node.visible));
                node.locked = true;
            }
        }
        for link in &stored.links {
            if let Some(node) = doc.node_mut(link.node).filter(|n| n.parent == Some(id)) {
                if id == active || composite {
                    node.visible = false;
                }
            }
        }
    }
    let doc = std::sync::Arc::new(doc);
    app.drawmod.hidden = Some((ds.uid, ds.revision, active, doc.clone()));
    app.drawmod.hidden_source = Some(source);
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
                    if let Some(points) = corners(app, id) {
                        editor.canvas_transformed(&mut child, points);
                    }
                }
            } else {
                state.error = "This canvas has a singular or skewed transform".into();
            }
        }
    }
    if app.ui.right_tab == RightTab::DrawMod
        && state.error.is_empty()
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
        if ((self.ui.right_tab == RightTab::DrawMod && self.drawmod.error.is_empty()) || self.drawmod.native_ui)
            && let Some(editor) = &mut self.drawmod.editor
        {
            editor.raw_input(ctx, input);
        }
    }
    pub fn drawmod_before_ui(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if ((self.ui.right_tab == RightTab::DrawMod && self.drawmod.error.is_empty()) || self.drawmod.native_ui)
            && let Some(editor) = &mut self.drawmod.editor
        {
            editor.before_ui(ctx, frame);
        }
    }
}
