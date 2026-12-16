# HolstCraft checkpoint — 2026-12-11, paused by user (limits)

User explicitly requested STOP and SAVE. Do not continue builds/testing until asked to resume. Source changes are saved. No production launch or ready-build claim.

## Current objective
FigCraft base with original Design board/left UI, embedded PhotoCraft native modular docking/tools/menus in DrawMod. App name HolstCraft, supplied blue H logo. Settings palettes/custom colors/reset. Fix clipped options bar, laggy Design pointer, DrawMod background matching Design frame fill. Preserve layered master across frame resize.

## Source state
- Fig repo vendor/figcraft, Photo repo vendor/photocraft. Local modifications uncommitted. Root workspace contains unrelated projects; scope boardcraft only.
- Native Photo UI embedded via Photo crates/ui-egui/src/embedded.rs and panel_docking.rs callback. Fig drawmod.rs owns frame master + preview + resize history. Fixed Fig right panel hidden in DrawMod.
- Native layered pcraft base64 in node.plugin_data. Changed plugin_data to existing Shared<BTreeMap> COW type, adapting format/collab. Avoids payload copy on each snapshot; transparent serialization.
- Photo setup pointer_move_gate(None) added after eager install: standalone gate likely blocked Fig Design pointer flow.
- Fig canvas DrawMod sense changed to hover. Need verify real drawing carefully; see unresolved issue below.
- Settings Russian color heading, presets/custom/reset, options panel natural height instead of exact38.
- Photo embedded checkerboard/pasteboard suppressed, ground transparent. UI test showed this ALONE still gives dark frame because native Canvas style paints SurfaceCanvas first.
- LATEST change: AppTheme.with_transparent_canvas() clones ThemeDef, clears apps, pins SurfaceCanvas transparent both modes; Editor.appearance calls it. BUILD STARTED but NOT verified before user stop.
- Logo assets and PE branding HolstCraft implemented. Internal Cargo crate/bin names remain figcraft.
- README.md and DRAWMOD.md updated current architecture. Launch scripts and HolstCraft.lnk exist, but .local/holstcraft-current.txt NOT created yet: launcher not ready until final validated build is copied/versioned and pointer written.

## Validation
Full build app+example succeeded before latest transparent-theme change (4m26s). Command from vendor/figcraft with CARGO_TARGET_DIR pointing ../photocraft/target:
`cargo +stable build -p figcraft --bin figcraft --example drawmod_storage_check --offline -j 4`
Run target/debug/examples/drawmod_storage_check.exe: PASS. Layered1920 master survives shrink/aspect/restore/enlarge/save/load byte-for-byte; actual DrawMod prepare/flush/preview passes; COW isolation passes. 2000 snapshots with1MB metadata:1.3703ms.

Latest build session22684 started for transparent-theme change; user stopped during compile Fig UI. It is being interrupted as part of stop. Do not assume latest binary contains change.

## Important unresolved UI issue (next investigation)
Private validation port8795 initially displayed correct native modular UI, natural options height and dark frame over orange Design fill. Design screenshot confirms frame fill #E6A244. Latest theme fix intended to remove opaque native canvas surface, not visually checked.
After switching Design -> DrawMod and queueing a brush gesture, inspect showed selection missing, error 'Select a frame to draw in it', and canvas.rect=[2,27.0625,156.84375,27.0625] (measurement dummy geometry!). Earlier panel_docking guarded native measure::active for CANVAS and GroupAtShow, but another measurement path still corrupts Fig canvas rect/state. This can cause lost selection and brush failure. Find ALL callbacks to external Fig canvas, skip measure passes, avoid Fig input mutations during measurement. Do not claim drawing fixed.
Single-batch brush on older8794 binary DID produce continuous stroke; separate API calls produced dot (likely disconnect cleanup). API input batches processed asynchronously; inspect/screenshot must wait for actual UI pass.

## Running copies — do not touch user's work
- User modular figdraw-modular.exe PID60648 port8793, config .local/figdraw-modular-config: NEVER kill, inject, overwrite.
- Older user copies port8792 figdraw.exe and8791 boardcraft.exe likewise do not touch.
- PRIVATE hidden validation PID61088 port8794 older binary.
- PRIVATE hidden validation-v2 PID71204 port8795 current pre-theme-fix binary, disposable test document only. Config .local/holstcraft-validation-v2-config. tools/start-validation-v2.ps1 creates hidden copy/launch.
- Hidden tests use FIGDRAW_TEST_HIDDEN=1 debug flag, HOLSTCRAFT_CONFIG_DIR + legacy FIGCRAFT_CONFIG_DIR, FIGCRAFT_CONTROL_DIR=.local/figdraw-control, --control8795. Production launcher removes hidden flag.
- control-figdraw.ps1 -Port8795 -Method ... -ParamsJson ... requires escalated exec (sandbox TCP times out). Never print token. node.get params only id,fields,outline (depth invalid).
- Non-escalated session12726 may still be timing out trying private8795 calls; interrupt on resume if needed. No user ports involved.

## Preserved user board
Read-only API file.saveAs data:true snapshot from8793 saved projects/HolstCraft board.figcraft (1,178,821 bytes). Original window untouched; may have newer unsaved work now. Do not overwrite or close original. Launcher migrates original config excluding locks on first launch.

## Files / artifacts
.local/fixes-v2.png: native DrawMod/options, dark frame before final theme fix.
.local/design-v2.png: orange Design frame.
.local/settings-v2.png may show failed/dummy canvas state; inspect before trusting.
.local/brush-single-batch.png: older private test continuous black line.
assets/HolstCraft.png exact user logo;256PNG and ICO standard conversions. HolstCraft.lnk points start-holstcraft.ps1.

## Build and environment
Windows PowerShell; Rust stable1.100.1. Shared target MUST stay vendor/photocraft/target (user manually excluded in Kaspersky). Do not alter/bypass/automate AV. Builds require escalated tool. Python alias is not installed. Use rg and PowerShell. No subagents requested. No commit requested.
Optional missing craft-fonts manifest warnings harmless but trigger rebuild cascade. Do not change profiles casually. Native Photo UI dev opt-level1 already set. Preserve upstream licenses/credits.

## Resume steps
1. Read this checkpoint and inspect current source/build state. Complete transparent theme compilation.
2. Fix measurement callback corrupting Fig canvas geometry/selection; test on NEW private hidden instance only. Confirm orange fill matches and real strokes/Design cursor work.
3. Test palette reset/persistence and dock movement on private instance. Do not claim untested Photo tools.
4. Copy validated figcraft.exe to unique HolstCraft-timestamp.exe and write .local/holstcraft-current.txt (build-holstcraft.ps1 does this, but may rebuild). Verify launcher.
5. Update checkpoint with actual verification. User's open app remains untouched.
