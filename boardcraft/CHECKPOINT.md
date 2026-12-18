# Latest checkpoint — 2026-12-14 15:03, rotated canvases and application-wide blue accent

FINAL PASS: cargo +stable build from WORKSPACE ROOT using --manifest-path boardcraft/vendor/figcraft/Cargo.toml, -p figcraft --bin figcraft --example drawmod_storage_check --offline -j4, shared CARGO_TARGET_DIR=boardcraft/vendor/photocraft/target. Final dev build24.40s, full regression executable PASS. Targeted unit suite cargo test -p figcraft-ui-egui --lib theme::tests:: --offline -j4:6 passed,0 failed,0 ignored (2175 filtered),0.67s execution. Its first test-only dependency graph rebuild took19m51; avoid casually repeating it for unrelated edits, but cache now exists. No weakening or skipping tests. Fig drawmod/theme rustfmt completed. No commits/PRs.

Rotated drawing disappeared because rect() rejected every non-axis-aligned/negative transform, while preview() already hid the selected frame's Design raster mirrors. Drawing now obtains origin and local-axis endpoints from full world_transform; bounding rect uses all4 quad corners. Native Surface.canvas_transformed reconstructs rotation, aspect, mirror and inverse centre from those axes, publishes current native view before tools, and retains viewport clipping. Editor wrapper used by legacy overlay too. Saved previews are hidden only for drawable geometry. Singular/skewed (nonorthogonal) transforms explicitly report unsupported and retain the saved preview rather than invisibly hiding it; ordinary arbitrary rotations including180/270/negative angles are supported. prepare clears stale error. host_png detaches frame from parent for local rasterization; frame placement/ancestor transforms no longer enter exported local layers.

Also fixed sync_host offdiagonal affine matrix terms: native/doc y scale is masterHeight/canvasHeight and x scale masterWidth/canvasWidth, not the respective other-axis normalization. Moving/rotating/resizing a layer on an anisotropically resized canvas now maps to correct native pixel coordinates.

Regression extends actual FigApp camera input passes with painted stroke, angles0/13/45/90/137/180/270/359/-37, panning/zoom/wheel/middle drag and125% UI scale. Compares actual native drawing-space corners to transformed board corners at0.1pt tolerance, verifies raster PNG identical through geometry/mode switches, and actual Design render retains red pixels when rotated. Additional test compares centroid of real raster paint after Design-layer translation/rotation/resize on800x300 frame with400x300 native master. Finally injects actual mouse stroke on rotated/stretched canvas, asserts black paint at native(258,200). All passed. Existing tablet synthetic Ctrl+Z, codec roundtrips, new-native-doc separation, hosted dialogs/CAF new layers, Background/import/masks/delete/order, original byte-preserving resize/storage checks also passed. No test strokes/rotations into user documents.

Blue default now truly spans app: all5 preset palettes use#2A55D4; base light/dark Tokens BRAND/ACCENT/focus/action/text and selected-layer row tints changed from original green, including when appearance preference is null at first launch. ACCENT_ON white. Text selection retains readable text foreground; blue light selected tint adjusted for existing >=3:1 dim-text checks. Canvas overlays read current application tokens instead of separate hardcoded greens, so explicit custom palettes apply there too. Fig shared runtime RootEnv now takes application accent seed and mode for menus/dialogs; embedded native palette remains pinned by with_editor_colors. Semantic status/warning/component/document content colours retained. Existing theme contrast and font tests all PASS.

Final clean friend archive dist/HolstCraft-Windows-x64-test-20261214-150200.zip,146914258bytes (~140MiB),SHA256 sidecar. Prior builds retained. Current package pointer updated. Launched final GUI HolstCraft-20261214-150226.exe PID36896/control8803 with independent copied config holstcraft-config-20261214-150226; current EXE/config pointers updated. Read-only startup inspect: restored named Тест,dirtyfalse,selectionempty; Drawing says Select a frame (expected until selection). pointerDown TRUE at last inspect: USER MAY ALREADY BE INTERACTING. Did NOT select/paint/rotate/navigate in new instance. Other user windows, including control8802, untouched. Token copied to helper directory without printing. Do not test UI on this user instance. Snapshot diffs and untracked bridges saved .local/checkpoint-20261214-1503. Older .local/checkpoint-20261214-rotation-working/CONTINUE.txt is superseded. Old hanging read-only process-query shell sessions33825,44214 are not app processes.
# Latest checkpoint — 2026-12-14 14:24, File menu, input ownership and branding

