# R197 · Native Pen Effect import with original GLSL

The former compatibility loader dropped a Pen shader from its ordered effects.
It now keeps the row, source reference and typed authored uniforms. For an
explicit local file open, a supported relative shader under the document's folder
can be read and embedded by the next canonical Save. The original document is
not written on open. A missing or unresolved source stays in the effect stack
without replacing the paint. Online document restore does not read adjacent
shader programs. [Pen file format](https://docs.pen.dev/for-developers/the-pen-format).

The imported WebGL 1 fragment is adapted to the existing SkSL runtime, keeping
the real source separate from generated render code. The tested adapter handles
number, bool, vector, and annotated color inputs, named texture reads,
fragment coordinates and annotated resolution and time. Native Skia and
CanvasKit compile and paint the derived program. It is not a new renderer or
a general-purpose GLSL preprocessor. Unsupported directives or GLSL features
are not counted as passing. Shader Fill import, remote URL resolution, the
source picker, and pixel parity with Pen under all GPU conditions are not
established by this replay.

## Real editor and file checks

A synthetic file referenced the original public ASCII Echo program and a
separate locally authored fragment. The latter reads a composed object's
red channel, makes output green depend on the bottom-origin fragment Y, and
uses a true boolean and integer to produce blue. A third effect referenced
a nonexistent path deliberately.

| Test lane | Probe top and bottom RGB | ASCII Echo animated / exterior samples |
| --- | --- | --- |
| Chrome and CanvasKit at 1298 × 900 | `204,222,178` / `51,58,178` | 5,237 / 0 |
| Chrome and CanvasKit at 820 × 760 | `204,222,178` / `51,58,178` | 5,195 / 0 |
| Cold Web open without GLSL sidecars | `204,222,178` / `51,58,178` | 5,130 / 0 |
| Native Skia still from the original .pen | `204,222,178` / `51,58,178` | Static snapshot |

The unresolved violet layer remained `157,76,187` in all four lanes. The exact
source hashes and authored values were present before save. Actual File → Save
returned HTTP 200. A new daemon plus Chrome profile opened the saved bytes
without either original GLSL file. The two programs rendered again, with no
external request delivered. The original program bytes are not included in
this repository.

Core, shared UI, native services and loader test suites passed. The existing
service test for scripted variants overflows a default test thread stack in a
pre-change binary as well, so the grouped run used the repository's documented
8 MiB stack setting. The expanded production Web package measured 6,286,044 gzip
bytes, under the original 6 MiB gate, with no `env.*` import.

[Wide Web screenshot](web-wide.png) · [Cold Web screenshot](web-cold.png) ·
[Native Skia](native.png) · [Pixel and Save receipt](receipt.json) ·
[Pen reference interactions](../r196-pen-shader-card/README.md).

```sh
source_dir=target/pen-alignment-workspace/r197-source
mkdir -p "$source_dir"
curl -fS 'https://app.pen.dev/goodies/shader-library/assets/ascii-echo.glsl' \
  -o "$source_dir/ascii-echo.glsl"
node docs/testing/r197-pen-glsl/replay.mjs \
  target/pen-alignment-workspace/r197-render-release \
  "$source_dir/ascii-echo.glsl" target/web-package-build \
  target/debug/op-host-web-server target/debug/openpencil-desktop
```
