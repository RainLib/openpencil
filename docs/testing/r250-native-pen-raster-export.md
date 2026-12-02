# Native Pen still-raster export

The native still exporter now scopes the [R248 Skia Fill and Effect ports](r248-native-pen-effect.md) on the actual allocated `Surface`. Page and selected-node PNG use that path, including padded file exports and the File PNG authored-stroke projection. JPEG and available WebP encoders share it without changing their background or quality rules. `render_page_rgba(page, scale)` is the unencoded page entry. It returns tightly packed straight RGBA8 with the same crop, scale and transparency as PNG. Only that final CPU output conversion exposes pixels to Rust. Shader resources use Skia images and context-owned surfaces throughout.

The export canvas already maps scene coordinates to output pixels. The shared painter stays at zoom 1, Effect takes its explicit `Raster(scale)`, and the generated Fill scope requests the same density without changing the ordinary painter's historical DPI. Design canvas still uses camera zoom and DPR. Scope follows compatible color children, not masks. An earlier Effect cut still uses the receiving node's original lower scene, and the detached Object/SDF crop does not inherit the output scissor. An isolated node export does not paint or sample external page siblings.

The 1×1 image-discovery probe and generic `&Canvas` callbacks remain unbound. Vector SVG/PDF, structured HTML/PPTX and debug-screenshot Canvas callbacks, motion output and native Play keep their previous rendering routes. The Play shell can change camera and scene during deck or device transitions, so this slice does not install a blanket stage scope. No Gallery, loading, or authoring switch changed.

## Reproduce

Use the integration worktree's fixed target:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-render-export --lib native_pen_export
bash scripts/cargo-local-verify.sh test --locked -p op-render-export --lib
bash scripts/cargo-local-verify.sh test --locked -p op-render-export --test file_stroke_outputs --test file_open_cap_outputs --test stroke_geometry_routes --test routed_shader_clock --test motion_playback_parity
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_effect_raster
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_effect_shared_scene_in_offscreen_ganesh_gl -- --ignored --nocapture
```

The synthetic author-data fixture calls the official export entries. It saves and decodes page and padded board PNGs and checks File PNG and raw RGBA against the saved page. The two-cut shader only passes on full-crop AA from an overflowing child, signed alpha SDF, the independently transformed sharp lower scene, and the decoded 5 × 3 last image. Pixel probes exercise the quarter-turn, ancestor clip, transparent and partially transparent output outside the logical rectangle, and blur plus one root opacity. Standalone generated Fill distinguishes 1× and 2× field extents. The missing-image PNG must equal the ordered fallback byte-for-byte in decoded pixels, and a rotated ordinary PNG must equal its prior bare-Canvas render.

Temporary `rustc` harnesses compiled the actual export crate and native backend sources against read-only integration archives. They passed 85 export unit tests, including all five new tests, and ten integration tests covering File contours, shader clock and Play/motion parity. Seven opt-in MP4 evidence collectors were ignored. The five existing native Effect raster cases and the opt-in Ganesh case on Apple M5 Pro also passed. No Cargo build, packaged preview, or desktop GUI session ran here.

## Integration and saved-file replay

The integration worktree repeated the same filters with Cargo on its fixed
target after `a167c5346`. All 85 export unit tests, ten export integration
tests, five native Effect raster tests and one Apple M5 Pro offscreen Ganesh
test passed. The desktop executable also built successfully.

Its managed loopback entry opened the same [authored `.pen` and sibling
sources](pen-effect-web/authored-cut/reference.pen) used by both editors.
The real raster download route returned PNG for the whole page and the
isolated receiver at 1× and 2×. At 1×, the page was 420 × 280 and the
selected node was 82 × 44, including the 18-unit overflow. The inner and
outer magenta samples were both 255/51/191/255 in all four files. An empty
point kept the background on the page and was transparent in the isolated
node. The source bytes, document and version did not change. This verifies
native still rendering and that file-bound route, not the macOS save sheet.

```sh
node docs/testing/pen-effect-web/authored-cut/replay-still.mjs \
  target/web-package-build target/debug/openpencil-desktop \
  target/pen-alignment-workspace/authored-still
```

[Decoded probes and hashes](pen-effect-web/authored-cut/still-receipt.json)
· [2× whole-page PNG](pen-effect-web/authored-cut/still-page-2x.png)
· [2× selected-node PNG](pen-effect-web/authored-cut/still-receiver-2x.png)
