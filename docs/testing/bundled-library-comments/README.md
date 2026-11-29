# Bundled library comments

This extends the regular desktop workspace opened by **File → Open bundled library** in [R238](../bundled-library-review/README.md). The rail's Comments button now opens **Local comments** on the right. It uses the existing canvas pin, draft, post, reply, address, archive, delete, and Open/Resolved routes. Nothing in this lane enables Comments on a share snapshot or grants a collaboration role. Left Chat, history, and the real provider/model/status gates are independent of right Comments. Source Save, canvas writes, instance insertion, and agent apply remain denied on the library.

## Storage and recovery

- Trusted `BundledLibraryId::Starter` binds `openpencil-starter` in a versioned `bundled-comments-starter.json` under the current desktop app profile. The catalogue, not document contents, chooses both. Opening an empty store creates no sidecar. A different profile or an ordinary tab never mounts those threads.
- Accepted posts are limited to a 256 KiB file, 128 threads, 32 messages per thread including the first, and 8 KiB of UTF-8 per message. The reader validates the envelope, anchors, thread IDs, and authors. A pin on expanded component content falls back to its authored ancestor. Existing comment rules govern the thread lifecycle. Only the local “You” author is persisted, with no account name or ID.
- A new edit saves on the desktop loop using a private sibling temp, file sync, and atomic replacement. Existing non-regular or symlinked profile entries, malformed content, and a changed on-disk baseline are not overwritten. The baseline check is best effort, not a multi-process lock, merge, or sync protocol.
- Load failure keeps last-known-good threads readable if available but denies further edits until Refresh succeeds. Save failure keeps the edited buffer and tab mark, shows the failure, and lets the user Retry or explicitly discard on close. Switching tabs parks the buffer and its binding without marking the design document dirty. Unposted drafts are session-only, including when switching between right comment input and the left composer.
- Sidecar threads and drafts never enter the bundled asset, canonical document, design undo history, `.op` Save As, or the narrowed agent/MCP snapshot. Save As still opens an ordinary editable copy. There is no remote thread sharing, presence, user identity, or model entitlement implied by this local provider.

## Verification and integration

This worker ran standalone `rustfmt --check` on changed Rust files, `git diff --check`, and a static asset comparison. The starter asset is byte-identical to R238 with SHA-256 `547f9c1a0c7727442d683cca9fcd2388ca41f92ae10a43bf36472d1bd451cc80`. No Cargo, native GUI, package, preview, or user-profile writes were run in the child worktree. The following tests are included for the coordinator's existing fixed Cargo target.

| Package | Test filter | Coverage |
| --- | --- | --- |
| `op-editor-core` | `bundled_comment` | Real GUI transitions through isolated authority, policy denial, limits, and no document/history/snapshot leakage |
| `op-editor-ui` | `bundled_comment` | Rendered popover hit regions for address/archive and a scene-only descendant pinned to a real authored ancestor |
| `op-host-native` | `bundled_comment` with `gl-host` | Real rail and right dock at 1280×1130 and 40%, left history, independent input focus and model gate, pin, reply, and resolved-row read |
| `op-host-desktop` | `bundled_comment` | Scratch-profile reopen and isolation, rejection and cleanup, failed save/Retry/close behavior, tab parking, and editable Save As without local notes |

For a native window witness, launch the coordinator-built **debug** desktop with an absolute disposable `OPENPENCIL_DEV_PROFILE_DIR`. Do not sign in or use a personal design file. Open the bundled library, set zoom to 40% at 1280×1130, select Hand, and open Comments from the rail. Confirm the local-only label, Chat Sessions and composer are still present, and the real model gate is unchanged. Post a synthetic comment on an instance, reopen its pin, type a reply, focus Chat to test that typing does not alter the reply, then return to the thread, post, and resolve. Read it from Resolved, switch to an ordinary tab to check isolation, Save As to a disposable editable copy, and inspect the copy for absence of local notes. Cold relaunch the same profile to read the resolved thread and a second profile to verify its absence. Use only disposable sidecar corruption or temporary denial of writes to witness load error, dirty preservation, Retry, and close/discard behavior. No claim is made about Pen's reviewer permissions or remote collaboration.

### Integrated native evidence

`117526c99` passed 2 core, 1 shared UI, 1 native host, and 6 desktop
tests under the same Cargo target and built the debug desktop. The native
host exercised the full synthetic interaction at 1280 × 1130 and 40%.
The desktop tests opened a cold profile, exercised failed saves and Retry,
and confirmed that Save As does not copy local notes.

In the separate real macOS window at 1280 × 1130 and DPR 2, File → Open
bundled library selected the read-only tab and Chat. The five-tool rail's
Comment action kept Chat selected and mounted the right dock. Open →
Resolved → Open switched the actual accessibility tab and empty-state
label. AXPress delivery was background for those observed actions. The
real model send button was disabled in the disposable unsigned profile.
This [window capture](review-25.png) is at **25%**, not the host test's
40%. No full physical desktop note/relaunch sequence was asserted.

At raw capture row 1100 the right panel interior was RGB 39/39/42 in
both this witness and the supplied Pen screenshot. The unobstructed
canvas was RGB 24/24/27 here versus 245/245/245 in the reference. The
retained starter was one Field notes artboard, unlike the reference
catalogue. These are side-by-side panel witnesses, not full workspace
fidelity. The top-right commands, catalogue scale and palette remain
separate work.

For the later wide first-screen capture with the real component catalogue,
see [R249 at exact 40%](../starter-component-catalog/README.md).
