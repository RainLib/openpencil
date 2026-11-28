# R135 · Pen Web’s on-canvas Linear handles

Pen’s two white grips move the gradient’s **endpoints**, not its stops. The
guide’s midpoint is not a translation control. At the same horizontal
position, a press inside the painted Path inserts a color stop. Both
endpoint moves write values the current OpenPencil Linear fill cannot
store losslessly. A stop-only canvas edit is a useful independent slice.

[Machine receipt](evidence.json) · [Source audit and next slices](source-audit.md)

## What opens, closes and accepts input

The witness is the actual imported **Path**, not a Rectangle fallback.
Its local Inspector reads X `22`, Y `98`, W `68`, H `22`, rotation `0°`.
The trusted file chooser loaded the unmodified 1,144-byte R122 SVG.
Each case started in its own signed-out `untitled.pen`, at 100% and
DPR 2, in Chrome 158.0.8127.37. The left sidebar was folded to keep the
Path uncovered, and the 760 px lane required expanding the initially
folded Inspector. The 1100 px lane opened with the full Inspector.
[Authored SVG](../r122-svg-import-reference/r122-editable-import.svg)

| Action | Path selection | Linear editor and on-canvas guide |
| --- | --- | --- |
| Direct-select the gradient Path | Kept | Ordinary blue selection outline with no white grips |
| Click the Linear Fill swatch | Kept | The Gradient editor, white guide/grips and separate colored stop grips appear together |
| Open a stop’s color picker | Kept | Guide still visible at 1100. The nested picker physically covers the sample at 760 |
| Escape from nested color | Kept | Only the nested picker closes. The guide is visible again at both widths |
| Escape from Gradient | Kept | Gradient editor and guide close. Ordinary selection returns |
| Click the Inspector’s Path name, or fold its card | Kept | Gradient editor and guide close. Reopening the card does not reopen the editor |
| Click unobstructed empty canvas | Cleared | Gradient editor and guide close |

The white endpoint grips are at the Path’s **top** edge in this fixture.
It is not a geometrically centered default ramp. These are the CSS pointer
coordinates actually probed, not guessed centers of the painted glyphs.

| Probe | 1100 × 760 | 760 × 760 | Actual input result |
| --- | --- | --- | --- |
| White start / end | `(468,403)` / `(536,403)` | `(298,403)` / `(366,403)` | Both advertise `grab`, and each drags independently |
| White guide midpoint | `(502,403)` | `(332,403)` | `default` cursor. Press/drag deselects and closes the editor without a fill or layer edit |
| Painted interior under midpoint | `(502,414)` | `(332,414)` | `copy` cursor. Drag inserts an interpolated stop and moves it along the ramp |
| First / last colored grips | `(468,421)` / `(536,421)` | `(298,421)` / `(366,421)` | Both advertise `grab`. The first tested by dragging 17 px right to 25% |

On the sampled horizontal sweeps the white grips still showed `grab` at
both ±10 px and no longer at ±12 px. That is a hover boundary on this
witness, not a measured radial or diagonal hit shape. The receipt keeps
the vertical probes and the distinct colored-grip sweeps. Hovering the
painted interior shows a temporary colored stop at the projected
position. Hovering the white midpoint itself does not, and moving
away removes the preview without changing the two stops.

The Lifecycle crop rows are 1100 and 760. Columns show selection, open
editor, the interior hover preview, Escape from nested color, Escape
from Gradient, and an actual blank-canvas dismissal. These are unscaled
pixels from the guest.
[Lifecycle crops](lifecycle.png)

## Exact rich Copy readback

