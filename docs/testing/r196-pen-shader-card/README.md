# R196 · Pen Shader Effect card

This is the actual signed-out Pen editor in disposable Chrome, dark theme,
100% canvas zoom and DPR 2. Two window sizes had the same empty card width and
height. The drawer contained a real shader path or URL field, a 24 × 24 file
chooser, two columns of three suggestions, a Shaders link to Goodies, and an
informational agent tip. Suggestions changed across anonymous sessions.

| State | 1298 × 900 | 820 × 760 |
| --- | --- | --- |
| Empty card `[x, y, width, height]` in CSS px | `[801, 471.5, 264, 418.75]` | `[323, 331.5, 264, 418.75]` |
| Changed samples from creating an empty effect | 0 inside and outside | 0 inside and outside |
| Populated ASCII Echo card | `[801, 148, 264, 742]` | Not captured |

The trusted Effects + menu added a single empty Shader effect and opened the
card immediately. Picking the inline ASCII Echo alternate palette replaced the
active row, left the card open, and changed every one of 25,584 interior points.
None of 1,152 nearby exterior points changed. Later frames differed at 475
interior points and zero exterior points. One Undo kept the empty card open
and restored the exact original pixels.

The Gallery action opened Goodies on Shaders. Hovering the ASCII Echo shader-only
tile exposed four actions. Apply Shader Effect closed Goodies, replaced the same
row and reopened the populated card. There was no appended second row. The
before/after counts and one-step Undo matched the inline sample. The separate
poster resource is not evidence that the actual shader rendered.

The sample and Gallery use the same real fragment source and different ink
overrides. A clipboard read of the new synthetic layer recorded the local
`shaders/ascii-echo.glsl` URI and the typed overrides. Entering Rows 34 stored
that number and left the source and other uniforms unchanged. Undo restored
68.08 while the populated card stayed open. Object added the
`pencil:object` override to the sampler and one Undo returned to the default
Background. The wide card listed Rows, Key, Gain, Shimmer, Stars, Echo, Speed,
Ink, Paper, Use paper colour and Source colour.

Missing relative and restricted HTTPS references were retained but did not
paint. The chooser exposed a real single-file input. The run opened and
cancelled it without selecting a program. Deliberate offline samples produced
an import failure and left the canvas unchanged. These checks do not establish
arbitrary remote imports, actual chooser file upload, or disk save/reopen in Pen.
[Pen drawing and editing](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies).

[Wide empty card](wide-empty.png) · [Compact empty card](compact-empty.png) ·
[Inline sample](wide-sample.png) · [Gallery actions](wide-gallery.png) ·
[Populated card](wide-gallery-applied.png) · [Undo](wide-gallery-undo.png) ·
[Rows edit](wide-rows-34.png) · [Compact receipt](reference.json).

```sh
base=docs/testing/r196-pen-shader-card
out=target/pen-alignment-workspace/r196-pen-comparison
node "$base/replay.mjs" "$PWD" "$out/wide" wide reviewed-static "$base/verified-assets.json"
node "$base/replay.mjs" "$PWD" "$out/compact" compact offline
node "$base/replay.mjs" "$PWD" "$out/fields" wide reviewed-static "$base/verified-assets.json" gallery-fields
```

The browser gate only admitted public boot and individually verified static
GETs. It did not operate a signed-in document, account controls, or provider
requests. The actual GLSL bytes are not redistributed in this repository.
