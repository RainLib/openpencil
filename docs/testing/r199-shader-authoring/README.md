# R198–R201 · Edit a GLSL effect in the Inspector

The Effects menu creates an empty Shader on the selected layer and
immediately opens that row. Picking a fragment file, entering a project
path or using the tested inline and Gallery samples changes only that
Shader. The drop shadow above it and another layer in the witness remain
unchanged. File and sample results must still belong to that row when
the asynchronous read and real compiler finish.

The populated card reflects typed GLSL declarations in source order. It
keeps the source reference separate from the parameter overrides. Text
fields edit scalars, integers, vectors and colors. The boolean has a real
switch, and a sampler switches between Image, Background and Object.
System time and resolution do not appear as editable values.

## Comparison with the signed-out Pen editor

This table records the R201 release. R202 subsequently matched the empty
and full loaded anchors at both widths, including the compact top-bar and
composer overlaps. [New replay](../r202-shader-interaction/README.md).

| CSS viewport and state | Pen R196 card `[x, y, w, h]` | OpenPencil card `[x, y, w, h]` |
| --- | --- | --- |
| 1298 × 900, empty | `[801, 471.5, 264, 418.75]` | `[801, 420.25, 264, 418.75]` |
| 820 × 760, empty | `[323, 331.5, 264, 418.75]` | `[323, 280.25, 264, 418.75]` |
| 1298 × 900, populated with ASCII Echo | `[801, 148, 264, 742]` | `[801, 97, 264, 742]` |
| 820 × 760, populated with ASCII Echo | Not captured | `[323, 60, 264, 639]`, scrollable |

Widths, empty card heights, and the full loaded card height agree for
the measured states. The folded OpenPencil workspace reserves room for
the pinned composer, so this replay's card is higher. It does not
establish pixel-identical placement. The [Pen witness](../r196-pen-shader-card/README.md)
also shows the source-locate and texture controls that still differ.

## Real browser verification

- At both widths, the browser's file chooser selected a real `.glsl`.
  The CanvasKit pixel changed from `[204,54,104]` to `[38,184,107]`.
  Clearing the chooser or selecting a fragment rejected by the actual
  compiler did not replace the working program. A single Undo returned to
  the empty Shader and the original pixel.
- A typed `./linked.frag` loaded the adjacent project file. Editing its
  reflected Gain through the real input changed `[61,115,212]` to
  `[140,115,212]`. A single Undo restored the exact pixel and kept the
  linked GLSL source. Local route tests cover adjacent-only authorization
  and the online route's rejection of server-local reads.
- The inline sample and the targeted Gallery both fetched the original
  ASCII Echo program. They set different ink overrides and reused the
  existing Shader row. Inline Undo kept the card open. Redo restored the
  matching program and closed its card like the measured Pen path.
- Entering Rows `42.75` and choosing Object each wrote one editable
  override. One Undo for each restored the prior value without changing
  the source, ink, drop shadow or other layer. Browser semantic names
  and field values were checked separately.
- File → Save returned HTTP 200. In a new daemon and Chrome profile with
  no GLSL sidecar, the same file reopened with the exact original program
  embedded and painted `[0,74,37]`. There was no shader-source network
  delivery on cold reopen.
- The same saved `.op` rasterized in desktop Skia with networking denied.
  It reopened the embedded original and sampled the same `[0,74,37]` paper.
  This is an actual desktop render, not a native-window interaction test.

The stable localhost preview serves the exact replayed Wasm. Its release
gzip is 6,285,894 bytes under the unchanged 6,291,456-byte gate, with no
`env.*` imports. Existing preview files and ports were left alone.
[Open the independent preview](http://127.0.0.1:4334/?locale=zh-CN) ·
[Bundle and locale checks](../r200-web-wasm-headroom.md).

Two inline variants are working. Four other suggestions are explicitly
unavailable. Full Gallery content and hover actions, source-locate,
number dragging, the color popover, and the texture file picker or preview
remain separate. Local texture references can be typed. Remote loads are
limited to browser-resolvable HTTPS with CORS or the known public sample on
desktop. Arbitrary GLSL and the native OS picker are not covered by this
replay.

[Empty wide](1298-empty.png) · [Loaded wide](1298-gallery-applied.png) ·
[Rows edit, compact](820-rows-42-75.png) · [Cold open](820-cold-open.png) ·
[Desktop Skia](native.png) · [Machine-readable receipt](receipt.json).

```sh
node docs/testing/r199-shader-authoring/replay.mjs \
  target/pen-alignment-workspace/r201-authoring-release \
  target/web-package-build target/debug/op-host-web-server \
  --parameters target/debug/openpencil-desktop
```

The replay uses generated test documents and fetches only the verified
public sample on demand. The original fragment bytes are not stored in
this repository.
