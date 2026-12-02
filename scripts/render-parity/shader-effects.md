# Shader texture effects

Open `crates/op-render-export/tests/fixtures/pen-dev-shader-effects.op` to try the effect stack. Select the frame named **ASCII then Dispersion** in Layers. In **Effects** you can add ASCII, chromatic dispersion, or backdrop glass. Use the chevrons to move a shader, the eye to disable it, and × to remove it. Each edit is undoable. Inside the frame, the text and SVG path stay independently editable. Drag the text or SVG behind the glass from a point outside the card and watch the image inside the card update.

## Stored form and sampling

`effects` on a node is a JSON array. A shader entry has `type: "shader"`, optional `visible: false`, and either a built-in `preset` (`ascii`, `dispersion`, or `glass`) or a SkSL `sksl` string. Both shader fills and shader effects accept named `uniforms` for scalar, vector, color, or texture values. Declare each input as `uniform shader name;` in SkSL and sample it with `name.eval(p)`. For example, `"uniforms": {"tex": {"source":"object"}}` binds `tex`. Bindings are resolved by name in source declaration order, not JSON key order.

| Source | Pixels read |
| --- | --- |
| `previousFill` | For shader fills only. Lower fills on this node, composited back-to-front, with no stroke, children, or unrelated scene pixels. |
| `object` | For effects only. The node and its visible descendants, including child clips and masks. After the first stage, this reads the previous stage's result. |
| `backdrop` | Pixels already drawn into the enclosing scene/composite scope immediately before the node or fill stack. A normal frame inherits its scope. Opacity/blend layers and masked runs isolate their contents. Even an otherwise opaque Alpha path mask isolates a run if it contains a backdrop reader. Later siblings, editor grid, selection, caret, and other editor chrome never enter the sampled scene. |
| `image` | The existing image cache. An embedded `data:image/...` works on both backends and in export. Relative URLs use the existing document/folder grant when available, with a content-keyed binding in the paint scene only. A desktop HTTP(S) source follows its existing image loader. The shader renderer does not resolve paths on its own or add a browser image fetcher. |

- `main(float2 p)` and child `.eval(p)` use top-left document pixels, positive X right and Y down. A fill is anchored to its shape bounds. An effect uses the unculled pre-transform visual AABB, including qualifying ordinary effect outsets. An image maps its entire dimensions into that box. Source and backdrop are sampled with the same active transform, including rotation, flips, export scale, and DPR. Outside the texture is transparent. DPR changes raster resolution, not the shader's coordinate units.
- Reserved float uniforms are `float2 size` or `float2 resolution` (document units), `float zoom` (viewport zoom, 1 for export with scale in the canvas matrix) and `float time` (seconds, from the live clock, timeline, or sampled export time, 0 for still export). Child samples and shader output are premultiplied RGBA. An effect replaces the intermediate, and node opacity/blend applies once on the final composite. A shader fill uses its authored opacity/blend in the fill stack.
- Ancestor output clips still apply. Shape clips constrain fills and backdrop effects. A container's `clipContent` clips descendants before object sampling. Effect stages run before the node is composed into the parent or used as a pixel-mask source. Object stages may draw in the node's visual AABB, including transparent portions of that AABB.
- If an enabled shader is present, all supported effects execute in array order. A layer blur filters the preceding stage, a backdrop blur adds filtered backdrop below it, an outer shadow uses its alpha, and an SVG-path inner shadow retains the existing geometry semantics. Without an enabled shader the document keeps the previous ordinary-effect renderer and file format.
- An invalid program, missing child texture, or unsupported child binding leaves an effect stage unchanged. Textured fills use the existing solid fallback. An unavailable or empty capture falls back to legacy drawing. Compatible surfaces are bounded to the active device clip and capped at 16,777,216 pixels each. The render path snapshots within the same Skia/CanvasKit context and performs no CPU readback to build textures.

## Export and checks

PNG export uses the shared painter and preserves stage order. For a backdrop effect that depends on siblings, export the page or an enclosing frame. A selected-node export contains only that subtree and does not pull in external siblings. The SVG serializer reports an explicit error on these effects or texture fills. `.pen` WebGL GLSL translation is outside this SkSL implementation.

- Native layout, edit/undo, canonical save/reopen, masks and PNG: `cargo test --locked -p op-render-export shader_effects`.
- Shipped CanvasKit WASM, bridge captures, clips, DPR, failures and pixel order: `node --test crates/op-host-web/tests/op_ck_texture_pipeline.test.mjs`.
- For the mounted WebGL editor test, build `op-host-web` for `wasm32-unknown-unknown` with `--no-default-features --features canvaskit`, generate a matching `wasm-bindgen --target web` package in `/pkg`, and serve `scripts/render-parity/shader-effects.html` with that package, the CanvasKit assets at `/canvaskit`, and the fixture at `/fixture.op`. Give the viewport at least 1280 CSS px width. `document.documentElement.dataset.fx` is `ok` after the order, image probes and pointer-drag checks pass.

See [mask and export parity](mask-export.md) for the mask coverage contract and the browser/daemon PNG and MP4 comparison.

See [scoped project textures](project-texture-proof.md) for local resource authorization, Web GPU and native pixel probes, and the save/reopen check.
