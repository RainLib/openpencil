# R232 — Pen SDF paint-only scene projection

R232 builds on R229 (`415076372`), R223 (`e830217d1`) and the pinned R222
reference (`6017de633`). The jian-scene change is based on the existing
`vendor/jian` pin `0e45dcba0f1edcfed3d81c1103e2daf74c31ef66`. The companion
jian commit `1deee78ca61fc2d7d727053f0f0d55f91abac20a` is available locally
on `r232-pen-sdf-scene` in this child worktree's submodule. Import that
commit with the OpenPencil gitlink. The R224 kernels and R225 CanvasKit
materializer are separate producer work, not dependencies of this projection.

## How to attach a producer

`op_pen_loader::payload::ShaderPayload::from_pen_shader` takes the resolved
Pen source, its sparse authored values and `PenShaderStage::{Fill, Effect}`.
It uses R229 `child_slots()` rather than the editable parameter list to
assemble the full declared child order. It still calls
`reject_generated_overrides` for the authored name, emitted name and extent
uniform. It neither fetches the source URL nor mutates the authored program.

`ShaderPayload::to_scene(paint_opacity, logical_size)` uses the stock loader's
scene conversion. It preserves SkSL and resolved uniforms, writes
the logical `size` where declared and folds in paint opacity. Iterate
`SceneShader::child_slots()` (not `SceneShader.textures`) for the complete
native and CanvasKit binding order. `SceneShader.textures` is the ordinary
source view for image and backdrop discovery. The generated slot carries
its emitted name and its producer kind, never an asset URL or image-cache ID.
Generated-only shaders still have children according to `has_children()`.

Ordinary payload JSON remains `[slot, {"source": ...}]`. The two new
variants in the resolved paint DTO are `[slot, "geometry_sdf"]` and
`[slot, "subtree_sdf"]`, distinct from schema texture values. The canonical
document still stores just the original source reference, resolved GLSL if
available, and its sparse authored uniforms. No schema type changes. Raw
SkSL children, bitmap IDs and the 1×1 clear default for an **ordinary**
unbound Pen image sampler are unchanged.

## Field contract when wiring the backends

- `GeometrySdf` takes the fill's actual vector geometry, including the path
  fill rule and applicable geometry clip. Ink, PreviousFill and descendant
  alpha do not enter this producer. Use R224 analytics for an eligible
  unclipped rect, uniform round-rect or oval, and full-crop, antialiased
  vector coverage for the general route.
- `SubtreeSdf` takes the target's composited alpha at the pre-shader cut, with
  its actual descendants, strokes, fill and internal clips, but without the
  root's final composition opacity or the parent backdrop. Keep the ordinary
  Object and Backdrop bindings separate. Pin the Pen-specific stage cut to
  R222 evidence rather than treating all `.op` ordered-effect behavior as
  identical to Pen. Paint the effect over the visual rect and apply the
  outer node opacity afterwards.
- Use a bounded full field in node-local coordinates before viewport clipping.
  For logical rect `L`, visual rect `V`, their origin delta `D = V.min − L.min`
  and tile size `T`, map the receiving shader's top-down local point `p` to
  the image at `(p − D) * T / V.size`. The translator already flips GL sampler Y
  to top-down `p`. Keep the receiving shader's `size` and fragment origin
  logical even for an outset effect. Reflect the existing R223
  `texture_extent_uniform` name and bind `round(T * L.size / V.size)` for
  the generated child, not the clipped destination extent. For a fill
  `V = L` and `D = 0`.
- Request camera pixel ratio for a fill. For an effect first capture the full
  visual rect with the R222 2048-side capture limit, then request field scale
  `capture.width / V.width`. Cap either field scale at `1024 / max(V.size)`
  and ceil the two tile dimensions. The analytic path uses exact
  `V.size / T` for texel centers after rounding. See the R222 offset witness.
- Bind clamp/linear/no-mip `RGBA_F16` data with `R` positive inside in local
  units, `G` and `B` the X-right and Y-up derivatives per field texel, and
  `A = 1`. The general route uses interpolated 0.5-alpha edges, signed
  distance, a radius-9 Gaussian (`σ = 3` texels) and Scharr as in R224.
  No coverage alpha or sRGB transfer. Tie field ownership to
  geometry/generation plus scale or pre-effect capture identity, and release
  on invalidation or context loss.

Neither producer is connected here. Default document, authoring and Gallery
gates stay in place. The shared texture binder rejects a generated child
before calling either host, so it cannot shift later children or substitute a
fake image. A producer-aware caller must also route generated-only fills
through the texture path, not the stock authored-only dispatch. On an
unavailable or failed producer, keep the prior paint and skip that shader
without early node-opacity application.

## Verification

Added Rust unit coverage for mixed Object/SDF/Backdrop/bitmap projection,
ordinary wire compatibility, unchanged sparse authored source, both R223
extent declarations, paint opacity and logical size, generated-only fill
selection, sparse override rejection, and unavailable-stage ordering and
binding. Ran `rustfmt --check` and `git diff --check` for the changed sources
in both repositories. No Cargo, host, preview, capture or pixel tests were run
in this lane.

The coordinator imported the exact local jian gitlink and passed 11 combined
loader and shared painter tests (`pen_glsl_payload`, `shader_effects`, and
`texture_paint`). The detached target and native binding primitives have a
separate [R236 pixel witness](r236-pen-local-capture/README.md). The actual
editor producer dispatch and authoring gates are still unchanged by R232.
