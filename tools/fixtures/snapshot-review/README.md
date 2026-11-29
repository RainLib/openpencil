# Local snapshot review

This fixture exercises the actual online daemon and its `/review` page on loopback. Use disposable identities and a fresh data directory. No hub, real account, email, or external service is needed.

## Start and seed the review

From the repository root in a shell with Cargo, curl, jq, and OpenSSL:

```sh
cargo build --locked -p op-host-web-server --bin op-host-web-server
review_dir=$(mktemp -d)
review_owner=$(openssl rand -hex 24)
review_viewer=$(openssl rand -hex 24)
review_origin=http://127.0.0.1:39420

env -u OPENPENCIL_HUB_BASE_URL \
  OPENPENCIL_ONLINE_LOCAL_REVIEW=1 \
  OPENPENCIL_ONLINE_DATA_DIR="$review_dir/data" \
  OPENPENCIL_WEB_ALLOWED_ORIGINS="$review_origin" \
  OPENPENCIL_ONLINE_STATIC_IDENTITIES="$review_owner=Owner,$review_viewer=Viewer" \
  target/debug/op-host-web-server --serve-web 39420 --online --host 127.0.0.1 \
  > "$review_dir/daemon.log" 2>&1 &
review_daemon=$!
# Wait for "local snapshot reviews available at /review" in the log.

cp tools/fixtures/snapshot-review/checkout-review.op "$review_dir/v1.op"
jq '{document: ., activePageIndex: 0}' "$review_dir/v1.op" > "$review_dir/draft.json"
curl --noproxy '*' -fsS -X POST "$review_origin/api/mcp/document" \
  -H "Authorization: Bearer $review_owner" -H 'Content-Type: application/json' \
  --data-binary @"$review_dir/draft.json" | jq '.version'
```

Use two isolated browser profiles, never an existing signed-in profile. In each, open `http://127.0.0.1:39420/review`. An initial `401` is expected. On that exact origin, use each profile's DevTools console to set the existing development session cookie, replacing the placeholder with its own disposable token, then reload.

```js
void (document.cookie = "op_hub_session=<profile's disposable token>; Path=/; SameSite=Strict")
location.reload()
```

With Orca, use `orca tab profile create --label 'Review Owner' --scope isolated --json` (and a separate Viewer profile), `orca tab create --profile <profile-id> --url http://127.0.0.1:39420/review`, and pass the returned page IDs to `orca eval`, `orca reload`, and `orca screenshot`. This sets a fixture credential for the existing verifier. It is not a product sign-in or account invitation.

## Walk the same document through both roles

1. In the Owner profile, verify the account name, enter the exact account ID `Viewer`, keep comments on and downloads off, and select **Publish snapshot**. Open the generated review link and keep its path `/review/<id>`.
2. Open that same link in the Viewer profile. Verify version 1, a read-only preview of **$48.00**, no owner controls, and **Source download is off**. Post a comment. In Owner, select **Refresh** and check that it appears as **Viewer · Version 1**.
3. Change the Owner draft without updating the snapshot. This preserves the original checked-in fixture and the same document ID.

   ```sh
   jq '(.. | objects | select(.id == "description").content) = "Review your total before you pay." |
       (.. | objects | select(.id == "amount").content) = "$52.00" |
       (.. | objects | select(.id == "invoice").fill[0].color) = "#F5EBCC"' \
      "$review_dir/v1.op" > "$review_dir/v2.op"
   jq '{document: ., activePageIndex: 0}' "$review_dir/v2.op" > "$review_dir/draft.json"
   curl --noproxy '*' -fsS -X POST "$review_origin/api/mcp/document" \
     -H "Authorization: Bearer $review_owner" -H 'Content-Type: application/json' \
     --data-binary @"$review_dir/draft.json" | jq '.version'
   ```

4. Refresh the Viewer and confirm **$48.00** is still published. In Owner, allow downloads, turn comments off, and select **Update from current canvas**. Refresh Viewer on the same link. Verify version 2, **$52.00**, the old comment still labeled version 1, and the comment form gone. Select **Download .op** and check that the saved file has the current amount and opens as an editable document.
5. In Owner, select **Revoke link**. In Viewer, refresh the already open review, then reload the original URL. The preview and download disappear, and direct navigation returns **404 Review unavailable**.

The real HTTP route also supports inspection without the browser. Set `review_id` to the ID from the published URL. Try the first probes while version 1 is available, the source probe in version 2, and the final loop only after revoking.

```sh
# While v1 is available: 403, 403, 403.
curl --noproxy '*' -sS -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $review_viewer" \
  "$review_origin/api/review/$review_id/download/1"
curl --noproxy '*' -sS -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $review_viewer" \
  -H 'Content-Type: application/json' --data-binary \
  '{"version":1,"policy":{"allowComments":true,"allowDownload":true}}' \
  "$review_origin/api/review/$review_id/update"
curl --noproxy '*' -sS -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $review_viewer" \
  -H 'Content-Type: application/json' --data-binary '{"version":1}' \
  "$review_origin/api/review/$review_id/revoke"

# While v2 is available: 200 and a canonical editable .op attachment.
curl --noproxy '*' -fsS -D "$review_dir/download.headers" -o "$review_dir/download.op" \
  -H "Authorization: Bearer $review_viewer" "$review_origin/api/review/$review_id/download/2"
jq -e '.id == "local-checkout-review-fixture" and
  ([.. | objects | .content? | strings] | any(. == "$52.00"))' "$review_dir/download.op"

# After revoking: all four requests return 404.
for path in "review/$review_id" "api/review/$review_id" \
  "api/review/$review_id/preview/2" "api/review/$review_id/download/2"; do
  curl --noproxy '*' -sS -o /dev/null -w '%{http_code}\n' \
    -H "Authorization: Bearer $review_viewer" "$review_origin/$path"
done
```

Run the router regressions with `cargo test --locked -p op-host-services --lib web_canvas_server::review::tests`. Close both disposable browser profiles and stop only the fixture daemon (`kill "$review_daemon"`) when finished.

## Anchored thread API replay

After building the same daemon, `node tools/fixtures/snapshot-review/verify-thread-api.mjs target/debug/op-host-web-server "$receipt_file"` starts and cleans up its own daemon and disposable identities. It checks a real anchor on v1, reply, owner resolve and reopen, visible-layer and color inspection, blocked download, no change to the draft or frozen PNG, stale versions, and revocation. The API accepts unanchored comments as before. The coordinates, when provided, are fractions of the published image and remain bound to that version.

## Boundaries

- This is a private, explicitly enabled loopback review lane. It neither creates accounts nor changes online live-canvas access grants. Enter an existing exact account ID and deliver the local URL yourself. The recipient has to authenticate as that identity.
- The raster uses the active page. An allowed source download includes the entire frozen editable document, including hidden layers and other pages. Images and timed media, including component image fills, are not packaged, so these documents are rejected instead of reading external files. Use vector/text fixtures.
- Feedback is review-scoped plain text, optionally pinned to its reviewed image. It is never applied to the live canvas. This lane publishes one current version per link. Updating the same link replaces preview/source. Earlier comments keep their reviewed version and are not remapped to the new image. Revoking or stopping the daemon blocks future requests, not already opened or downloaded copies.
