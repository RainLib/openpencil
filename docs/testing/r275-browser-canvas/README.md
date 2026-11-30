# R275 · Browser layer authoring and Web surfaces

The behavior below records R275. The replays now also cover the centered
slot, live-to-passive transition and separate move grip added in [R296](../r296-browser-canvas/README.md).

Pen's desktop reference puts a Browser tool in the rail, before Hand.
Click the canvas with the tool, type the page address, and press Enter.
The layer's Browser properties show URL, Device and Zoom, with an
Open in sidebar action. The application-bar globe opens a Browser
without requiring a selection. Present browser is a separate command.
[Layer flow](https://docs.pen.dev/core-concepts/import-and-export#live-browser-layers-desktop-app)
· [Present](https://docs.pen.dev/core-concepts/presentations#present-a-browser-layer)
· [Native Browser schema](https://docs.pen.dev/for-developers/the-pen-format#typescript-schema)

The coordinator's read-only inspection of Pen 1.2.27 additionally identified
the standalone desktop rail tool, selection shortcut Shift+Enter, and
the `responsive`, `phone` (390 × 844), and `tablet-landscape`
(1180 × 820) presets. The responsive range is 25–150% and fixed-device
range is 10–150%. A live sidebar handoff keeps its existing guest rather
than revisiting the authored address. This is packaged-reference evidence,
not a capture of an interactive Pen document.

## OpenPencil flow

1. In the professional editor, click the Browser tool (rail globe, before
   Hand) or select **Browser** from the command palette. Click on the canvas,
   type an HTTP(S) address in the focused prompt and press Enter. No document
   edit occurs until the valid address is submitted. Esc cancels it.
2. With the new Browser layer selected, edit its **URL**, **Device** or
   **Zoom** under Browser in the Design Inspector. In a compact window,
   close the overlaid left sidebar and disclose the Inspector first.
   Device accepts arrows and Enter. Each committed edit is one undo step.
3. Click in the selected layer on a capable Web host to enter the page.
   The existing R148 preference fits the unobscured canvas at no more than
   100%, and never changes document geometry. Device controls CSS viewport,
   not UA, touch or DPR. Zoom scales that viewport independently of camera
   zoom. A legacy R9 rectangle still uses its existing Browser overlay
   actions instead of the new tool flow.
4. Choose **Open in sidebar** in the Browser Inspector or press Shift+Enter
   with the canvas focused. This opens the selected source. The top title-bar
   globe instead toggles a standalone, initially blank sidebar. Neither
   starts **Present browser**. That remains a selected-layer command in
   Cmd/Ctrl+P. In the Web editor the same mounted iframe serves all three
   surfaces for one selected layer/source. Close and exit restore
   editor focus without reloading it. A different selection, page,
   document or authored URL can end the layer session. Opening the blank
   sidebar starts a separate session.

## Import and runtime boundaries

- The native `type: "browser"` is projected as a real editable OpenPencil
  Browser, not a generic Frame, with the authored ID, position, dimensions,
  canonical stroke/effect/corners and a versioned Browser payload. No URL
  is fetched during import. The Browser payload survives canonical `.op`
  save and reopen. The R9 text-child payload is still readable.
- `url`, `deviceId`, `zoom`, `scrollX` and `scrollY` are retained.
  Relative and local file URLs, credentials, authored query/fragment
  URLs and other disallowed schemes are inert on these Browser surfaces.
  Entered sidebar/presentation addresses can use transient queries and
  fragments. The Web overlay also rejects the editor and daemon origins.
  Unknown device IDs use Responsive, out-of-range zoom is clamped for
  preview, imported scroll coordinates are not restored, and mixed
  per-corner Pen expressions are saved as inert metadata. A nested,
  transformed or decorated import can use Sidebar/Present if its source
  is loadable but is not composed as an HTML iframe inline. The native
  Pen Browser type is not written back to `.pen`; use an `.op` copy for
  Browser edits in a native file-bound session.
- Web needs a secure context with native credentialless iframe support.
  The existing opaque sandbox and the site's CSP/XFO and mixed-content
  rules stay in force. There is no proxy, credentialed fallback, page
  capture, WYSIWYG iframe export, or cross-origin scroll restoration.
  The editor cannot observe internal redirects or arbitrary on-page
  history, and Escape is not available while the foreign page owns keys.
  Use the editor's explicit exit control. Device and Zoom affect the Web
  frame, not the native WebKit presentation/sidecar. Desktop on-canvas
  WebKit compositing is not part of this patch.

## Receipt and replay

The [adapter receipt](adapter-receipt.json) ran the exact production JS
controller in local Chromium at 1298 × 900 and 760 × 760 against two
loopback origins. This uses a stub for Rust host state. It verified
blank sidebar address focus, direct activation, opaque iframe identity
through sidebar and presentation, one initial GET, a real form HTTP
receipt preserving the value, count and nonzero scroll, and Chromium's
refusal to frame the denial fixture. It does not verify Rust placement,
authoring, settings or save.

Use the real staged candidate for [the editor replay](replay.mjs). It
creates a Browser from the visible tool and focused prompt, edits its
properties, checks undo/redo, measures the actual inline camera fit
and phone viewport, carries a page interaction through sidebar and
Present, and reopens the separately saved scratch `.op`. It produces
screenshots, HTTP receipts and hashes at both widths. No production
preview or existing user document is touched.

```sh
node --test crates/op-host-web/tests/live_browser_presentation.test.mjs
node docs/testing/r275-browser-canvas/adapter-replay.mjs "$NEW_ADAPTER_OUTPUT"
node docs/testing/r275-browser-canvas/replay.mjs "$NEW_EDITOR_OUTPUT" "$WEB_PACKAGE" "$WEB_SERVER"
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core browser_layer
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader pen_dev_pages
```

The worker ran the Node adapter and unit tests, rustfmt and git diff checks.
The coordinator owns the Rust/Wasm builds, the complete editor replay and
the existing R9, R148 and R151 product regressions.
