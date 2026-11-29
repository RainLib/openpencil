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

These results prove the local service, not the new short toolbar or
browser feedback gestures. The interactive short rail and feedback dock
are being built on this contract. The route still uses a raster of the
active page. No production sharing, public access, asset packaging,
mobile client, or applying feedback with an agent was verified here.
