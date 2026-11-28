# R100 professional camera zoom

The professional editor now uses adjacent zoom stops. The step buttons, menu and shortcuts share the same camera action. An exact preset or step holds the artwork at the measured working-band centre. Wheel zoom remains anchored to the pointer and is allowed the same range. Its sensitivity and input classification are unchanged. Preview and non-professional surfaces retain their own camera rules.

## Reference versus local baseline

Trusted pointer and keyboard events on a fresh anonymous [Pen editor](https://app.pen.dev/) on 2026-11-28. Chrome windows were 1298 × 1029 and 1024 × 768 CSS pixels, both at DPR 2. The network was cut before authoring a synthetic 22 × 14 magenta witness. Use the [two-window metrics](reference.json) and [actual floor geometry](floor-proof.json) to reproduce the assertions.

| Action | Pen | Previous OpenPencil |
| --- | --- | --- |
| Repeated plus from 100% | 200, 400, 800, 1600, 3200, 6400, 12800, 25600, then stays | Proportional steps, capped at 800% |
| Repeated minus from 100% | 50, 25, 13, 6, 3, 2, then stays | Proportional steps, capped at 10% |
| Drag 30 × 20 CSS pixels at the floor | 1500 × 1000 document units, so the minimum is exactly 2% | 300 × 200 document units at 10% |
| Plus / minus above 100% but below 200% | 200% / 100% | Proportional |
| Plus / minus below 100% but above 50% | 100% / 50% | Proportional |
| Fit 22 × 14 witness, wide / compact | 5300% / 4055% | 100% / 100% |
| Fit selected witness with Inspector, wide / compact | 4259% / 3014% | 800% / 800% |

Even opposite wheel deltas that both still display `100%` produce different next stops. The step takes the actual scale, not the rounded label. The 256× endpoint uses the compact `25600%` label. At the low end a rounded percentage alone cannot distinguish 2% from the 1/64× point of a pure binary ladder.

The actual artwork displacement recovers the anchor below, in CSS pixels. Both a 100% → 200% button step and the exact 200% preset were probed. The vertical axis uses the entire stage midpoint. The working width starts after the tool rail and ends before the Inspector. The short Scale Inspector still reserves camera space, independently of the floating dock. Explicit Fit uses 40 px of padding on each side of that band. Automatic initial-fit and the separate presentation camera are not changed by these measurements.

| Rails | Pen wide | Pen compact |
| --- | --- | --- |
| Sidebar and Inspector closed | (675.5, 514.5) | (538, 384) |
| Sidebar open | (868.5, 514.5) | (731, 384) |
| Inspector visible | (561, 514.5) | (423.5, 384) |
| Scale Inspector | (561, 514.5) | (423.5, 384) |

Pen's menu and buttons were reproducible in the anonymous Chrome session. Its displayed Cmd +/- shortcuts were not reproduced by that runner and are not claimed as verified Pen physical key parity. The OpenPencil browser replay tests an actual Ctrl+- command, real geometry and Undo at 2%, visible artwork at 256× and a byte-equivalent authored document after camera and selection operations.

## Verified OpenPencil build

Source `b597ef2ad`, Wasm SHA-256 `f08e3568db472a9369c0c3d504b908126df76c8e4bf7e2fd0badb9a90fd0fceb` (6,241,681 bytes gzip, zero `env.*` imports). The two browser lanes passed all stops and Fit values, with a largest measured anchor error of 0.5 CSS px. The drag at the floor produced 1500 × 1000 and one Undo restored the original. Both checked 20 × 20 device-pixel areas at 256× were entirely artwork. See [wide receipt](openpencil-wide.json), [compact receipt](openpencil-compact.json), [Pen at the floor](pen-floor.png) and [OpenPencil at the ceiling](openpencil-25600.png).

The R94 dock, R95 Move alignment and R96 grid regressions passed against the same build. Four trusted presentation lanes passed the R87 comparison with normal and reduced motion. The existing R15 Shader/SVG Play ownership replay passed three A → B → A trials with no duplicate frame submissions and no idle submissions after closing Play. The pinned bundle was promoted to the existing local daemon and a cold browser fetched it. The preview project hash was unchanged. See the [promotion receipt](preview.json).

## Replay

Use the fixed workspace `target`. Pass the already built package to the replay. It starts scratch daemons on ephemeral ports and opens disposable Chrome profiles. It does not write the preview project or reuse port 4310.

```sh
node docs/testing/r100-zoom/pen-reference.mjs target/pen-alignment-r100/pen/wide wide
node docs/testing/r100-zoom/pen-reference.mjs target/pen-alignment-r100/pen/compact compact
node docs/testing/r100-zoom/pen-floor.mjs target/pen-alignment-r100/pen/floor
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r100-zoom/replay.mjs target/web-package target/pen-alignment-r100/replay verify
```
