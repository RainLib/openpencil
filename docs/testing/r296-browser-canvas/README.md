# R296 · Canvas Browser entry, Browse and passive preview

The Pen.app bundle reports version 1.2.27. The four supplied screenshots
show the empty URL editor, the live viewport with upper and lower controls,
the element picker and the passive page with a centered blue grip. The
shipped JavaScript independently distinguishes the grip from activation.

| Evidence | Behavior |
| --- | --- |
| `out/editor/assets/index.js`, around bytes 5,507,100–5,515,100 | The Browser tool proposes a centered 1,200 × 1,200 slot and inserts it before URL entry. The body starts browsing on a stationary release. A caption/handle hit is excluded from that body-press path, and a drag exceeds the press threshold instead of starting interaction. |
| Same member, bytes 5,506,650–5,507,060 and 5,810,642–5,811,239 | A double-click on a Browser with a loaded URL enters Browser Present for that node. A recently activated webview forwards the second press to the same presentation command. |
| Same member, bytes 5,433,806–5,434,335 | The next mouse down must occur less than 300 ms after the first release and within 4 CSS px. |
| Same member, bytes 5,777,100–5,777,750, 5,804,780–5,805,030 and 5,831,059–5,831,250 | On scene updates the live page follows the camera and node world transform. The CSS viewport follows the authored width and height divided by page zoom. Selecting a device sets initial dimensions. Resizing its frame updates the viewport. |
| Same member, around bytes 5,611,929–5,616,730 | URL entry is centered in a single selected empty slot. The blue 36 px grip uses a grab cursor and is shown for selection or hover, not when a guest is interactive. The Browser caption is visible only while interacting. |
| Same member, around bytes 5,806,426–5,807,400 | Interaction may fit the camera at entry. Stop clears interaction/pick, not the current camera or the page. |

Member SHA-256 values are
`78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`
for the editor and
`0209fa60f620e596ce14c4f817332c7f5cc4643a2893df28281bc0faadfe30c6`
for `out/browser-previews.js`. These are static observations, not a new
Pen runtime session. The implementation does not use shipped code or artwork.

OpenPencil now shows a placement outline before inserting and makes the
empty slot and address independently undoable. Escape from the address
keeps the empty layer. A successful centered URL entry opens the site.
Drag the blue grip to move the passive layer. On macOS a stationary body
click enters Browse immediately. The active WebKit session's local event
monitor takes a matching second press before the page receives its down
or up. Web keeps an opaque iframe passive for the 300 ms double-click
window. A double-click presents that Browser full-stage. The expand
control or Enter opens it in place
using the fit preference.
Escape leaves the current camera, slot and retained guest unchanged.

The desktop interactive viewport uses the same WebKit session for address,
device, zoom, pick, screenshot and editable import. These capture actions
use the existing native capture pipeline. The Web viewport retains its
isolated iframe and supports address, responsive device, zoom and Present.
Web's foreign iframe does not expose a pick/capture API or key events from
the page itself. The Escape key works when editor chrome owns focus, and
the explicit Esc control works when the guest owns focus. A cold open does
not fetch arbitrary slots. The most recently displayed guest supplies the
passive pixels, not a persistent file thumbnail or multi-layer preload.

## Verification

The disposable Chromium adapter replay uses the production JS with a stub
Rust host. Chrome 158 passed at 1298 × 900 and 760 × 760. It measured the
same inert, click-through iframe and unchanged viewport on Escape. That
guest stayed visible on deselection, hid when clipped and resumed with
the same identity. A form receipt after sidebar/Present still reported one
tap, the input text and nonzero scroll, with only one initial page GET.
The denial fixture still rejected framing.

The production bundle passed at 6,273,469 gzip bytes and zero `env.*`
imports. Its Chromium replay passed at 1298 × 900 and 760 × 760. It drew
the centered editor, then separated empty-slot creation from address entry
in Undo. A trusted drag moved the wide slot without opening the page. A
stationary body click reopened the same guest without moving the camera.
Ordinary Play and Browser Present retained the form and the exact 243 / 352
CSS px scroll positions. A cold open restored the saved address and
device without fetching it. The live viewport's controls no longer
compete with a canvas size label or a second expansion affordance.

On macOS, the fresh desktop build passed three native canvas input/cache
tests and 53 Browser presentation tests. The native replay saved and
rendered the captured RainLib page in an isolated profile. Stage Manager
reduced the independent background app to a thumbnail, so this did not
verify full-size native window input or appearance.

```sh
node --test crates/op-host-web/tests/live_browser_presentation.test.mjs
node docs/testing/r275-browser-canvas/adapter-replay.mjs "$NEW_ADAPTER_OUTPUT"
git diff --check
```

Run these in the fixed-target integration checkout, with a disposable
design and new test origins. Then exercise the macOS viewport in a new
window, including input through the passive handle, Escape with page
focus, capture controls, and handoff to Sidebar/Present.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core browser_layer
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui browser_canvas
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib browser_canvas_input_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop browser_presentation
node docs/testing/r275-browser-canvas/replay.mjs "$NEW_EDITOR_OUTPUT" "$WEB_PACKAGE" "$WEB_SERVER"
```
