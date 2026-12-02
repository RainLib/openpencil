# A review link is a real, frozen read-only canvas

Pen's [sharing workflow](https://docs.pen.dev/core-concepts/sharing#open-a-shared-design-in-the-browser)
opens a published snapshot read-only. Comment and file-download permissions
are independent. A reviewer with permission can pin feedback and reply.
Only the owner resolves or reopens. OpenPencil's live collaboration and its
ordinary editor Comments tool are separate paths.

## R164 inspection and feedback contract

The existing opt-in, authenticated local review now records normalized
point anchors against the exact raster version. Its versioned review
metadata includes a small outline of non-hidden layers and the resolved
fill and stroke color tokens of projected layers. Find can consume actual
bounds without getting authored IDs, hidden-layer names, other pages,
the full variable table, or the source document. These are transformed
bounding boxes clipped to the captured area, not pixel-accurate hit
contours. The output does not claim metadata for every complex renderer,
alternate theme or source library.

A reviewer who can comment can open a thread and append replies. The owner
can resolve and reopen it. These operations leave both the source artwork
and its published pixels unchanged. Updating a link retains history but
tags earlier points with the old version, so the client must not draw
them on a newer raster. The original unanchored feedback requests also
remain valid. Download stays independently gated and membership is
unchanged.

The real router passed five tests. A second replay used an actual
loopback `op-host-web-server` with disposable Owner, Viewer and Other
identities. It observed a pinned thread, a reply, owner-only resolution,
reopen, a denied source download, a hidden-layer omission, stale version
409, denied reply 403 after permissions changed, and 404 after revoke.
It checked the live document and version-1 PNG were byte-identical before
and after feedback. [HTTP receipt](snapshot-review-http-receipt.json).

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib web_canvas_server::review::tests
bash scripts/cargo-local-verify.sh build --locked -p op-host-web-server --bin op-host-web-server
node tools/fixtures/snapshot-review/verify-thread-api.mjs target/debug/op-host-web-server "$receipt_file"
```

## R165 browser review workspace

The authenticated review now uses floating editor chrome, a short rail
for Move, Hand, Comment, Variables and Find, a separate More button and
zoom control, and a right Comments dock. The left panel shows the
published page and its version, not editable layers or an AI chat.

The local service and two separate Chrome profiles exercised the real
publish page and the resulting reviewer link at 1280 × 1130 and 820 × 760
CSS px, both at 2×. The wide tool group measured 36 × 164 at (394, 461),
with More 8 px below. The wide Comments dock measured 280 × 1066 at
(992, 56). The viewer panned by exactly (25, 32) px and the cursor and
comment pin each drifted less than 0.04 CSS px during zoom. Find located
the visible payment total but did not find the hidden memo. The Variables
panel read the published paint token.

The reviewer cancelled a draft, posted a point comment, hid and restored
the pin, reopened the thread from the canvas and added a reply. The owner
resolved and reopened it. After republishing, the old thread remained in
the list without a pin on the new image. Comment and source-download
permission changes were observed independently, and revocation removed
the image from the original reviewer link. Feedback did not change the
owner's editable document. No external requests were delivered and the
profiles reported no Content Security Policy violations.

[Wide reviewer view](snapshot-review-wide.png) ·
[Compact threaded comment](snapshot-review-narrow-thread.png) ·
[Browser receipt](snapshot-review-browser-receipt.json).

```sh
node tools/fixtures/snapshot-review/verify-browser.mjs target/debug/op-host-web-server target/snapshot-review-browser
```

The route remains an opt-in, loopback-only snapshot of the active page.
These replays do not establish public sharing, live synchronization,
complete review metadata, mobile-client parity or responding to feedback
with an agent.
