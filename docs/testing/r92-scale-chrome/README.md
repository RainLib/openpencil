# R92 · Floating selection toolbar in Scale

Trusted Chrome pointer and keyboard input reproduced R89 with two selected root rectangles at 100% in dark mode and a collapsed sidebar. The Chrome profiles, working documents and loopback ports were disposable. The shared preview on port 4310 was not used.

| CSS viewport (DPR 2) | Old OpenPencil rail `[x, y, w, h]` | Anonymous Pen bright pixels, Move / Scale | OpenPencil baseline bright pixels, Move / Scale |
| --- | --- | --- | --- |
| 820 × 900 | `[97.5, 68, 396, 36]` | 0 / 0 | 3,915 / 3,956 |
| 1298 × 1029 | `[336.5, 68, 396, 36]` | 0 / 0 | 3,915 / 3,956 |

- **Feature scope.** Anonymous Pen had six named alignment actions in the **Move Inspector** at y129, with no separate rail in this band. Clicking Align left aligned the second rectangle and one keyboard Undo restored it. Pressing K with the same two selected layers exposed `189`, `120`, and the selected `1x` factor. The Move alignment actions were absent from both the Scale Inspector and Chrome's accessibility tree. This observes only the anonymous web editor in these two viewports.
- **OpenPencil baseline.** The rail really dispatched in Scale. A trusted click at `[117.5, 86]` narrow or `[356.5, 86]` wide changed Group B's authored x from −89 to −220. The former rail and its outline changed 58,552 physical pixels versus the clear canvas crop at each size. The baseline also passed Move Align left, K/Enter 2x Scale, and one Undo/Redo per action, checking the daemon document including unselected witnesses. Bundle SHA-256 `ac90859aa17d9faa07ff3e18648f5cfc6e8aeb9f32b826e8f4aa49c18ffe6271`.
- **Fix.** The shared `AlignToolbar::for_canvas_region` returns no widget during Scale. Both hosts' paint, hover, and press paths use that constructor. The whole card goes away, including its distribute and Boolean slots. This does not gate the underlying commands, context-menu Boolean eligibility, or the Move toolbar. The Move Inspector for this OpenPencil fixture does not duplicate the rail's controls, so removing the rail there would remove the tested alignment entry point. Moving those controls into the Inspector for full Move visual parity is outside R92.
- **Accessibility.** The floating card already had no AX/DOM-mirror nodes. No new target or keyboard route is needed to hide it. The replay checks the former bounds and Chrome AX, then exercises the still-accessible Scale textboxes, real K-to-IME focus, Enter back to Move, and keyboard history. It does not claim Move rail keyboard accessibility that the baseline did not have.

## Replay

Run from the checkout containing this test. `OPENPENCIL_REPLAY_DAEMON` and the bundle path may point to the existing fixed artifacts in the parent checkout. The reference goes offline after loading the disposable anonymous editor.

```sh
proof=$(mktemp -d)
node docs/testing/r92-scale-chrome/replay.mjs reference "$proof/pen"
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r92-scale-chrome/replay.mjs baseline target/web-package "$proof/baseline"
# After the parent rebuild includes R92, use the candidate package with the same daemon.
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r92-scale-chrome/replay.mjs verify target/web-package "$proof/verify"
```

`verify` requires the old footprint and outline to match a clear canvas crop byte-for-byte, a click there to clear selection without editing the document, and the rail to return on Move. As a negative control, it rejected the untouched package at the pixel assertion (58,552 changed, expected 0). The worker ran the anonymous reference and read-only baseline replays at both sizes, the existing R89 CanvasKit replay at both sizes, `node --check`, direct `rustfmt --check`, `git diff --check`, and `bash tools/check-widget-boundary.sh`. The candidate browser replay and the Rust test `cargo test --locked -p op-editor-ui --lib scale_hides_the_floating_toolbar_until_move_returns` are for the parent integration. Native paint/input share the same gate but were not run by this worker.

The parent published a package where both sizes returned **0** changed pixels in the former Scale footprint. An actual click there cleared selection with no document edit, and Move restored the old rail. The focused shared Rust test also passed. [Published package and matched composer evidence](../r94-bottom-dock/evidence.json)
