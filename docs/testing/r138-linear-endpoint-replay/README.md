# R138 · Live Linear endpoint acceptance

This replay exercises the white Linear endpoint controls through the
actual browser UI. It uses both **1100 × 760** and **760 × 760** at DPR 2
and the editor’s real 100% zoom. It does not require a build in this
worktree. **The integrated endpoint package has not been tested in
this lane.**

[Measured Pen inputs and Copy fills](../r138-linear-endpoint-reference/README.md) ·
[R135 paint model](../r135-gradient-handles/source-audit.md) ·
[Pre-endpoint transport control](predecessor.json)

## What the candidate checks

- Open the actual first Linear Fill popup by clicking the rendered
  Inspector thumbnail. The scratch fixture has a single editable,
  unrotated 68 × 22 Path with explicit `boxGeometry`, the reference two
  stops, and white endpoints at `(0,0) → (68,0)`. Use the two real pixel
  marks to recover CSS and device phase after a trusted middle pan.
  Verify the artwork, pointer targets and tilted grips stay left of
  the actual popup at both widths. The scene behind the right chrome
  is never used as the witness.
- Compare real fractional pointer events and authored endpoints. At
  `4.75` CSS px on either side of the Path’s top, center and bottom Y,
  both white grips must snap. At `5` they must land freely. Also check
  the R135 `(86,19) → (86,22)` probe and the free start/end poses
  `(-17,-15)` and `(86,31)`. The original Path, opposite endpoint,
  ordered stops and all other authored nodes remain unchanged.
- Turn off **Snap to objects** using the real canvas Settings menu.
  Leave **Snap to pixel grid** and **Show pixel grid** checked. Repeat
  the measured off runs, including the fractional center controls,
  and restore object snapping. A drag on the white guide midpoint
  must leave the document unchanged. Its popup and selection outcome
  is recorded separately. This is not a colored stop or interior
  insertion gesture.
- Observe both visible white grips while held, including the fixed
  opposite grip. Sample the live underlying gradient at device-pixel
  centers, excluding the line, white/colored controls and connectors.
  Compare it with the independent normalized-box raster oracle and
  reject a fixed paint or a physical-grip shader. The held preview
  must not appear in the authored document.
- While still holding the dragged start at `(-17,-15)`, send Escape.
  It must finish that pose, close Linear and keep the Path selected.
  Send six further trusted held moves to `(-30,-25)`, then release.
  Neither paint nor the authored pose may follow that extra motion.
  Send one Undo and one Redo and check both exact documents and
  sampled paint. Readback is through the scratch daemon's normal
  document/selection synchronization, not a test setter.
- Use **File → Save** on the managed scratch document and require
  HTTP 200. Check the actual browser payload and disk bytes for
  operator degrees at f64 precision, the normalized center and length,
  and unchanged stops and node. Open those same saved bytes through
  **File → Open File** in a fresh profile and daemon that first loads a
  different starter. Check trusted chooser events, unchanged starter
  bytes, the same device samples and an actual **Save As** download
  with the exact canonical fill. File metadata is compared separately
  from authored scene content.

The comparison does not infer X snapping, modifier, transform, mask,
different zoom, native OS input or rotated colored-grip hit parity.
The R136 stop editor remains a separate replay.

## Run against the finished release

From the repository root with Node 22+ and Chrome installed, set
`PACKAGE` and `WEB_SERVER` to the coordinator’s matching release
artifacts. The package must contain the real `op_host_web_bg.wasm`.
If needed, set `OPENPENCIL_CHROME_BIN` to the installed Chrome binary.

~~~sh
OUT="$(mktemp -d /tmp/op-r138-live.XXXXXX)"
node --test docs/testing/r138-linear-endpoint-replay/model.test.mjs
node docs/testing/r138-linear-endpoint-replay/replay.mjs "$OUT/check" "$PACKAGE" "$WEB_SERVER"
~~~

Pass `wide` or `narrow` after the binary path to run one viewport.
The output directory must be new. Each case uses an OS-selected
loopback port and a disposable browser profile and daemon document.
The browser verifies the served Wasm hash. Only allowlisted same-origin
static, scratch document/selection and actual file routes are admitted.
No public Pen, credential, remote service or shared preview is involved.
Receipts and full-resolution screenshots stay under `$OUT/check`,
including the last attempted stage if an assertion fails.

## Verified before integration

The Node tests check the measured matrix, f64 readback, and pixel
oracles. The older R137 Wasm ran the wide baseline, real popup, object
Settings and bound Save, with no visible white grips. Its first cold
attempt reached the chooser but did not complete raster registration.
After the cold harness was corrected to wait for the actual starter
and use the isolated R137 picker allowlist, the available R136 release
with placed rendering and no endpoint editor ran the complete negative
control in Chrome 158 at both widths.

The predecessor accepted the trusted quarter-pixel route ending at
`(86,17.25)` Path-local without moving the original endpoints or
changing the Path. Both baseline Save calls returned 200. The two
cold File Opens and Save As exports retained the exact baseline bytes
and all 35 sampled RGB triplets per viewport. This verifies the
replay’s transport and witness, **not** positive endpoint behavior.
Pass `both r136-control` to replay that exact predecessor package, or
`wide r137-control` if the older R137 artifact is available. Candidate
mode refuses those known predecessor hashes.
