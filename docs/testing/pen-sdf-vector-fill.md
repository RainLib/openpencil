# Pen SDF geometry fill handoff

This shared UI patch follows integrated R232 `1c8c4c8db` and R236 `7527e2184`.
R232 supplies generated child kinds and ordering, R236 supplies the domain
and field binding, and R224 supplies the kernels. This patch does not change
either host, the compiler, the document loader, or Gallery capability.

## Producer interface

`op_editor_ui::widgets::pen_sdf_fill::FillSdfPlan::for_vector(node, camera_dpr)`
plans the node's own vector fill. `for_text(node, layout, camera_dpr)` takes
the actual `TextEditLayout` from the receiving text painter. The caller
supplies camera DPR from the active host, not a zoom-adjusted density or the
DPI of a temporary destination. Do not pass camera placement, the current
canvas CTM, the ancestor clip, or the existing texture capture as geometry.

- `domain()` uses the resolved node size for both `@resolution` and the full
  fill output, at local origin `[0, 0]` in Y-down coordinates. No shape is
  retiled when its output is partially on-screen. `binding()` contains the
  1024-side-capped field tile, realized `textureSize`, and image-to-fragment
  transform. Bind in R232 `SceneShader::child_slots()` order. The compiler
  still owns the only GLSL Y flip.
- `analytic()` returns `(Geometry, AnalyticField)` for a valid unclipped
  rect, uniform circular round-rect, or full oval. Pass the geometry to
  Native `PenSdfInput::Analytic` and the prepared `uniforms()` to CanvasKit.
  The field uses the authored radius even when the ordinary paint at the
  current zoom takes its subpixel corner shortcut. An oversized radius or
  ill-conditioned oval takes the coverage route, not a rectangle proxy.
- For coverage, allocate `binding().tile().pixels()` on a detached,
  compatible alpha-bearing target, clear it to transparent and install
  `coverage_to_pixels()`. This is the exact realized per-axis `tile / L`
  transform with zero translation. `paint_coverage(&mut dyn RenderBackend)`
  issues only opaque AA shape or glyph commands through the actual Skia or
  CanvasKit painter on that target. The alpha kernel uses the tile's original
  capped uniform density for distance gain. Do not resample the visible
  color buffer and do not apply source or node opacity to the mask.
- An intrinsic local clip can be supplied with `with_local_clip`, which
  disables analytics and scopes the exact clip around replay. Shape replay
  itself emits the AA edge once. SVG retains its fitting and fill rule,
  including compound-path holes. Ellipse arcs and annuli, regular polygons
  and editable outlines reuse existing canvas geometry/tessellation. For
  even-odd editable outlines, the AA recipe uses a closed SVG contour fitted
  to its own bounds, preserving its offset relative to the node. The current
  ordinary editable-path output still uses the winding polygon clip, so a
  generated draw for a self-intersecting even-odd outline must use the same
  contour for its output clip via `fitted_svg()`. No arbitrary difference-clip
  method is added to `Painter`. A hole may be expressed with an even-odd
  compound path using the existing clip API.
- Text replays the actual styled glyph slices and decorations without run
  ink, selection, or caret. Explicit-color glyphs still supply geometry.
  The existing display mask and explicit ink overrides remain unchanged.
  Use the layout branch at `paint_text_parts` before the output glyph mask.
  Line/stroke-only nodes, widgets and unsupported scene kinds return no
  descriptor rather than guessing an AABB.

## Remaining host wiring

The shared fill stack skips an unbound generated stage as a whole. Lower
paints and their blend order are preserved. There is no raw SkSL fallback,
paired bitmap, or color/backdrop capture request from the skipped stage.
The legacy untextured draw rejects it too. An otherwise empty generated-only
text stack takes the ordinary glyph fallback.

Connect the plan in the generated branch of the shared fill stack once the
hosts can bind it. The R236 CanvasKit `capturePenContent` request already
accepts this plan's explicit scale/translation and detached replay callback.
Native can reuse R236's compatible allocation and callback with this plan's
explicit transform. Its existing `ContentCapture` constructor is the uniform
pre-effect path and must not substitute for this tile map. Use a detached
real painter that can issue exact AA clip, shape and glyph commands. The
opaque field image belongs to the active renderer context. If cached, key it
by shape/layout and applicable clip generation plus tile scale, without
world placement, receiving shader time, or ordinary source color.

Use any ordinary PreviousFill/Backdrop capture only for those independent
bindings, never as the field's alpha. Decline a stage atomically if the
field, another child, or the compatible surface is unavailable. Output
clip, glyph mask, blend and outer opacity still belong to the compositor.
Both real producers and complete ordered binding are needed before gating
changes. This patch does not claim editor pixel parity for compound paths,
glyphs, fractional coverage or host context loss.

## Verification

The added Rust fixtures record real Painter command selection for bounds,
corner fallbacks, clip order, arcs/polygons, even-odd paths and local glyph
coverage. They also check 1×/2× sizing and that generated-only and mixed
fill stacks neither capture color nor enter the childless draw. Rustfmt and
Git diff checks passed. The existing R224 CanvasKit raster witness passed
offline on Node 26.13.0, with zero error on the measured 1×/2× analytic rect
samples and an SDF distance of −3.171875 in the cutout. This was a kernel
check, separate from these unrun Rust fixtures. No Cargo builds, host
launches, or previews were run in this worktree.

The coordinator imported this patch and ran the targeted `op-editor-ui`
`pen_sdf`, `canvas_viewport_fill_layers`, and `canvas_viewport_text::tests`
suites. They passed 15, 3 and 20 tests respectively. No production painter
dispatch or runtime-fidelity gate was enabled. These changes are newer than
the R234 staged package and were not part of that browser replay.
