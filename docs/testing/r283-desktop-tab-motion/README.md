# R283 · Desktop document tab motion

## Pen 1.2.27 evidence

This extends the [R282 strip evidence](../r282-desktop-tab-strip/README.md).
Both packed members were read by their ASAR directory offsets and matched
against their own integrity records. No Pen window was opened.

| Packed member | Length and SHA-256 |
| --- | --- |
| `out/editor/assets/index.js` | 11,177,087 bytes · `78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6` |
| `out/editor/assets/index-oMsH8rF2.css` | 258,836 bytes · `94d45ad749d08d9e8355c2f2deff85af3bc1cf16352e90ffd4629df6d261fb49` |

In the JavaScript member, bytes 11,152,918–11,153,088 identify the raised
tab, four CSS-pixel threshold and 150 ms duration. Bytes
11,155,026–11,157,854 show the horizontal slot measurements, edge crossing
of neighbor midpoints, immediate pointer-follow, capture/cancel paths and
the settle callback. That callback updates local order and sends stable ID
and destination index to the main process only after its timer. The
primary-down activation is independent of accepting the drag. Another tab
can activate while settling, but cannot start a second drag during that
transition.

The stylesheet resolves the transform transition to 150 ms with
`cubic-bezier(0, 0, .2, 1)` (member byte offsets 11,348, 126,813 and
127,860). At half the elapsed time it has covered about 83.9% of its
displacement. That differs from linear interpolation and from the usual
polynomial cubic ease-out.

## Native behavior

- The native press still activates the real tab before moving it. The
  horizontal threshold is four logical points. Once crossed, the floated
  tab follows the pointer, clamped to the content extents. Neighbors start
  easing when the floated edges reach their midpoints.
- Distances come from the active strip's unclipped slots and measured gap.
  Neighbors yield the dragged tab's full width plus the gap. The dragged
  tab settles by the sum of the crossed tabs' spans. The press remembers
  the row's scroll offset so scrolling mid-gesture does not detach it from
  the pointer. Paint, pointer targets and AX bounds use the same projected
  slots and clip. Home, New, Git and Import do not shift with the tabs.
- Release accepts the drop, eases the dragged tab into the slot, then
  updates window order by stable identity. The handoff leaves scroll and
  canvas unchanged. A same-slot release also settles, but does not reorder.
  During settle a physical click targets the painted position and can
  activate another document. A resize or a real slot-list mutation
  finalizes an already accepted drop before changing the geometry or list.
- Escape, focus loss, cursor loss, resize or an unrelated tab switch before
  release cannot commit a reorder. Reduced motion keeps pointer-follow and
  stable-ID reorder but snaps neighbor displacement and completes a release
  without a timer. The existing OpenPencil window clock stops requesting
  tab frames once the strip is stationary.

The packed Pen evidence does not measure OS event delivery, frame cadence,
automatic scrolling on a live drag, or behavior with OS Reduce Motion.
OpenPencil compensates explicit strip scrolling and retargets reversals
from the current displacement over 150 ms. The browser's interrupted CSS
transition timing and post-release actions that change the slot list were
not matched in a live Pen session. Native focus/cursor loss and resizing
cancel an unaccepted drag through the events the desktop host receives.
The windowless tests do not establish platform-specific capture delivery
or VoiceOver behavior. Pen's workspace-folder icon menu remains outside
this motion change.

## Replay

The native document-tab tests exercise the desktop input and scheduler with
explicit fixed host timestamps. They check the threshold, painted coordinates
on input and at 75 and 150 ms, both clip edges and scroll compensation,
cancelled and accepted gestures, Home/New, reduced motion, unchanged source
bytes and canvas, and the absence of a scheduled wake after settling.
The same test can optionally write real Skia frames at DPR 2 and check that
all changing pixels stay above the canvas and that the settled and later
idle frames match. This does not open an OS window or render its traffic
lights. The fixture uses three disposable local copies of a synthetic
rectangle document.

Run in the integration worktree with its existing Cargo target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib top_bar
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib top_bar
OP_R283_OUTPUT="$PWD/target/pen-alignment-workspace/r283/native" bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop document_tab -- --test-threads=1
node docs/testing/r283-desktop-tab-motion/verify-frames.mjs target/pen-alignment-workspace/r283/native
```

## Integration result

The fixed-target integration run passed 69 shared UI, 17 native-host and 41
desktop document-tab tests. The synthetic document uses a canonical fill so
it does not trigger the legacy-file dialog. The clock assertions separate
the strip's own deadline from unrelated background jobs, and the pixel replay
captures text-cache warmup before the steady rest frame.

In the 1280 × 1130 DPR 2 Skia replay, all five motion comparisons changed
pixels, and the lowest changed device row was 79. The canvas and panels did
not change. The finished and idle frames were byte-identical. See
[rest](rest.png), [release at 75 ms](drop-half.png), [settled](finished.png),
and the [pixel receipt](pixels.json).
