# Replay the read-only snapshot canvas

Start and authenticate the two disposable accounts in the [local fixture](README.md).
Use the existing loopback daemon, a fresh data directory, and separate Owner and Viewer
profiles. This replay is for `/review/<id>`, never the editable canvas Comments mode.

Before publishing v1, seed a copy with one used paint token and one deliberately hidden name.
The following replaces only the temporary v1 copy and its disposable owner draft.

```sh
jq '.variables["review-ink"] = {"type":"color","value":"#237152"} |
    (.. | objects | select(.id == "eyebrow").fill[0].color) = "$review-ink" |
    (.. | objects | select(.id == "private-draft-note").name) = "Hidden internal note"' \
    tools/fixtures/snapshot-review/checkout-review.op > "$review_dir/v1.op"
jq '{document: ., activePageIndex: 0}' "$review_dir/v1.op" > "$review_dir/draft.json"
curl --noproxy '*' -fsS -X POST "$review_origin/api/mcp/document" \
  -H "Authorization: Bearer $review_owner" -H 'Content-Type: application/json' \
  --data-binary @"$review_dir/draft.json" | jq '.version'
```

1. Use Owner's `/review` to publish to Viewer, with comments on and downloads off.
   Open the resulting link in both profiles. Viewer should see **Read only**, **Version 1**,
   and their verified account. There must be no owner management or download for Viewer.
2. Check both 1280 × 1130 and 820 × 760 at 2×. At 1280, the rail starts at (394, 461);
   the dock starts at (992, 56) and ends 8 px from the right and bottom. At 820, the dock
   starts at (532, 56). At both sizes the five controls are in a 36 × 164 rail and More
   is 36 × 36, 8 px below it. Toggle details and Comments to verify they free canvas space.
3. Hover a recognizable detail and scroll up. Its point under the cursor should remain
   fixed as the raster scales. Press **H** and drag, then press **0** or click the zoom
   value to restore fit. More → Actual size sets 100%. With **V**, a click on a named
   layer outlines it with no change to the raster or snapshot.
4. Open **Variables** and verify `review-ink` displays `#237152`. Press **F**, search for
   `Hidden internal note`, and verify it has no result. Search for `Order total card`
   and press Enter. The camera should center the highlight on the card. Press **0**.
5. Press **C** and click outside the image. A draft must not open. Click about 30% across
   and 60% down the raster and check that a pending pin and composer appear. Type then
   press **Escape**. The pin and composer should disappear without a mutation. Repeat
   the image click and select **Post comment**. The comment request should include the
   current version and an anchor near (0.3, 0.6). Check that zoom and pan move the marker
   with the raster and that **Hide markers on canvas** does not remove the thread.
6. Click the marker, then go back and open that same thread from the Comments list.
   Both routes should find the marker on the canvas. Use **Send reply** in Viewer.
   In Owner, use **Refresh comments**, open the thread, check the reply, then **Resolve**.
   Verify the thread moves from Open to Resolved. Viewer can read it after refresh but has
   no Resolve/Reopen. In Owner reopen it and verify the thread returns to Open.
7. Update Owner's disposable draft to v2 using the [existing recipe](README.md#walk-the-same-document-through-both-roles).
   Choose **Manage snapshot**, turn comments off and downloads on, and select **Update
   from current canvas**. Refresh the unchanged URL in Viewer. Check v2 art, v2
   **Download .op**, and no composer. The v1 thread is readable but has no v2 marker.
8. Revoke from **Manage snapshot** in Owner. Review and download must disappear there.
   Refresh comments in the already open Viewer page and verify the canvas is removed.
   A direct reload of the same link returns 404.

The capture is a raster with read-only metadata, not an editable browsing session.
The optional `.op` download is the existing versioned attachment and requires permission.
