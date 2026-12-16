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
