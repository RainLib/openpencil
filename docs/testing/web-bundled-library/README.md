# Bundled component library in the Web editor

The real File menu opens a same-origin, openerless top-level tab at
`/?openpencil-library=starter&locale=<BCP-47 tag>`. The button is used by the
same pointer, keyboard and accessibility routing as Open and Save. Only
the regular CanvasKit shell at `/` or `/index.html` offers it. Iframes,
explicit embed/viewer/tenant contexts, read-only collaboration viewers,
Play and standalone review surfaces do not gain a library entry. The route
passing a library marker in an unsupported context fails closed.

The tab fetches `/pkg/assets/starter-library.op` from the selected origin,
with no credentials or redirects. `tools/stage-web-assets.sh` copies the
exact desktop source from `bdda3f904`, Git blob
`4609ce29b004584f5e8ae39f63eb7b5238b64d54`, 58,202 bytes and SHA-256
`8952c20404ea680680b3c3e09118e0612ec0d67d82dcbf85a01f042f589a02e6`.
There is no second catalogue, and the archive is not embedded in Web Wasm.
The source must decode, parse as the canonical archive and contain the
expected component page, catalogue and a real document-backed table
master before the host grants trusted `EditorState::into_bundled_library`
authority. Failure shows the existing load-error pane without mounting a
workspace. The asset is trusted as an app-shipped same-origin resource,
not as a runtime cryptographically signed archive.

The dedicated tab never installs the early or late managed message bridge,
bound-file probe, reset, polling, SSE/live sync, credential and account
services, or the daemon command drains. The initial archive cannot select a
daemon destination. The opener stays running with its own state, selection
and undo history. Chat is a fresh local panel with no isolated provider.
It explains that it is unavailable, does not enqueue a send, and does not
open the connected document's conversation or settings. The Components
rail exposes the actual document masters but cannot insert them here.

The shared opening camera is anchored on `cat-data` at world `(44, 1044)`.
At a 1280 × 1130 desktop-class viewport both hosts use 40% zoom, with the
same 70 px / 26.5 px inset from the usable canvas band; narrow windows
fit the first lane. The forms lane starts at `(1120, 984)`. Ordinary
reopen, manual Fit and resizes do not reapply the special camera.

The product replay clicks the real Comment tool before switching away from
Chat. It checks that the left transcript and the 280 px right review dock
remain visible and that the catalogue stays at 40%. When given an output
directory it saves this empty review state as `library-chat-comments.png`,
separately from the Components search result and populated comment image.
The [reference comparison](review-layout-gap.json) records one remaining
alignment error in the previous package. At the same logical viewport, the
local-only scope row pushed the empty-state circle 23.5 CSS px below the
supplied Pen screenshot. The corrected layout reserves that row for the
populated list, not for the empty state. Set
`OPENPENCIL_REQUIRE_R267_EMPTY_STATE=1` to verify the circle and notice at
1280 × 1130 and after resizing to 820 × 760, both DPR 2, before exercising
local write, reload and the unchanged 40% review framing.
The [optimized result](review-layout-result.json) matches the reference
icon bounds and solid dark fill exactly at the reference aperture. Both
sizes retain the notice and nonempty list position. The visible Web title
and hint bounds differ by at most half a CSS pixel from the supplied
reference. Native Skia's raster has the same circle center and fill, with
up to one antialiased device pixel at an edge. This result is not a native
OS window capture or an online comment provider replay.

File → Save as uses the ordinary Blob download with the localized copy
name (`OpenPencil Starter Copy.op` in English). This is ordinary editable
`.op` with genuine Ref/variant metadata. It does not make the library
editable, bind a file, alter Recent Files or serialize its local review.

## Local comments

The Comments panel uses existing `BundledComments`. IndexedDB owns one
versioned record at `openpencil-bundled-comments` / `libraries` /
`starter-v1`, local to this origin and browser profile. This differs from
desktop's file sidecar and never carries an online identity. Load and
write each enforce 256 KiB plus the shared thread, anchor and text limits.
Refresh or return to the tab reads a newer clean baseline. A readwrite
transaction compares the exact last validated bytes before writing, so a
stale tab, a missing baseline, corruption or unavailable storage is not
overwritten. A conflict leaves the local edit pending with the existing
retry status. Retry does not merge or overwrite other tabs' edits. The
browser may warn about unsaved comments when leaving a dirty tab.

## Verified without a build

```sh
node docs/testing/web-bundled-library/check-browser-boundaries.mjs
```

Disposable HeadlessChrome 158 on macOS exercised both actual JS modules.
A trusted mouse press opened the expected new tab with `window.opener ===
null`, without altering the opener sentinel. The real archive matched the
size and SHA-256 above, with no cookie on the asset request. Five archive
requests included success, missing file, redirect, oversized body and
invalid UTF-8. The last four rejected and no daemon path was requested.
Two browser tabs racing one absent IndexedDB baseline produced one writer,
and the winning bytes survived reload. A stale write was refused and a
corrupt stored record was not overwritten. A fresh Chrome profile at the
same origin started empty. This exercises browser
transport/storage, not the compiled Rust editor.

The staging script was run in a disposable directory and produced identical
archive bytes. Eleven existing CanvasKit Node regressions passed, with the
historical R112 comparison skipped. Rust formatting, line cap, JS syntax,
bridge module layout and Git whitespace checks passed.

## Coordinator verification

Use the already-owned build target. No Cargo or Wasm packaging was run in
the worker. Focused host tests use the `bundled_library` filter and cover
mode/press routing, trusted versus ordinary authority, shared opening zoom,
real component masters and Ref instances, local comment identity/reload,
compare-and-save acknowledgment and canonical editable serialization.
Re-run `canvaskit_reconciles_web_models_before_painting`, the bound Save
payload tests and the native bundled library tests as regression checks.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib bundled_library
node docs/testing/web-bundled-library/replay.mjs /path/to/op-host-web-server /path/to/staged/pkg
```

The product replay starts its own random-port daemon and Chrome profile
using synthetic files. It uses trusted File/Components/Comments input and
checks browser plus daemon selection and an unsaved nudge in the opener,
no reset/API request from the library, actual asset load, read-only insert
denial, comment persistence, the Save-as download, and intentional failure
on malformed archive. It then exercises ordinary bound Save in the opener
and inserts a real Ref in a clean reopen of the downloaded copy. The full
mounted CanvasKit replay and mounted embed/text/normal boot regressions
still require the coordinator's candidate build. Nothing ran on the
stable preview or staging directory.

## Integrated product candidate

`c06c8dad0` was verified in the optimization candidate that also contains
`3cd4fa7a4`. Six Web Rust library tests, six native bundled regressions,
the Web model reconciliation case and seven Save payload cases passed in
the fixed Cargo target. The CanvasKit Wasm passes the original 6 MiB gate
at 6,236,758 gzip bytes. Both Wasm modules had zero `env.*` imports.

Real Chrome opened the catalogue at **1280 × 1130 CSS px, DPR 1, 40%**.
The original bound tab held its selected layer and an unsaved nudge at
x=26 while the new view opened and reloaded. The library made zero daemon
API requests. Its comment commit was observed in IndexedDB before a
new document loader restored the note. Save As downloaded an editable
copy without the note. A second daemon and browser mounted that copy,
searched the actual component origin and inserted a real Ref. The
previously open original separately saved its nudge to the same file.
An invalid asset produced the load-error view without a fallback editor.

[Opening capture](library-opening.png) ·
[Components and local comment capture](components-comments.png) ·
[Exact candidate and interaction receipt](product-receipt.json).
