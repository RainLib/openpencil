# Trusted Chromium replay of the split Figma companion

From the repository root with Node.js 22+ and Chromium or Google Chrome
available, run the existing artifacts directly:

```sh
node docs/testing/r231-figma-codec/replay.mjs \
  "$EXISTING_PKG" "$EXISTING_WEB_DAEMON" "$SYNTHETIC_FIGMA_FIXTURES" "$NEW_OUTPUT"
```

The first argument is the existing flat wasm-bindgen directory containing
`op_host_web.js` and both companion files. The daemon must already exist.
The third argument contains the five files emitted by
`browser_codec_fixture_matches_the_direct_preserve_converter` as described
in [the companion handoff](../r231-figma-codec.md#build-owner-handoff).
The fourth argument is a fixed, **nonexistent** directory with an existing
parent, outside the package and fixture directories. For another attempt
archive the prior evidence and reuse the now-unused path. The inherited
`OPENPENCIL_CHROME_BIN` override can point to an installed Chromium.

The script checks the version pair and keeps input hashes in `receipt.json`.
It verifies the bytes actually served by each managed loopback instance
against the pinned package. Each lane owns a fresh headless Chromium user
directory and managed daemon, both removed afterward. The daemon diagnostics
and browser console are not printed or saved. The replay reads only the
synthetic fixtures and neither reads the existing clipboard nor uses the
ordinary Chrome profile. It exits nonzero if any lane fails or is blocked.

| Lane | Required evidence |
|---|---|
| `picker` | Real shortcut and physical click open Chromium's `.fig` file chooser. Selecting the fixture raises a trusted file change. The real Blob Worker reports a small IndexedDB commit receipt, releases its lease, and creates no main-thread instance. |
| `cold-open` | A second profile and daemon open the actual download from the picker lane with File → Open. Its saved authored contents and Preserve setting match the direct-converter fixture again. |
| `offline-drop` | Preparation is ready with zero instances before first use. The browser goes offline and the managed origin is stopped, then a physical trusted file drop on the Canvas uses the Worker and IndexedDB with no companion refetch or network delivery in the document target. |
| `worker-blocked` and `storage-version` | Offline ZIP-wrapped file drops take the main-thread path after the scoped import Worker constructor throws or a real IndexedDB version mismatch rejects Worker storage. Both match exact Preserve output and fixture warnings. |
| `offline-paste` | Two real clipboard HTML pastes reach the canvas while first codec initialization is held. The two named rectangles appear in order with fresh IDs and no unrelated document changes. Malformed Figma markup inserts nothing. One real shortcut Undo removes only the second paste. |
| `stale-drop` | Hold delivery of the already committed IndexedDB document Blob. Drop an ordinary `.op`, then release the old result. The ordinary document remains the only saved document, the lease is cleared, and no stale fallback runs. |
| `prep-blocked-open` | Refuse both companion asset requests. Preparation is unavailable, both instantiation counters remain zero, and the ordinary `.op` picker and Save as still work. |

All saves in this replay are actual **File → Save as...** browser downloads.
Canonical comparisons exclude only `editorMeta`, with its Preserve flag
checked separately where expected. The replay does not claim a daemon
Save HTTP receipt. The checkpoints and download hashes are in
`receipt.json`, alongside synthetic `.op` files and selected screenshots.
The mock failure and delay hooks are test-only and do not replace product
input handlers, codec execution, ordinary file opening or serialization.

Scope limits: this does not measure browser performance or boot wire size.
Offline here means a previously prepared mounted tab, not a disconnected
first boot or offline reload. The network guard denies all further page
requests and the same-origin server is shut down, so even the real Blob
Worker cannot refetch the package. This is not a packet capture of worker
subtargets. A separate daemonless static-host
boot, clipboard priority inside a text field or Shader/preview, and
arbitrary fixture image/font fidelity are not certified by these lanes.