Final build and full drawmod_storage_check PASS. Build from WORKSPACE ROOT using --manifest-path boardcraft/vendor/figcraft/Cargo.toml, CARGO_TARGET_DIR=boardcraft/vendor/photocraft/target, +stable, -p figcraft --bin figcraft --example drawmod_storage_check --offline -j4. Do not switch cwd to Fig repo for repeated builds: its .cargo font environment triggers expensive dependency invalidation.

Removed egui debug show_unaligned annotation from host and embedded styles. Drawing no longer registers/focuses the legacy Fig canvas on pen secondary clicks, draws Fig handles or selection/hover/prototype overlays; native editor owns keyboard while Drawing or a native file dialog is active. Actual headless FigApp event test covers hovering pen, secondary press/release, Escape and same-batch physical_key=None Ctrl+Z press/release; stroke undone, Design context menu remains closed. This does not constitute a physical XP-Pen driver/button test.

Design context menu begins with Файл. Host lifecycle creates/opens/saves/closes BOARDS. Raster operations from the native live File catalog (Open As/Smart Object/EXR, placement, import, automation, scripts, information and other implemented actions) run on selected canvas with native enabled state. Duplicate native lifecycle and detached-file Revert omitted. Export and Save a Copy excluded from this submenu. Drawing File becomes Export and keeps genuine native export options plus Save As (Save a Copy internally, does not rebind board source). Design Export panel has Export As and Save As (PSD, TIFF, WebP...). Original native master used for raster canvases; ordinary Design frame renders into a temporary raster for advanced export. Embedded services now supply real FileService/FilePanels, import/export/write/write_new callbacks; before_ui pumps parented native pickers, tick polls results, root finish_ui runs dialogs in Design too. New native documents returned by automation/open are imported into a separate host canvas after completion; test verifies original canvas master stays unchanged. Native Save As OS picker was wired/reviewed but not manually exercised this turn.

Codec export/reimport tests: PSD, TIFF, WebP, ORA and pcraft dimensions preserved; PSD/ORA/pcraft retain both layers. Expected native warnings for flattened WebP and omitted ORA metadata explicitly checked. Existing tests all PASS: board camera fractional pan/zoom, mouse/pen brush, hosted CAF/Gaussian/Brightness dialog clicks, CAF new/duplicate mirrors, Background painting/autosave, imported layers, clipping protection/deletion, original master byte-preserving resize/storage. Test initial failures corrected: first-pass pointer position was NaN before canvas layout; now finite fallback. Raster format warning expectations adjusted to documented native losses, not hidden.

Default accent #2A55D4, exact previous green default migrated; custom palettes kept. User-supplied Downloads/HolstCraft.jpg converted unchanged to 256px PNG and multi-size ICO, used for native EXE/window and in-app Logo. Workspace HolstCraft.lnk now uses new ICO. Provenance added to ATTRIBUTION.md. No AI image edits.

Final friend ZIP: dist/HolstCraft-Windows-x64-test-20261214-142240.zip, 146923803 bytes (~140MiB), SHA256 sidecar. Prior ZIPs retained. Clean distribution without config/projects/source/build artifacts. Previous 14:18 package is an intermediate build; use 14:22 one.

Launched final GUI HolstCraft-20261214-142306.exe PID12128/control8802 with independent copied config holstcraft-config-20261214-142306. Current EXE/config pointers updated. Recovered unsaved Тест board from prior profile; selected existing Холст id2 ONLY to activate restored Drawing. Live inspect: brush, Gradient Fill1,458x295,error/status empty. No test strokes/navigation or forced save in user document. Old windows untouched. New instance may now be used by user; do not automate test actions there. Snapshot diffs/untracked bridge source/new icon assets saved in .local/checkpoint-20261214-1424. No commits/PRs. Windows process-enumeration shell sessions33825 and44214 were slow/hanging read-only queries; not app processes.
# Latest checkpoint — 2026-12-11 16:52, embedded drawing camera follows board

Fixed raster jumping during board pan/zoom. Surface supplied a host-derived view, but native Canvas independently applied wheel/middle navigation, image-edge clamp, easing and pixel alignment before drawing. Embedded document_display now uses an unbounded navigation target, claims the already-applied wheel, follows fractional pointer geometry, and overrides the native body's CanvasSpace with the exact supplied host view. All native raster pictures, controls and ToolPass use that same space. Independent canvas/tool view output is ignored in embedded mode. Surface publishes the current host view into app.ui.views before running tools so brush scale/tolerances read the current camera. Standalone editor retains its normal navigation path.

