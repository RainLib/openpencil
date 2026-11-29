# The Chat input stays pinned while its draft and controls change

The supplied Pen screenshot measures 1280 × 1130 logical points at 2×.
The separate Chat input card spans x 8–386 and y 1031–1122. OpenPencil
uses the same 378 × 91 card and puts its bottom-row controls on the same
y 1101.5 centre line. The plus sits at the left. Run Settings, the model
label and Send or Stop sit at the right. With an attachment, the card
grows upwards and these targets don't move.

| Target | OpenPencil wide bounds (x, y, w, h) |
| --- | --- |
| Add context | 15, 1089.5, 24, 24 |
| Run Settings | 235, 1089.5, 27, 24 |
| Choose model | 264, 1089.5, 83, 24 |
| Send or Stop | 355, 1091.5, 20, 20 |

The exact CanvasKit package passed Chrome at 1280 × 1130 and 820 × 760,
both at 2× with Comments open. Text went through the real IME input.
The replay tabbed between visible controls, attached and removed an SVG,
opened Run Settings and the model picker, and expanded and restored the
same conversation without losing the draft or the attachment. It also
verified the accessibility-disabled Send button on a clean profile.

In a disposable profile with one loopback model, Send made the actual
`POST /api/ai/standard` request carrying the attachment. Stop aborted
the response in Chrome and closed the stream on the loopback server.
There were no credentials or external requests. This isn't a test of a
hosted model account, `/api/ai/stream`, or Pen's service behavior.
The document and camera did not change due to Chat. The native host
also passed its composer Send/Stop and image-control event tests.

[Wide workspace](composer-wide.png) · [Compact draft with attachment](composer-compact.png) ·
[Browser receipt](chat-composer-receipt.json)

The [editable preview on port 4331](http://127.0.0.1:4331/?locale=en-US&theme=dark)
serves Wasm SHA-256
`a26f64cb103722b4a09fc50a473c9779974aff95484192af3c14484fd08715c2`.
It measured 6,285,444 gzip bytes and zero `env.*` imports. The older
port 4330 was left running. Use the left four-diamond button to open
actual local component sources. Their click and drag placement passed
save-and-reopen on this same bundle. Native file-backed libraries are
separate from this Web preview.

After integrating the native linked-library flow, the rebuilt staging
Web package passed the same two-width composer and linked-instance
replays, with 6,285,195 gzip bytes, zero `env.*` imports, and SHA-256
`4f7f2361cae0eadbfeb5842fb94adf0b02ea47b056a8fe35c52faa2041518bd0`.
The two already-running previews were left unchanged.

OpenPencil keeps its own translated prompt and model availability. It
doesn't advertise unimplemented skill shortcuts. The editable canvas
has its full tools, whereas the reference's short rail came from a
read-only scene. This compares the pinned input and reachable actions,
not the account chrome, all Pen UI states, or the art in either file.
[Toolbar-mode evidence](pen-toolbar-mode.md).

```sh
node docs/testing/workspace-layout-reference/fixture.mjs target/chat-layout.op
node docs/testing/workspace-layout-reference/verify-chat-composer.mjs \
  target/chat-composer-review target/web-package-build \
  target/debug/op-host-web-server target/chat-layout.op
```
