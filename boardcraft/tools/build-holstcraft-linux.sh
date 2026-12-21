#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname -- "${BASH_SOURCE[0]}")/../vendor/figcraft"

if ! command -v cc >/dev/null && [[ -d "$HOME/.local/opt/holstcraft-fedora/bin" ]]; then
    export PATH="$HOME/.local/opt/holstcraft-fedora/bin:$PATH"
fi

# Keep rebuilds affordable on low-memory machines. Canvas rasterization and
# texture conversion run for every edit, so keep those dependencies optimized.
graphics=(
    tiny-skia tiny-skia-path egui epaint ecolor emath egui-wgpu egui-winit eframe
    figcraft-render figcraft-geom figcraft-color figcraft-pathops figcraft-doc
    kurbo bytemuck rayon rayon-core strict-num arrayvec arrayref ab_glyph
    ttf-parser moxcms ahash egui_extras
)
profile=(--config 'profile.dev.package."*".opt-level=0')
for package in "${graphics[@]}"; do
    profile+=(--config "profile.dev.package.$package.opt-level=3")
done

# Avoid invalidating the PhotoCraft build on every run for a missing font manifest.
if [[ ! -v CRAFT_FONTS_DIR && ! -f ../craft-fonts/fonts/manifest.txt ]]; then
    export CRAFT_FONTS_DIR=""
fi

# Building both UI crates concurrently exhausts memory on 8 GB machines.
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false
cargo +stable build --locked -p figcraft --bin figcraft \
    -j "${CARGO_BUILD_JOBS:-1}" "${profile[@]}"

# Replace the executable atomically so an open editor keeps its running image.
destination="../../dist/HolstCraft-Linux-$(uname -m)"
mkdir -p "$destination"
staged=$(mktemp "$destination/.HolstCraft.XXXXXX")
trap 'rm -f -- "$staged"' EXIT
strip --strip-debug -o "$staged" "${CARGO_TARGET_DIR:-target}/debug/figcraft"
chmod 755 "$staged"
mv -f -- "$staged" "$destination/HolstCraft"
realpath "$destination/HolstCraft"
