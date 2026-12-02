# R128–R132 · Goodies, working canvas and browser release integration

The integrated browser release passed the unchanged limit at **6,136,841**
gzip bytes with **zero `env.*` imports**. It leaves 154,615 bytes of headroom
under 6,291,456. The earlier R126 + R127 combination was 6,308,242 bytes.
This release includes R128 and R130 as well as R132's on-demand Styles asset.
It uses the same fixed Cargo `target` and the original server binary name.
[Compact machine receipts](receipts.json)

## What now works in the Chrome editor

| Scenario | Verified result |
| --- | --- |
| Goodies → Shader, two visible shapes, a hidden shape, and visible + hidden | The chosen Shader becomes the frontmost fill on every supported target. Existing fill order and hidden state are preserved. The selected set stays intact and one Undo restores the whole document. |
| Shader with mixed selections | Rectangle + Group only updates the rectangle. Group-only, locked, mixed locked and mixed text lanes leave the file and selection unchanged. Text shader paint is not implemented. |
| Open a Shader tile with no selection | The 512 × 288 editable animation inserts at the existing working-canvas centre instead of using geometry from the Inspector that selection opens. At 1298 × 1029 and 562 × 720, normal and reduced-motion lanes verified actual moving pixels, the real File → Save returning HTTP 200, a cold browser and daemon reopen, and one Undo in the original session. |
| Narrow right Inspector | At 562 and 760 CSS px with the sidebar open, the Inspector stays hidden after both selection and Shader insertion. Close the sidebar to get the header. The trailing disclosure opens the full Inspector by pointer and keyboard without rewriting the art. At 767/768 a wide-start window hides/restores the Inspector correctly. An unsubmitted Inspector text draft is discarded when its field disappears. |
| Linear gradient and dock | At 1100 and 760 the gradient replay exercised the actual Path paint, Tab, nested Escape, a held stop drag and scoped Undo. At 760 it first used the real Inspector disclosure. The R94 bottom dock retained its four-line draft, focus, placement and Run Settings at both widths. |
| Styles, first use and retry | The editor's Home, Templates and default Goodies do not request the archive. The first Styles opening takes one same-origin GET, and the returned bytes match **all 63** guide files. A separate browser held the request, imported a local style, returned 503, and did not retry until the user reopened Styles. One retry returned 200, showing both the local guide and the built-ins. |

The established single-target Shader card, parameter and keyboard replay
passed. R8 menu height was 454 CSS px at both widths. R126 Layers Add Flex
and R118 narrow/dark floating model menu also passed. Across the seven Rust
filters, **575 test executions passed**, including the shared editor and both
hosts. The generated read-only Web SDK independently mounted all four CanvasKit
bridge modules and painted 4,968 sampled rectangle pixels without requiring
the new archive. There was no native OS-window visual test or Docker deploy.

## What is deliberately not marked as matched

| Width | Pen shader badge centre | OpenPencil authored projection | Interpretation |
| --- | ---: | ---: | --- |
| 562 | x500 | x488 | On this sample the left dock ends at x386 in Pen and x362 in OpenPencil. Half the 24 px rail difference remains. |
| 760 | x599 | x599 | Same horizontal placement. The preset contents are different. |

The structural Inspector and placement parity does not make the Shader
image, badge style, icon set or complete top bar identical. Pen's sample
here is **ASCII Echo**, whereas the local example uses **Iridescent Glass**.
Complete presets, text shaders, full color picker and on-canvas gradient
handles are separate gaps. R133 recorded the reference format menu and
eyedropper without claiming that those controls have shipped.
[Pen at 562](pen-562-selected.png) · [OpenPencil at 562](openpencil-562-selected.png) ·
[Inspector disclosure at 760](openpencil-760-inspector.png) ·
[Gradient editor at 760](openpencil-760-gradient.png) ·
[Styles recovery](styles-recovered.png) · [R133 reference](../r133-stop-color-picker/README.md)

## Review on this machine

The local preview at **4317** uses a separate copied demo file and package.
A fresh Chrome profile verified the served Wasm hash and actual animation
without saving to the preview file. The previous previews were not replaced.
[Open the verified preview in Chrome](http://127.0.0.1:4317/) ·
[Saved 512 × 288 editable example](shader-example.op)

## Reproduce

Run from the integration worktree with a built `target/release/op-host-web-server`.
The test daemons use isolated loopback ports and copied documents.

```sh
OUT=target/pen-alignment-r128-r130
PKG=target/web-package-build
SERVER=target/release/op-host-web-server
export PYTHONDONTWRITEBYTECODE=1
export OPENPENCIL_REPLAY_DAEMON="$PWD/$SERVER"
python3 docs/testing/responsive_inspector_replay.py --out "$OUT/responsive" --bundle "$PKG" --daemon "$SERVER"
python3 docs/testing/goodies_shader_selection_replay.py --out "$OUT/selection" --bundle "$PKG" --daemon "$SERVER"
python3 docs/testing/goodies_shader_example_replay.py --expect-responsive-inspector \
  --out "$OUT/example-normal" --bundle "$PKG" --daemon "$SERVER"
python3 docs/testing/goodies_shader_example_replay.py --expect-responsive-inspector --reduce \
  --out "$OUT/example-reduced" --bundle "$PKG" --daemon "$SERVER"
OPENPENCIL_R131_ISOLATED=1 node docs/testing/r127-primary-gradient-inspector/replay.mjs "$OUT/gradient" "$PKG" "$SERVER"
node docs/testing/r132-style-catalogue/replay.mjs "$OUT/styles" "$PKG" "$SERVER"
node docs/testing/r94-bottom-dock/replay.mjs "$PKG" "$OUT/dock"
```
