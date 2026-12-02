# Chat history in the workspace rail

The separate icon in the supplied Pen workspace is **Chat history**, not
the canvas comment tool. The installed Pen 1.2.27 accessibility tree
exposes History immediately before Chat. The packed editor entry agrees
with the ASAR digest `78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`.
Its scoped tab mapping keeps History as a separate view of the Agent
sidebar and makes the title an alternative entry. The full REA graph hit
its per-source deadline. No Pen source or private session contents are
stored here. The [Pen session guide](https://docs.pen.dev/core-concepts/ai-agents#sessions-and-models)
also distinguishes switching among conversations in the same editor from
opening the file-associated conversation from another tab.

OpenPencil adds the icon at the leading edge of the professional sidebar.
History replaces the transcript and prompt samples in that pane. It has
its own scroll position, a real New chat action, and the existing session
select/remove operations. Both the icon and the current conversation title
open the same body. Clicking Chat or using Escape returns to the
conversation without clearing the draft. The detached composer, canvas
camera and right Comments panel do not move or change owners.

## Evidence

`3cd4fa7a4` passed two focused shared tests covering older rows reachable
at scroll end, no transcript scroll leakage, genuine new and switched
conversation state, preserved draft, Comments, viewport and file.
The release's two sidebar states use the same hit targets for native and Web.

- [Actual macOS library, History and Local Comments](native-history.png)
  uses 1280 × 1130 logical px, DPR 2 and 40%. A background AX click selected
  History and deselected Chat. Clicking Resolved on the right kept History
  selected. A native draft was typed, New chat produced a blank panel, and
  reopening History showed two real rows. A screen lock interrupted the
  last native switch before it could be asserted.
- The optimized browser candidate exercised 1280 × 1130 and 820 × 760 at DPR 2.
  History hit bounds were `(20,68,29,29)` and Chat began at x=52 in each.
  The real clicks opened History from Layers, switched the right tabs
  in place, and Escape restored the draft with zero changed probe pixels.
  New chat and return to the first conversation also preserved the file
  and zoom. The existing Expand/Restore and wide Goodies import stayed live.
  [Compact browser capture](web-history-compact.png) · [Replay receipt](web-receipt.json).

The browser replay used editor Wasm SHA-256
`07178d06ede91898b7ecddc84ae21e002803e741bab174aee00ea7e26ec857fa`.
The fixed release build passed its 6 MiB limit at 6,236,758 gzip bytes,
with 54,698 bytes of headroom and zero `env.*` imports in both modules.
The same build passed the file-bound Pen Effect replay and independent
Figma companion boot test. The stable preview ports were unchanged.

```sh
node docs/testing/workspace-layout-reference/fixture.mjs target/history-fixture.op
node docs/testing/workspace-layout-reference/verify-chat-header.mjs \
  target/pen-alignment-workspace/chat-history target/web-package-build \
  target/debug/op-host-web-server target/history-fixture.op --chat-history
```

History currently shows sessions belonging to the open document's host
state. It does not yet index other file tabs, route a past session back to
its original file, or provide the reference's folder/date grouping.