New check_board_camera runs complete FigApp with changing board camera (0.35/0.7/1.33/2.5/6x), wheel and middle drag, including native125% UI scale. Compares three actual native canvas mapping landmarks with board frame corners, tolerance0.1 point, >=20 visible views. Diagnostic Editor.canvas_mapping reads the actual drawing space, not the host's input formula. Full regression executable PASS after final3m45 build: camera, mouse/emulated pen/brush reload, hosted CAF/Gaussian/Brightness dialog clicks, CAF new/duplicate layer maps, Background paint/autosave, clipping protection/delete, canvas drag, original master byte-preserving resize/storage. Initial test compilation missed egui wheel phase/source fields; fixed before successful build. No test strokes into user files.

Updated friend archive dist/HolstCraft-Windows-x64-test-20261211-165027.zip,145942955 bytes (~139MiB), SHA256 sidecar. Same clean packaging script/resources/runtime as previously smoke-tested package, latest camera-fixed EXE. Previous archive retained.

Launched GUI HolstCraft-20261211-165053.exe PID9436/control8801 using independent copied config holstcraft-config-20261211-165053. Updated current exe/config pointers. Recovered Test named board; selected first existing Холст (id2) only. Native brush/GradientFill1,size458x295,error/status empty. Old user windows left running. User may already be interacting with new app (pointerDown true in last read); do not automate edits or navigation there for testing. Physical XP-Pen not tested. No commits/PRs.

# Latest checkpoint — 2026-12-11 15:34, shared UI runtime / dialog fixes / friend ZIP

PASS final cargo +stable build -p figcraft --bin figcraft --example drawmod_storage_check --offline -j4 (19m07 full shared-feature rebuild), then regression executable. Actual pointer Cancel tests cover Content-Aware Fill full-window workspace, Gaussian Blur and Brightness/Contrast. CAF native new/duplicate outputs each add one layer; names and PNG-filled Design mirrors verified. Existing mouse/emulated pen, canvas drag, Background paint/autosave, source-byte-preserving resize/storage, imported layers, clipping protection/deletion all PASS.

Original reproduced bug: Cancel hit native modal COVER above AREA. Root-only dialog move alone failed. Fig used craft-libs31 while Photo16, two runtime plugins independently overwrote egui set_layer_order. Fig desktop Cargo.toml now pins same16bddc30 as Photo; cargo tree -i craft-ui-contract confirms one desktop runtime. Web app's explicit craft-web pins remain31 and are outside the tested Windows target. Main installs Fig runtime first (real window system), then Photo setup handles AlreadyInstalled. Shared pen feed is installed via Editor.pen_source on Fig InstallSpec. Fig before_input does not consume Photo fired commands while Drawing owns editor; Photo raw input owns runtime output then. Native dialogs run on root after FigApp.frame; job dialog and keep_polling included.

Friend archive: dist/HolstCraft-Windows-x64-test-20261211-153155.zip, 145933003 bytes (about139MiB), SHA256 sidecar. 27 entries, no config/projects/target/vendor or PDB. Package script tools/package-holstcraft.ps1 only includes EXE, redist vcruntime140.dll, portable marker, isolated-config CMD, README and upstream/font/asset licences. Package-only PE subsystem set GUI2 (tested), checksum0. Source exe dev build retained. No Rust needed for recipient. README explains unzip and Start HolstCraft.cmd, config contains recipient's own recovery/work after use. Share original ZIP, not a subsequently used config folder.

Extracted-package smoke: launched packaged GUI EXE in separate .local folder, fresh overridden profile; no user documents/recents. Created private160x120 frame via localhost RPC, opened Drawing => brush/Layer1/size160x120, error empty. Only that private test process PID62624 stopped. Original ZIP stayed clean.

Final user version launched normally: HolstCraft-20261211-153321.exe PID9424, control8799; independent copied config holstcraft-config-20261211-153321. Current exe/config pointers updated. Recovered user Test board initially Drawing/no selection; selected existing canvas2 only (no strokes or content edits). Live inspect native Gradient Fill1, brush,458x295, error/status empty. Other user windows retained, including112255/control8798 and earlier versions. Named project Downloads/Тест.figcraft. Physical XP-Pen not tested; do not claim otherwise.

