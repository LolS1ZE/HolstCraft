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
}

#[derive(Clone, Serialize, Deserialize)]
struct LayerLink {
    layer: u64,
    node: NodeId,
    protected: bool,
    #[serde(default)]
    design: Option<u64>,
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
    let stored = if meta.is_empty() {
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
        if children[a] != second || children[b] != first || before.contains(&None) || before != [first,second].map(|id| geometry(&app, id)) {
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
    for id in &original.children {
        if let Some(node) = doc.node_mut(*id) {
            let [a, b, c, d, e, f] = node.transform.as_coeffs();
            node.transform = figcraft_geom::Affine::new([a * sx, b * sy, c * sx, d * sy, e * sx, f * sy]);
        }
    }
    if let Some(id) = child
        && let Some(n) = doc.node_mut(id)
        && design_art(n)
    {
        n.visible = true;
        n.opacity = 1.0;
    }
    let children = child.into_iter().collect();
    let canvas = doc.get_mut(frame).map_err(|e| e.to_string())?;
    canvas.transform = figcraft_geom::Affine::IDENTITY;
    canvas.parent = None;
    canvas.width = master[0] as f64;
    canvas.height = master[1] as f64;
    canvas.clip = true;
    canvas.children = children;
    if child.is_some() {
        canvas.fills.clear();
    }
    let pixels = figcraft_render::render_area(&doc, &[frame], figcraft_geom::Rect::new(0.0, 0.0, master[0] as f64, master[1] as f64), 1.0)
        .ok_or("Could not render canvas layer")?;
    figcraft_render::encode_png(&pixels)
}

fn sync_host(app: &mut FigApp, state: &mut State) -> Result<(), String> {
    let source = std::sync::Arc::downgrade(&app.session.ds().map_err(|e| e.to_string())?.doc);
    if state.host_document.as_ref().is_some_and(|previous| previous.ptr_eq(&source)) {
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
    stored.background_fill = state.background_key.clone();
    for link in &stored.links {
        if link.design.is_some() {
            if !canvas.children.contains(&link.node) {
                editor.host_remove(link.layer)?;
            }
            continue;
        }
        if link.protected {
            continue;
        }
        if let Some(node) = app.session.doc().map_err(|e| e.to_string())?.node(link.node) {
            let [a, b, c, d, e, f] = node.transform.as_coeffs();
            let matrix = [
                a * node.width / canvas.width,
                b * node.width * stored.master[1] as f64 / (canvas.height * stored.master[0] as f64),
                c * node.height * stored.master[0] as f64 / (canvas.width * stored.master[1] as f64),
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
        if design_art(node) {
            use std::hash::{Hash, Hasher};
            let png = host_png(app, frame, Some(id), stored.master)?;
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            png.hash(&mut hash);
            let key = hash.finish();
            let previous = stored.links.iter_mut().find(|l| l.node == id && l.design.is_some());
            if let Some(link) = previous {
                if link.design != Some(key) {
                    editor.design_layer(Some(link.layer), &node.name, &png, node.visible, node.opacity)?;
                    link.design = Some(key);
                } else {
                    editor.host_layer(link.layer, &node.name, node.visible, node.opacity, [1., 0., 0., 1., 0., 0.])?;
                }
            } else {
                let layer = editor.design_layer(None, &node.name, &png, node.visible, node.opacity)?;
                stored.links.push(LayerLink { layer, node: id, protected: false, design: Some(key) });
            }
            continue;
        }
        let name = node.name.clone();
        let png = host_png(app, frame, Some(id), stored.master)?;
        let layer = editor.host_image(&name, &png)?;
        stored.links.push(LayerLink { layer, node: id, protected: false, design: None });
        app.session.execute("node.set", &json!({"ids":[id],"props":{"pluginData":{(LAYER):layer.to_string()}}})).map_err(|e| e.to_string())?;
    }
    if !stored.links.is_empty() && !stored.links.iter().any(|l| l.protected) {
        let order: Vec<_> = canvas.children.iter().filter_map(|id| stored.links.iter().find(|l| l.node == *id).map(|l| l.layer)).collect();
        editor.host_order(&order, stored.background)?;
    }
    state.host_revision = app.session.ds().map_err(|e| e.to_string())?.revision;
    state.host_document = Some(std::sync::Arc::downgrade(&app.session.ds().map_err(|e| e.to_string())?.doc));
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
    let mut stored = state.stored.clone().ok_or("No original drawing")?;
    if editor.revision() == state.saved_revision && canvas == stored.canvas {
        return Ok(());
    }
    // Resizing changes the host geometry, never the source pixels. The scale constraints have
    // already sized the layer mirrors: update only the composite bounds and resize metadata.
    if editor.revision() == state.saved_revision
        && node.plugin_data.contains_key(MASTER)
        && !stored.links.is_empty()
        && let Some(preview) = stored.preview.filter(|id| app.session.doc().is_ok_and(|d| d.node(*id).is_some()))
    {
        stored.resizes.push(Resize { from: stored.canvas, to: canvas });
        stored.canvas = canvas;
        app.session.execute("node.set", &json!({"ids":[preview],"props":{"width":canvas[0],"height":canvas[1]}})).map_err(|e| e.to_string())?;
        let meta = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
        app.session.execute("node.set", &json!({"ids":[id],"props":{"pluginData":{(META):meta}}})).map_err(|e| e.to_string())?;
        state.meta = meta;
        state.stored = Some(stored);
        state.host_document = Some(std::sync::Arc::downgrade(&app.session.ds().map_err(|e| e.to_string())?.doc));
        state.hidden = None;
        return Ok(());
    }
    let original = node.plugin_data.get(MASTER).cloned();
    let native = editor.native_bytes()?;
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
            if let Some(link) = old_links.iter().find(|l| l.layer == layer.id && l.design.is_some()) {
                if app.session.doc().is_ok_and(|d| d.node(link.node).is_some_and(|n| n.parent == Some(id))) {
                    app.session
                        .execute("node.set", &json!({"ids":[link.node],"props":{"visible":layer.visible,"opacity":layer.opacity,"name":layer.name}}))
                        .map_err(|e| e.to_string())?;
                    stored.links.push(LayerLink { protected: layer.protected, ..link.clone() });
                }
                continue;
            }
            let node = if let Some(link) = old_links.iter().find(|l| l.layer == layer.id && app.session.doc().is_ok_and(|d| d.node(l.node).is_some()))
            {
                if !layer.protected {
                    let has_image = app.session.doc().is_ok_and(|d| {
                        d.node(link.node).is_some_and(|n| n.fills.iter().any(|f| matches!(f.kind, figcraft_color::PaintKind::Image(_))))
                    });
                    if has_image {
                        app.session
                            .execute("image.replace", &json!({"ids":[link.node],"data":base64::engine::general_purpose::STANDARD.encode(&layer.png)}))
                            .map_err(|e| e.to_string())?;
                    } else {
                        // Protected mirrors intentionally have no image fill. Restore one when
                        // the native dependency disappears and the layer becomes editable again.
                        let placed = app
                            .session
                            .execute("image.place", &json!({"parent":id,"data":base64::engine::general_purpose::STANDARD.encode(&layer.png)}))
                            .map_err(|e| e.to_string())?;
                        let temporary = figcraft_engine::params::id_of(&placed["id"]).ok_or("No restored layer image")?;
                        let fills = app.session.doc().map_err(|e| e.to_string())?.get(temporary).map_err(|e| e.to_string())?.fills.clone();
                        app.session.execute("node.set", &json!({"ids":[link.node],"props":{"fills":fills}})).map_err(|e| e.to_string())?;
                        app.session.execute("edit.delete", &json!({"ids":[temporary]})).map_err(|e| e.to_string())?;
                    }
                }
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
            stored.links.push(LayerLink { layer: layer.id, node, protected: layer.protected, design: None });
        }
        if stored.links.iter().any(|l| l.design.is_some()) {
            for (index, link) in stored.links.iter().enumerate() {
                if app.session.doc().is_ok_and(|d| d.node(id).is_some_and(|n| n.children.get(index) != Some(&link.node))) {
                    app.session.execute("node.reorder", &json!({"id":link.node,"index":index})).map_err(|e| e.to_string())?;
                }
            }
        }
        for old in old_links {
            if old.design.is_none() && !stored.links.iter().any(|l| l.node == old.node) {
                app.session.execute("edit.delete", &json!({"ids":[old.node]})).map_err(|e| e.to_string())?;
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
        let mut surviving: Vec<_> =
            selection.iter().copied().filter(|selected| app.session.doc().is_ok_and(|doc| doc.node(*selected).is_some())).collect();
        if surviving.is_empty() && !selection.is_empty() {
            surviving.push(id);
        }
        app.session.execute("select.set", &json!({"ids":surviving})).map_err(|e| e.to_string())?;
        Ok(meta)
    })();
    match result {
        Ok(meta) => {
            app.session.commit_interaction().map_err(|e| e.to_string())?;
            state.meta = meta;
            state.stored = Some(stored);
            state.saved_revision = editor.revision();
            state.host_revision = app.session.ds().map_err(|e| e.to_string())?.revision;
            state.host_document = Some(std::sync::Arc::downgrade(&app.session.ds().map_err(|e| e.to_string())?.doc));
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
    if !ui.input(|i| i.pointer.any_down())
        && let Err(error) = flush(app, &mut state)
    {
        state.error = error;
    }
    app.drawmod = state;
}

pub(crate) fn finish_ui(app: &mut FigApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if app.ui.right_tab != RightTab::DrawMod && !app.drawmod.native_ui {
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
    if !ds.doc.nodes().any(|n| n.plugin_data.contains_key(META)) {
        return None;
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
        if (self.ui.right_tab == RightTab::DrawMod || self.drawmod.native_ui)
            && let Some(editor) = &mut self.drawmod.editor
        {
            editor.raw_input(ctx, input);
        }
    }
    pub fn drawmod_before_ui(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if (self.ui.right_tab == RightTab::DrawMod || self.drawmod.native_ui)
            && let Some(editor) = &mut self.drawmod.editor
        {
            editor.before_ui(ctx, frame);
        }
    }
}