Each row starts with a fresh import. A trusted secondary canvas press
and the real **Copy** item produce the app’s HTML clipboard item inside
the disposable tab. Decoding its node carrier gives the same selected
Path ID within each edit, with the same geometry. The baseline fill is
enabled Linear with `rotation: -90`, `center: {y: 0}`, `size: {height: 1}`,
and stops `#08bb68 @ 0` and `#d92bfc @ 1`. Missing `center.x` in the
baseline and `center.y` in the near-edge end drag behave as `0.5`,
not zero. [Published .pen gradient contract](https://docs.pen.dev/for-developers/the-pen-format)

| Separate gesture at 100% | Emitted rotation | Raw center | Raw `size.height` | Measured consequence |
| --- | ---: | --- | ---: | --- |
| Start `(-17,-15)` CSS px | `-118.61045966596521` | `{x:0.375,y:-0.3409090909090909}` | `1.4238595552433715` | Start at Path-local `(-17,-15)`. End still `(68,0)` |
| End `(+18,+19)` CSS px | `-128.33334010909863` | `{x:0.6323529411764706}` | `1.6122905969018524` | Start still `(0,0)`. End landed at `(86,22)`, 3 px below the pointer’s Y |
| End `(+18,+31)` CSS px | `-138.09097000354052` | `{x:0.6323529411764706,y:0.7045454545454546}` | `1.8934144181717791` | Start still `(0,0)`. End landed freely at `(86,31)` |
| Guide midpoint drag `(+13,+21)` | `-90` | `{y:0}` | `1` | No edit. Reselecting for Copy produces the baseline exactly |
| Interior midpoint drag `(+13,+21)` | `-90` | `{y:0}` | `1` | Appends `#7173b2 @ 0.6911764705882353` to the wire. The sorted Inspector displays 69% |
| First colored grip `(+17,0)` | `-90` | `{y:0}` | `1` | Moves only the first stop from `0` to `0.25`, keeping its color |

Both widths produced those same values. The end poses are evidence for
one near-edge landing and one free landing, not a generalized snapping
radius or modifier rule. Throughout the white-grip edits, the real UI
retained Path name, X/Y, W/H, node rotation, node/fill opacity, and the
two stop positions, colors and alpha fields (`0% / 08BB68 / 100` and
`100% / D92BFC / 100`). The paint updated while still held.
[Gesture crops, rows 1100 and 760, columns in table order](gestures.png)

Escape after release closed the editor without reverting the edit. A
separate attempt sent Escape while the start drag was still held at its
final position. The editor closed and that pose survived mouseup.
One Undo restored the exact baseline Copy and one Redo restored the
edited Copy after the white-grip, colored-grip and inserted-stop drags.
Undo with the Gradient editor left open also restored the original ramp
and kept the editor open. After the **no-edit** midpoint attempt the
first Undo instead removed the previous import, and Redo restored it.
That is distinct from an Undo that loses an actual gradient edit.

## Strongest constraint for the renderer

After the start drag, at local `(30,17)`, Pen painted RGB `200,54,240`.
The normalized-box model predicts `201,54,240`. A linear shader defined
by just the two CSS-pixel grip positions predicts `134,100,193`. Across
five interior samples at both widths, the maximum channel error was
**1** for normalized-box projection and **66** for the physical-endpoint
projection. Storing a movable line is not sufficient if rendering
keeps evaluating its slope in document-pixel space.
[Samples and local audit](source-audit.md)

## Reproduce without a project, account or build

~~~sh
OUT="$(mktemp -d /tmp/op-r135.XXXXXX)"
node docs/testing/r135-gradient-handles/probe.mjs "$OUT"
node docs/testing/r135-gradient-handles/summarize.mjs "$OUT" "$OUT/compact"
~~~

Pass `wide` or `narrow` and a comma-separated subset such as
`lifecycle,start,center,fillCenter` to `probe.mjs` for a shorter trial.
The complete summary requires both widths and all nine cases. Source
and raw screenshots can stay in the disposable output directory. No
local app, shared preview port, native build, Pen model access, login,
remote write, or system clipboard was used. The network allow-list
permits only the public static editor boot. The profile goes offline
before import and UI input, and the receipt recorded zero delivered
application or provider requests. [Probe](probe.mjs) · [Verifier](summarize.mjs)

This contract is for one editable, unrotated imported Linear Path at
100%. Other zooms, transformed objects, multiple fills, radial/angular
geometry, keyboard movement of on-canvas grips, active drag followed
by additional pointer movement after Escape, and modifier snapping are
not established here.