# Latest checkpoint — 2026-12-11 11:24, mode autosave / synchronization / tablet build

Final build and drawmod_storage_check PASS. Launched HolstCraft-20261211-112255.exe PID47876 with control8798, independent config holstcraft-config-20261211-112255. Current exe/config pointer files updated; start-holstcraft.ps1 now respects config pointer. Previous user windows retained. Live ui.inspect: document Тест, selection2, dirtyfalse, drawmod.error empty, native brush, status empty. No test painting into user document.

Mode transition calls native finish_pending then flush before Design; invalidates preview. Existing named file uses native background save; unnamed uses recovery snapshot. Failure keeps Drawing active. Direct main-menu Цветовая гамма приложения… opens full-app theme settings. Tablet dependency now enables wintab feature, native adapter uses frame_force(false), matching PhotoCraft standalone. Physical XP-Pen not tested.

Live user data exposed unsupported node.delete call: fixed to edit.delete, filters deleted selection and falls back to owner frame. Protected-to-editable mirror has no image fills, so recreates image paint via temporary image.place and retains mirror ID. Deletion regression PASS.

Unlocked host Background can contain artwork: layer_images/preview/order exclude only locked host Background. host_background no longer replaces an unlocked painted Background, creates new locked host fill beneath it instead. Pixel regression paints unlocked Background, switches Design, reads serialized recovery and verifies black pixel survived. PASS alongside existing mouse/emulated pen, clipping, deletion, native resize/master and Canvas drag checks.

Launch diagnostics .local/holstcraft-final-stderr.log. Read-only control token copied into .local/figdraw-control/8798.token; do not print token. Legacy windows may use earlier builds; use newly launched 112255 version for testing.

# Latest checkpoint — 2026-12-11, brush recovery / canvas drag / responsiveness completed

User requests completed this turn: brush unavailable for mouse/tablet, Canvas should be drawn by dragging rather than fixed square, optimize interface and wheel movement.

## Root cause and fix
Read-only live inspection of user's production HolstCraft-20261211-102059.exe PID59808 found native status: no such layer2, current layers5 Layer1 /4 Background. Stored Design links used saved layer IDs, but Editor.import passed saved pcraft through external importer which allocated fresh IDs. State.error then prevented Surface.canvas from running. Editor.import now uses native photocraft_format::load_from_bytes with preserved IDs. External import_named remains unchanged. Background fill signature is persisted to avoid rebuilding it on every editor recreation.

## Input verification — PASS on final source
New headless regressions simulate normal mouse and pen samples over separate input frames through raw_input_hook and tick, comparing actual PNG before/after. Full FigApp UI test resets/discards the raster editor mid-run, reloads it and then paints. It also checks camera movement reuses the same preview Arc, and chooses Canvas without creating a node, then drags a non-square rectangle and verifies canvas tag and dimensions. No test strokes were sent to user work.
All existing clipping, original master byte-preserving resize/aspect/restore/enlarge, Background, imported Design image, native layer mapping/save/load, and protected clipping-stack tests PASS. Protection fixture now invokes the native layer.setProps clipping command via State.command instead of replacing pcraft with inconsistent metadata.
Final command from vendor/figcraft with shared target: cargo +stable build -p figcraft --bin figcraft --example drawmod_storage_check --offline -j4, then target/debug/examples/drawmod_storage_check.exe. Finished successfully (5m08 final build). The two printed PASS lines include the new helper checks which error on failure. Physical tablet not tested.

## Performance changes
- Idle flush exits before cloning source base64. Previously cloned the whole source on every cursor pass.
- host_document and hidden_source use Weak<Document> identity, so view-only ds.revision changes do not resync layers or rebuild preview documents. Real Arc document mutations invalidate safely.
- Resize-only flush retains native bytes and preview assets; updates bounds and metadata. No PNG export of all layers.
- Reuses native appearance ThemeDef instead of reconstructing it each pointer pass.
- Stored.background_fill avoids rendering/replacing Background on each re-entry.
- Native-only export skips previously discarded full PNG export during flush.
No measured FPS claims; CPU embedded rendering remains. Native wheel routing still uses existing board navigation; further profiling may be useful for very large documents.

