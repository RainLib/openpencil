#!/usr/bin/env bash
# tools/stage-web-assets.sh — copy the runtime-fetched product assets into a
# web bundle's `assets/` directory.
#
# The wasm bundle deliberately omits these (see `op_editor_core::web_assets`):
# the browser uses the static editor text module or fetches them on demand
# from `/pkg/assets/`, served out of the resolved bundle directory. The desktop
# binary still embeds them with `include_bytes!` / `include_str!`, so this
# script exists only for the web deployment.
#
# The layout under the destination MUST match the route literals in
# `prompt_center_previews.rs`, `scene_template_previews.rs`, `home_surface_paint_art.rs`,
# `property_panel_shader_gallery.rs`, `login_modal.rs`,
# `prompt_center_catalog.rs`, `scene_template_catalog.rs`, `icon_catalog.rs`, `bundled_fonts_web.rs` and
# `op_i18n::catalog_route`, `web_style_guides.rs` and `web_bundled_library.js` — these literals are in the editor,
# so a mismatch is a silent 404 per asset rather than a build error. The Rust
# side pins its half with route tests (the font manifest additionally asserts
# every listed file exists in the source directories staged below); this script
# is the other half.
#
# Usage: tools/stage-web-assets.sh <dest-assets-dir>
# Exit: 0 staged, 1 a source/catalog/prerequisite check failed.

set -euo pipefail

DEST="${1:?usage: stage-web-assets.sh <dest-assets-dir>}"
UI_ASSETS="crates/op-editor-ui/assets"
CORE_ASSETS="crates/op-editor-core/assets"
DESKTOP_FONTS="crates/op-host-desktop/assets/fonts"
NATIVE_ASSETS="crates/op-host-native/assets"
I18N_EXPORTER="tools/export-i18n-catalogs.py"

command -v python3 >/dev/null 2>&1 || {
  printf 'FAIL: python3 is required to export runtime catalogs\n' >&2
  exit 1
}

copy_dir() {
  local src="$1" name="$2"
  [ -d "${src}" ] || { printf 'FAIL: missing asset source %s\n' "${src}" >&2; exit 1; }
  mkdir -p "${DEST}/${name}"
  # `-R` not `-a`: no need to preserve ownership into a container image, and
  # BusyBox cp (the Docker build stage) has no `-a`.
  cp -R "${src}/." "${DEST}/${name}/"
  # Provenance manifests are a build-time record of which model produced each
  # preview; they are not fetched by anything and have no business in a
  # published bundle.
  rm -f "${DEST}/${name}/preview_provenance.json"
}

copy_file() {
  local src="$1" name="$2"
  [ -f "${src}" ] || { printf 'FAIL: missing asset source %s\n' "${src}" >&2; exit 1; }
  # `name` may carry a subdirectory (e.g. `fonts/Roboto-Regular.ttf`), so mkdir
  # the destination's parent rather than only `${DEST}`.
  mkdir -p "$(dirname "${DEST}/${name}")"
  cp "${src}" "${DEST}/${name}"
}

mkdir -p "${DEST}"
# Fixed relative ES module imported by the CanvasKit editor's Wasm glue.
# The full editor's English fallback is ready through this existing import.
python3 tools/export-web-editor-text.py "${DEST}/editor-text-assets.js"
copy_dir "${UI_ASSETS}/prompt_center_previews" "prompt_center_previews"
# The read-only browser tab fetches the same editable archive as desktop.
copy_file "crates/op-host-desktop/assets/starter-library.op" "starter-library.op"
# Use the same source as desktop without embedding it in the boot Wasm.
copy_file "${CORE_ASSETS}/prompt_center.toml" "prompt_center.toml"
# Serve the exact guide files as one versioned asset. Native keeps its embed.
python3 tools/export-style-guides.py "${DEST}/style-guides-v1.json"
copy_dir "${UI_ASSETS}/scene_template_previews" "scene_template_previews"
# The Home tutorial card requests the same JPEG as the embedded desktop build.
copy_file "${UI_ASSETS}/home_examples/coffee-demo.jpg" "home_examples/coffee-demo.jpg"
# Home and sign-in share this mark. Keep the native and browser pixels identical.
copy_file "${UI_ASSETS}/brand-logo-128.png" "brand-logo-128.png"
copy_file "${UI_ASSETS}/provider-logos-v1.txt" "provider-logos-v1.txt"
for shader in iridescent_glass spark_burst candlesticks_3d turbulence; do
  copy_file "${UI_ASSETS}/shader_gallery/${shader}.png" "shader_gallery/${shader}.png"
done
copy_file "${UI_ASSETS}/shader_gallery/tube_real_usage.jpg" "shader_gallery/tube_real_usage.jpg"
copy_file "${CORE_ASSETS}/pen-shader-catalog-v1.json" "pen-shader-catalog-v1.json"
# Scene-template `.op` documents — fetched when a template is instantiated.
copy_dir "${CORE_ASSETS}/scene_templates" "scene_templates"
# Keep exactly the desktop's catalogue order and bytes in one lazy request.
cat "${CORE_ASSETS}/scene_templates_prefix.toml" "${CORE_ASSETS}/scene_templates.toml" \
    "${CORE_ASSETS}/scene_templates_app.toml" "${CORE_ASSETS}/scene_templates_examples.toml" \
    > "${DEST}/scene-templates-v1.toml"
# Core (lucide + feather) icon catalog — fetched when the icon panel opens.
copy_file "${UI_ASSETS}/iconify-catalog-core.json" "iconify-catalog-core.json"
# The OFL design fonts the desktop binary embeds with `include_bytes!`. The
# browser has no bundled fonts of its own, so without these a document using
# e.g. Inter pops the missing-fonts modal and renders a fallback face; the web
# host fetches them all at mount (`op-host-web/src/bundled_fonts_web.rs`).
copy_dir "${DESKTOP_FONTS}" "fonts"
copy_dir "packaging/shared/fonts" "fonts"
# Roboto lives with the native host (it is also that backend's last-resort
# face), not in the desktop font directory, so it is staged separately.
copy_file "${NATIVE_ASSETS}/Roboto-Regular.ttf" "fonts/Roboto-Regular.ttf"

# Validate all 15 canonical Rust tables, then stage the 14 fetched catalogs
# under their Locale::code() BCP-47 filenames, including
# the zh-CN catalog that the signed-out editor loads before the first paint.
python3 "${I18N_EXPORTER}" --check
I18N_DEST="${DEST}/i18n"
python3 "${I18N_EXPORTER}" --output-dir "${I18N_DEST}"

expected_i18n_files="$(
  printf '%s\n' \
    de.json es.json fr.json hi.json id.json ja.json ko.json pt.json ru.json \
    th.json tr.json vi.json zh-CN.json zh-TW.json | LC_ALL=C sort
)"
actual_i18n_files="$(
  find "${I18N_DEST}" -mindepth 1 -maxdepth 1 -exec basename {} \; | LC_ALL=C sort
)"
if [ "${actual_i18n_files}" != "${expected_i18n_files}" ]; then
  printf 'FAIL: expected exactly 14 runtime i18n catalogs, found:\n%s\n' \
    "${actual_i18n_files}" >&2
  exit 1
fi

staged="$(du -sk "${DEST}" | cut -f1)"
printf '  ✓ staged runtime assets into %s (%s KiB)\n' "${DEST}" "${staged}"
