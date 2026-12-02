# Pinned Chat uses the same conversation before and after expanding

The supplied wide desktop reference has a plain conversation title, a
separate 28 px outline button and a divider above the transcript. The
1280 × 1130 OpenPencil editor now puts that button at (346, 106.5) and
starts the divider at y 146. The title opens the real session list. The
button widens the existing chat rather than opening a new conversation.
It leaves the original design and the right Comments dock in place.

The compact workspace reserves a centre band when both docks are open.
Expanding uses the remaining chrome space up to the zoom controls, not
the right panel or the entire canvas. Closing Comments restores the usual
sidebar width when Chat is not expanded. The underlying canvas origin and
camera stay fixed while the docks change shape.

The exact Web preview on [local port 4330](http://127.0.0.1:4330/) passed real
Chrome replays at 1280 × 1130 and 820 × 760, both at 2×. At the compact size
Chat grew from 300 to 363 px, kept the 280 px Comments dock fixed and left
the zoom pill reachable. Shift+Tab from the real draft input focused Expand.
Enter expanded, Space restored, and a pointer click plus Escape repeated the
round trip. A new conversation was empty. Returning to the original restored
the visible draft exactly, with no change to the document or camera zoom.

[Wide workspace](chat-comments-current.png) ·
[Compact workspace](compact-chat-comments-current.png) ·
[Browser receipt](chat-header-receipt.json).

The disposable macOS application exercised Comments, Expand, Restore,
opening and dismissing the real session list, and returning to Components
with background `AXPress`. It then showed the actual Button and Field
origins. The document file was unchanged. The platform reported only a
thumbnail window at the time, so this is not a full-size macOS pixel
comparison. [Native receipt](chat-native-receipt.json).

The shipped template catalogue was moved out of the Web boot Wasm to
stay within the existing release size cap. Desktop still embeds the same
source. Web Goodies loads the byte-identical ordered catalogue and the
requested template boards through the local application. The actual browser
opened the first of 96 entries and inserted its five editable boards next
to the original artwork. The release package was 6,278,162 gzip bytes with
zero `env.*` imports. The served file SHA-256 was
`5c23eb1e3d49d3c29ebb78197cee0bc264da80a0720bc9228296eeb003394821`.

The same package passed the linked-component and Comments save/reopen
replays at both widths. The preview's four-diamond entry shows five actual
reusable sources. Eight references, including the distinct `Save` and
`Next` overrides, point to those sources. The adjacent Libraries entry
still opens the original kit browser.
[Components screenshot](components-current.png) ·
[Linked-instance receipt](chat-linked-assets-receipt.json) ·
[Live preview receipt](chat-local-preview-receipt.json).

```sh
node docs/testing/workspace-layout-reference/fixture.mjs target/chat-layout.op
node docs/testing/workspace-layout-reference/verify-chat-header.mjs \
  target/chat-layout-review target/web-package-build target/debug/op-host-web-server target/chat-layout.op
```

The original Pen document, native window controls and external component
libraries are outside this replay. The editable sample is an OpenPencil
design with genuine local component sources. A newer replay checks the
[pinned composer footer](pinned-composer.md) separately.

The full Web host suite passed 880 tests. The native full host suite had
1,109 passing, two ignored and the same 15 failing cases reproduced on
the pre-header comparison commit `e2b7bca78`. Two tests that pressed
old transcript coordinates were updated to locate the actual rendered
Apply and hover targets. Both hosts passed those cases after the update.

After the linked Pen changes, the separate staging Wasm measured 6,277,897
gzip bytes and zero `env.*` imports. It passed the same two-width Chat and
template replay. The already-running 4330 preview was kept unchanged.
