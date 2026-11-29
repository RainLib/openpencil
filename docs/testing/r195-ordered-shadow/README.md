# Ordered Shader and outer-shadow blending

An outer shadow after a Shader was previously drawn as Normal. The ordinary
shadow drawing path retained the explicit mode. A pair of rendered rectangles
tests this difference directly. One has an actual Shader that recolors its
source before the offset shadow. The comparison rectangle uses the same final
fill, two background colors, shadow parameters, and ordinary drawing path.

The ordered stage now retains the mode and snapshots the owning parent at the
drawing position. The shader evaluates the blur mask and the requested Skia
blender against that parent, then emits a premultiplied stage source. It does
not place a copy of the parent in the stage texture, which would cause later
filters to move that image. Tests against direct rendering include
semitransparent coverage at both 1× and 2×, standard blend modes, and additive
alpha. Shadow Linear Burn keeps the Multiply behavior measured in the separate
Pen reference. Linear Dodge uses the additive blend.

## Packaged replays

Each cell is the largest difference of any RGB channel in the corresponding
pair of samples, on a 0–255 scale. The 2× fixture verifies six locations per
mode, including recolored source, two backgrounds, the gap, and two untouched
regions. The identical fixture ran in actual Chrome with the served CanvasKit
bundle at both window sizes and in the native Skia renderer.

| Renderer and version | Multiply | Screen | Linear Dodge |
| --- | ---: | ---: | ---: |
| Previous Web build, both widths | 75 | 76 | 120 |
| Updated Web, 1298 × 900 | 1 | 1 | 0 |
| Updated Web, 820 × 760 | 1 | 1 | 0 |
| Updated desktop Skia snapshot | 1 | 1 | 0 |

These are ordered-versus-direct measurements against the ordinary shadow
path, not a comparison of arbitrary Pen Shader programs. Shader authoring,
the complete preset catalog, structured exports of mixed stacks, and native
mouse interaction are separate checks.

[Old Web output](web-control.png) · [Updated Web output](web-candidate.png) · [Native Skia snapshot](native-candidate.png).

[Candidate receipt](render-release.json) · [Old Web control receipt](render-control.json) ·
[Pen measurements for ordinary shadows](../r178-inner-shadow/README.md#linear-blend-modes-on-actual-shadows).

```sh
node docs/testing/r195-ordered-shadow/replay.mjs \
  target/pen-alignment-workspace/r195-ordered-release \
  target/web-package-build target/debug/op-host-web-server \
  target/debug/openpencil-desktop
```