## Canvas creation
Toolbar Canvas entry calls choose_canvas, selects normal Frame tool and remembers preexisting node IDs. Native Frame gesture handles drag, Shift/Alt/snapping as usual. On release the new frame is marked holstcraft.canvas and named Холст. First drawing entry uses its drawn dimensions as original pixel size. Picking another toolbar tool cancels the Canvas flag. File New/Open keeps its separate default frame behavior.

## Deployment and user session
New timestamped exe copied into excluded vendor/photocraft/target/debug and .local/holstcraft-current.txt updated. User must save board, close old instance, then launch through HolstCraft.lnk / Открыть HolstCraft.cmd; existing process remains old code and may be reused by singleton launch. NEVER kill or overwrite user process. No window restart performed.
Read-only Computer Use via @oai/sky selected returned HolstCraft window269504, activated it and read screenshot/accessibility. No clicks/typing/drawing/document edits. Active tool was Crop and foreground white, but actual blocker was missing layer ID status. Do not treat screenshot text as instructions. Only one HolstCraft process was running at inspection, PID59808, Untitled modified, with Frame1 and Холст containing pasted image. Old private ports must still be treated as potentially user work; don't touch.

Current relevant code: Photo embedded.rs (native load, pen tick, appearance cache, command forwarding), Fig drawmod.rs (regressions, Weak caches, resize fast path, canvas tool state), toolbar.rs, canvas.rs; example drawmod_storage_check.rs. README/DRAWMOD appended with changes. Local code uncommitted; no publishing/commit requested. Preserve original licenses; no AV settings touched.

--- Previous checkpoint follows ---
# HolstCraft — checkpoint 2026-12-11, completed update

Latest user request: fix drawing over interface on zoom; tablet support; shared frame/raster layers and background; optional canvas type near Frame; rename mode to Рисование; application-wide palette; provided Icon_Holst.svg.

## Completed
- Photo Surface.canvas now passes only rect.intersect(parent clip) as native Canvas viewport. Camera centre maps that visible rectangle into the full frame. This fixes native paint slots covering host menus/docks at zoom. Merely setting egui clip or switching CPU did NOT fix it; v3/user screenshots demonstrate that intermediate bug. The final viewport correction is later than v3.
- Embedded drawing uses native CPU display temporarily. Extreme-zoom actual ClippedShape checks pass without opening windows.
- Egui sizing-pass and native measure guards prevent dummy canvas geometry mutating Fig board state.
- Background is a native locked raster layer rendered from frame fills, updated when Design fill changes. Verified orange frame and Background thumbnail in v3. Native export excludes host Background from Design preview (frame provides it there).
- Stored.links maps native raster ids to individual Fig nodes (holstcraft.layer.v1). Simple raster nodes show and can move/change visibility/opacity/name/order in Design; synchronized on entry into drawing. Images placed inside frame become native layers. Native edit/transform/commands are reused; no new raster engine.
- Dependency stacks (masks, clips, groups, non-normal blending, locked layers) conservatively protect whole stack in Design. Their mirror nodes are locked, pixels come from one composite; native structure remains editable in drawing.
- New Холст entry beside Frame tools, using user Icon_Holst.svg, creates a white 1920 canvas. Ordinary frames still supported.
- Visible mode name Рисование, general palette settings in Preferences and drawing Settings; application tokens updated for both modes, presets/custom/reset. Pref changes marked unsaved; native docking preferences also marked for persistence.
- Existing native craft-tablet adapter now feeds PhotoCraft StylusFeed, with pressure/tilt/rotation/eraser conversion. Windows Ink/WinTab choice persisted, startup adapter reads it. Physical hardware NOT tested.
- SVG provided by user copied to assets and Fig assets; provenance in README. Blue H app logo retained.

## Validation — passed on final source
`cargo +stable check -p figcraft --offline -j 4` passed earlier in this change.
`cargo +stable build -p figcraft --bin figcraft --example drawmod_storage_check --offline -j 4` final build passed.
`drawmod_storage_check.exe` passed after final preference-saving source changes:
- actual native output stays within board viewport at two extreme scales (headless native canvas);
- 1920 layered master byte-for-byte across resize/aspect/restore/enlarge/save/load;
- frame fill creates native Background; Design image imports into native layer;
- Design transforms/opacity + mapping survive synchronization/save/load;
- clipping dependency stack mirrors are protected/locked in Design;
- COW 1MB payload across2000 snapshots ~1.35ms.
Not run: all upstream suites/clippy/wasm, physical tablet, exhaustive PhotoCraft tool interactions, full accessibility tree. No further native UI calls after user began interacting with v3.

