# R229 compiler-only Pen SDF slots

This change is based directly on R223 commit `e830217d1`. It lowers an
automatic `sampler2D` annotated with `@sdf` to a named SkSL child without
adding a document texture, an editable parameter, or an authored URL.
It does not enable SDF in either renderer.

## Compiler and runtime boundary

- `Program::child_slots()` is the complete binding order for SkSL children,
  with authored names, emitted names and `ChildKind`. Ordinary
  `ChildKind::Texture` also retains its editable parameter and contextual
  default. `ChildKind::GeneratedSdf` appears only in the ordered child list
  and `Program::generated_slots()`.
- `ChildSlot::extent_uniform` is present for a base-level `textureSize`
  query. Both generated and ordinary samplers use the unchanged R223
  integer lowering and extent marker. This does not implement the future
  SDF binding's virtual size or crop transform.
- The attached annotation accepts bare `@sdf` or `@sdf()`, with an optional
  label that does not create an editable control. It requires `sampler2D`
  and rejects arguments, duplicates, defaults, mipmapping, range and color
  decoration, and conflicts with another binding on the **same** uniform.
  An independent `@content` or `@backdrop` sampler in the same program
  remains valid. The R222 renderer's generated branch does not read sparse
  overrides, so OpenPencil explicitly rejects any key for that generated
  child, including the private SkSL slot and its extent. It also refuses
  ambiguous same-uniform tags instead of relying on parser precedence.
  [Pinned Pen evidence](pen-sdf-reference-r222.md)
- `Program::validate_runtime_inputs()` deliberately refuses generated
  children after checking sparse overrides. Source authoring and all
  catalogue application/example actions take this gate before host validation.
  Both effect and embedded Pen fill projection take it before creating a
  payload. Generated GLSL in an existing effect does not expose authoring
  controls. Project image discovery skips keys reserved for generated
  bindings while retaining independently authored texture references.
  Existing fallback for ordinary unbound image samplers is unchanged.

When the real geometry-only fill and alpha/subtree effect producers are
wired, use `child_slots()` to bind all of them in order and supply extents
from the generated resource. Keep `reject_generated_overrides()` when
replacing the temporary runtime gate. Shader lowering or host compilation
alone must not count as support for applying, loading or painting an SDF.

## Verification boundary

Added targeted tests for declaration order, automatic versus ordinary
slots, base-level texture extents, malformed/conflicting directives and
override rejection. Boundary tests exercise file authoring, catalogue
fill/effect/example requests, loader projection and project image
discovery. Only source-format and diff checks were run in this worktree.
The coordinator owns Rust builds, corpus compilation and later pixel
verification. This commit does not modify the schema, host renderers or
preview state.

## Integrated corpus result

Reused the same captured 102 original GLSL programs, 75 example files and
375 cards from the R223 audit. All 102 now compile in native Skia and in
the vendored CanvasKit runtime, up from 57. The previous 57 produce
byte-identical translated SkSL. The 45 new programs use generated
distance fields, including Wireframe Measure, Chrome Studio and Liquid Ramp.
The identical 1,125 catalogue authoring attempts still permit **178/375**
Fill or Effect cards and **150/375** editable examples because generated
texture projection remains gated. Compile success is not render support.
[Corpus receipt](r229-sdf-corpus.json).

The integration also passed 25 targeted Rust tests across lowering, source
safety, catalogue actions, image discovery and loader projection, and five
existing Node tests across texture and runtime-effect binding.
