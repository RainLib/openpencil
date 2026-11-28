# R114 · Escape during a held Move multi-selection

Pen deselects immediately for both kinds of held drag. **Blank translation keeps following the mouse, while a corner resize freezes at its last pose.** Neither jumps back. The held pointer still owns the eventual release. One Undo restores both original nodes without selecting either one.

## Measured in Chrome

The runs used anonymous, disposable Pen documents with the [R107 rectangle pair](../r107-move-selection/rectangles.op), at 1298 × 1029 and 820 × 900 CSS px, DPR 2, dark, and 100% zoom. The starting author values were A `[-196,-132,100,60]` and B `[-65,-52,58,40]` in `[X,Y,W,H]` order. There are no nested or rotated targets. Pen loaded the same deployment as R107/R109 (`dpl_HywFDUNmm7E3PCqzU4MWbiTngjWU`) and went offline before creating either rectangle. Chrome `158.0.8127.37` delivered trusted inputs in all lanes.

The first held sample moved `(+35,+22)` in both widths. With the mouse still down, the test pressed Escape, sampled before another pointer event, then moved to `(+60,+42)` relative to the original down point. Ordinary release and real focus loss were run separately.

| Witness | Selection and live chrome | Author geometry after release |
| --- | --- | --- |
| Pen blank translation + Escape | `2 → 0` at Escape. The union/chip already hide during translation. The art holds its current pose at the key, then follows farther on the held mouse move. | A `[-136,-90,100,60]`, B `[-5,-10,58,40]`. One Undo restores the exact original nodes, still with selection 0. |
| Pen bottom-right resize + Escape | `2 → 0` at Escape. The blue union, four white cores, and chip disappear while the resize cursor stays until pointer up. Additional held motion does not move the art. | A `[-196,-132,119,71]`, B `[-40.74074074074076,-37.33333333333333,69,47]`. One Undo restores the exact original nodes, still with selection 0. |
| Pen ordinary release | Selection stays 2. Both intents track the full final delta. | Translation matches the Escape translation. Resize instead reaches A `[-196,-132,132,81]`, B `[-23.412698412698404,-24,76,54]`. Both ordinary edits undo once. |
| Pen press, Escape, then move | With no motion before Escape, it clears selection and later held motion never starts a translation or resize. | Neither rectangle changes. A separate blank click also clears without editing, on release. |
| OpenPencil R109 package + Escape | At both widths and for both intents, it drops the painted draft at the key and retains the pair. | No author edit or document-version change at either the key or release. Ordinary release at the same coordinates commits and undoes as expected. |

Before and during each Pen drag the pair shown in the Inspector read `Mixed` in the four geometry fields. Immediately after Escape, after further motion, after release, and after the first Undo, the primary lane observed **no X/Y/W/H fields**. Nothing clicked or reselected between down and release or between release and Undo. A repeated release lane explicitly reselected A and B individually, verified the four editable Inspector fields for each against Pen’s real Copy as JSON payload, and read the unrounded author values from that payload. After the primary one-Undo snapshot the same readback checked the full restored nodes. The readback does not prove when Pen updates its internal author state during capture. Paint and absent fields are reported as such. The anonymous clipboard seam captured in browser memory only.

For the blur control, switching to a second tab generated a trusted window `blur` and no pointer up or cancel. Pen still showed the held paint after refocus and applied the current draft on a later ordinary mouse up. Under the same real blur the existing OpenPencil package discarded the draft and kept both selections, with no author change on mouse up. A separate CDP touch-cancel control produced trusted `pointercancel` and no release for touch, but touch had not armed either Pen Move drag. It does not establish Pen’s behavior for an OS-cancelled mouse drag. OpenPencil’s real blur and native cancellation paths retain their existing discard behavior.

The baseline loaded the same existing R109 Wasm `d056a968d866f5c277158141571ca17125b755913b15bf2c44add209d6fca281` and JS `6d00a5236d0158ba1231b7543cec73099e5524c1aa1600f6342b00907bdcbd1d` in both private Chrome/daemon lanes. Each daemon served on an ephemeral loopback port with a new copy of `rectangles.op`; the fixture bytes, served package bytes and actual browser request were checked. There was no access to 4310, the user's Pen document or a model provider.

[Raw phase receipts, trusted event timelines and the decisive original PNGs](witness.zip)

## Source change

The shared Move capture explicitly owns the intentional Escape deselection. It can only use the same frozen targets while the selection is empty and the original viewport, page, tool, mutation gates, document identity and roots still match. A started blank translation can keep updating its draft. A resize keeps its last draft and modifier state. If nothing had started, the released gesture is empty. The key does not author geometry, save, push history, or recreate a cleared selection. Actual release writes a change once, from an empty-selection history snapshot, and drops the retained resize cursor without waiting for another pointer move. True cancellation still discards the draft. Normal taps, ordinary release, Scale and composer routing stay on their prior paths.

The comparison is scoped to the professional pointer canvas and the R109 capture. It does not claim Pen parity for generic selected-node drags, other Pen handles, rotated/nested nodes, touch or native-window paint. The R109 archived candidate replay still asserts its original Escape behavior. Use this replay for the new contract.

## Reproduce and verify

Run from this checkout. `BASE_PKG` is the existing R109 package above. `DAEMON` is the existing `release/op-host-web-server`. No replay creates a Rust package.

```sh
proof=$(mktemp -d /tmp/r114-held-move-escape.XXXXXX)
node docs/testing/r114-held-move-escape/pen-reference.mjs "$proof" wide
node docs/testing/r114-held-move-escape/pen-reference.mjs "$proof" narrow
node docs/testing/r114-held-move-escape/replay.mjs baseline "$proof" "$BASE_PKG" "$DAEMON" \
  d056a968d866f5c277158141571ca17125b755913b15bf2c44add209d6fca281
```

Both Pen lanes and both pinned baseline lanes ran in the worker. Changed-file `rustfmt --edition 2021 --config skip_children=true --check`, `node --check` for the three replay files, `git diff --check`, `bash tools/check-file-line-cap.sh`, `bash tools/check-widget-boundary.sh` and the duplication ratchet also passed. The ratchet used this child’s sources with a read-only path to the existing, matching Jian gitlink because setup was skipped.

Run these in the build-owning checkout against a package built there, using its fixed target. `CANDIDATE_SHA` is the exact SHA-256 of that package’s `op_host_web_bg.wasm`. The candidate replay checks paint and unchanged document/version before release, one Undo without reselection, existing tap thresholds, real blur (including blur after Escape), return-to-origin, and actual File → Save bytes through an independent reopened daemon. The worker did not run Cargo, build the changed source, or execute those candidate lanes.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib selection_move
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib move_selection_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib r110_native_backspace
node docs/testing/r114-held-move-escape/replay.mjs candidate "$proof" "$CANDIDATE_PKG" "$DAEMON" "$CANDIDATE_SHA"
```

The build-owning checkout later ran the candidate replay against Wasm
`8ec92e18270880040b4eaea0cf8319ec79018fa2ab28bbc3d36915aabc8f93ca`.
All 11 control combinations at each viewport passed, including both
after-Escape cancellation controls, the one-Undo empty selection, and each
private file save and cold reopen. Eight focused core and eight focused
Native gesture tests also passed. The resize freezing and held translation
are available to try on the Move witness page of the independent 4312
preview. [Integrated browser receipt](../r115-canvaskit-bridge/integrated-observed.json)