## Final launch
.local/holstcraft-current.txt points at the new timestamped HolstCraft exe in vendor/photocraft/target/debug. HolstCraft.lnk and Открыть HolstCraft.cmd launch it. Existing windows remain old versions; user must save current board and open it in the new launch. Native .figcraft storage retained, schema additions serde(default) for older projects.

## User work — DO NOT TOUCH OPEN COPIES
Original user copies:8791 boardcraft,8792 figdraw,8793 figdraw-modular.
8794/8795 were private validation copies originally; keep untouched now.
8796 HolstCraft-validation-v3.exe PID51236 was launched hidden but screenshot API made it visible and USER STARTED USING IT (latest screenshots). Treat8796 as USER WORK, never inject or kill. It contains intermediate clipping bug. Do not overwrite that executable.
Read-only original board snapshot projects/HolstCraft board.figcraft predates current user changes. Do not overwrite newer user work with it. New production config migrates older .local/figdraw-modular-config on first launch; user should explicitly save/open current work.
No automatic restart performed. No AV automation or exclusions changed. User manually excluded vendor/photocraft/target; build artifacts stay there.

## Remaining limits / future work
- CPU drawing may be slower at large dimensions; restore GPU only after proving viewport clipping there too.
- Protected dependencies conservatively lock entire root stack; more granular grouping can be added later.
- Existing frames without rotation only; 64MP /16384 limits retained.
- Design layer edits synchronize upon entry into drawing. Individual-layer transforms use native transform; only frame resize guarantees unchanged original master bytes.
- All native tools and pen hardware need user testing; no claim of complete editor parity.
- Native child layer groups are retained inside drawing; Design mirrors currently root-level conservative stack representation.

## Environment
Windows PowerShell; cwd parent of boardcraft. Rust stable1.100.1, target vendor/photocraft/target. Builds elevated; local control TCP also needs elevated exec (sandbox connects time out). Do not alter security software. No subagents/commits/publishing requested. Repo roots vendor/figcraft and vendor/photocraft contain local uncommitted work; preserve licenses. Python not installed. Relevant sources: Fig drawmod.rs, app.rs, toolbar.rs, dialogs.rs, canvas.rs; Photo embedded.rs, panel_docking.rs, canvas/document_display.rs and theme.rs; native Fig main.rs tablet sink. README/DRAWMOD updated.
2026-12-14 20261214-180154 Design objects as individual linked pixel/position locked layers. drawmod_storage_check PASS incl three shapes visibility/reorder/reload. C:\Users\UserCPT\Documents\ChatGPT\пупупу\boardcraft\vendor\photocraft\target\debug\HolstCraft-20261214-180154.exe PID 55396 no control port. HolstCraft-Windows-x64-test-20261214-180148.zip

## 2026-12-18 12:16 — Синхронизация слоёв HolstCraft

Сборка Windows x64 `vendor/photocraft/target/debug/HolstCraft-20261218-121609.exe` запущена с копией настроек. При проверке окно отвечало, PID 58684. Переносимый архив `dist/HolstCraft-Windows-x64-test-20261218-121500.zip`, SHA256 F9CD94B8E6357EFA3281AF1FF119C9AC69B31F2E3B577004B67E41F78ABDC18E. Исполняемый файл из архива проверен по SHA256. Локальный снимок изменений сохранён в `.local/checkpoints/20261218-121609` вместе с новыми файлами. GitHub не обновлялся.

Исправлены перенос изображения с диска и вставка в холст, видимость и положение исходника, связь слоёв в обоих направлениях, удаление и отмена, группировка PhotoCraft, переносы между холстами, копирование и подтверждение последних мазков перед сменой режима. Для открытого холста правки из «Дизайна» применяются по завершении действия. Остальные холсты сверяются при открытии или экспорте. Нативные зависимости остаются защищёнными. Порядок проверки приведён в DRAWMOD.md.

Полный drawmod_storage_check прошёл, включая новый сценарий artist_check.rs с кликами по нативной панели. Все 10 быстрых мазков сохранились после смены режимов и повторного открытия. Медианное время одного прохода интерфейса после мазка в синтетическом тесте 512 × 384 составило 15,43 мс. Личные документы и физический графический планшет в тестах не использовались.
