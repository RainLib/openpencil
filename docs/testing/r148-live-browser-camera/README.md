# R148 · Live Browser activation camera

Pen documents automatically fitting a Browser layer when the user activates
it, zooming up to 100%, and a General setting that preserves the original
view. In the previous OpenPencil Web build, **Browse** kept the zoom and
camera unchanged even when the iframe was partly clipped. This change
adapts the documented desktop behavior to the working Web Browser slot.
[Pen Live Browser documentation](https://docs.pen.dev/core-concepts/import-and-export#live-browser-layers-desktop-app)

The new camera fits the layer in the same unobscured band used for the
iframe. Zoom keeps the layer's projected center fixed where possible.
At a viewport edge, translation clamps each axis independently to the
nearest fully visible pose. Clicking **Browse** or **Resume browsing**
does this once. Configuring the source, focusing the editor and leaving
the Browser mode do not trigger a fit. The iframe keeps its authored
document-pixel viewport and the existing isolation.

**Settings → System** exposes the Browser camera switch on Web. Turn
it off to keep the original camera when browsing. It defaults on for
older preference files, persists with the current account partition, and
does not change `.op` or Undo. Desktop does not expose the switch while
the production native host still uses the static placeholder.

## Actual Chrome results

Both runs used the same 1000 × 420 authored Browser slot at DPR 2. User
input paused at 25%, then pressed the actual Browser control.

| Viewport | Before activation in the previous build | With fit | With fit off after reload |
| --- | --- | --- | --- |
| 1298 × 900 | 25%, 250 CSS px of site width | **100%**, the full 1000 CSS px | 25% |
| 760 × 760 | 25%, only 194.25 of the 250 CSS px visible | **70.8%**, all 708 CSS px visible | 25%, with the original clipped placement |

In each candidate window, a trusted middle drag first clipped the site by
66 px. Exit then Resume moved it **66 px horizontally** back to the edge,
with no vertical shift and no replacement or reload of the iframe. A
real click and typed `R148-live` sent the same page's form to
`/receipt.html?label=R148-live&taps=1`. Exit returned keyboard focus to
the editor. The original document and bound file bytes did not change.
Actual keyboard traversal disabled the new switch. A reload then
confirmed the same opt-out with a newly created iframe.

[Before receipt](before.json) · [After receipt](after.json) ·
[Narrow before](narrow-before.png) · [Narrow fit](narrow-fit.png) ·
[Actual site receipt](site-receipt.png) · [Settings switch](settings.png)

Both widths passed again with the integrated Goodies release pair.
The original live Browser regression also passed real site Back,
reopening the saved source, both modal focus handoffs and the browser's
own refusal to frame the controlled no-embedding page. The replay uses
the same iframe's current screen transform after Resume.
[Integrated two-width receipt](release.json) · [Original flow regression](r9-regression.json)

```sh
node docs/testing/r148-live-browser-camera/replay.mjs "$NEW_OUT" "$WEB_PACKAGE" "$WEB_SERVER"
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core browser_layer
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib system_tab
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --features canvaskit --lib web_settings::tests::partition_tests
```

This is not a Pen timing or a native WKWebView comparison. The actual
macOS window could not be sampled while the device was locked. Browser
layer presentation, address/history controls, and native host interaction
remain separate parity work.
