# R123 · Goodies Shader example insertion

This records the original R123 behavior. R128 extends selected-layer
application and removes the compact recentering workaround. [R128 evidence and replay](goodies-shader-selection-r128.md)

## Directly observed

On November 29, 2026, fresh dark Chrome profiles opened the public Pen
editor at DPR 2. Each profile showed Sign In and Not synced before any
edits. All pointer inputs were Chrome pointer events and the tile's captured
`click.isTrusted` was true. These were disposable drafts, not existing
documents. [Pen's documented actions](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies)

| Trial | Direct result |
| --- | --- |
| 1298 × 1029, empty canvas | Goodies at `(16, 66, 1266, 897)` (x, y, width, height), with two preset columns. Clicked the interior of **ASCII Echo → Shader only** at `(212.281, 621.286)`, away from the action menu. A single selected top-level frame appeared, with a frame icon and a seven-child subtree when expanded. The Inspector showed **512 × 288** at document **(-63, -144)**. On screen its selection started around `(612, 370)`, with centre near `(868, 514.5)`. The new Inspector covered its right edge. |
| 562 × 720, empty canvas | The Goodies toolbar button was not visible initially. Command palette → Goodies… opened it. Dialog `(16, 66, 530, 588)`, one preset column, two detail tiles per row. A trusted click at `(166.95, 549.148)` inserted and selected the same frame. The 512 × 288 badge was visible at 100% zoom and centred near `(500, 360)`. The Inspector was not visible in this capture and the sidebar and viewport clipped the frame. |
| 1298 × 1029, 50% zoom and pan | With one unrelated Rectangle **deselected**, Zoom Out and a Hand drag of `(+109,+90)` changed the camera before invoking Goodies. The frame arrived at document `(-281,-324)` with screen bounds near `(740,442)..(996,586)`. The camera stayed at 50%. One Undo removed only the example and left the unselected Rectangle. |
| 1298 × 1029, sidebar closed | The frame arrived at document `(-256,-144)`, screen centre near `(675,514.5)`. |
| Two selected Rectangles | The same tile closed Goodies and reported that it applied to two layers. Both original rows stayed selected. No example row appeared. |
| Hidden Rectangle selected via Layers | The layer-row eye control hid the Rectangle. After reselecting that row, the tile reported applying to one layer and left that same row selected. No example row appeared. This is a visibility check, not a lock check. |
| Locked layer | No lock action was found on the public layer row, its context menu or the Settings submenu. The command palette query `lock` returned only the two rotation commands. Could not create a genuinely locked selection in the signed-out UI, so its activation outcome is unverified. [Layer controls](https://docs.pen.dev/core-concepts/pencil-interface#layers-panel) |

In the empty-canvas trials, Goodies closed, `document.activeElement` became
`BODY` and **one Cmd+Z** left an empty canvas. Four successive interior
RGB comparisons of the authored area changed 170,979–172,493 bytes in the
wide normal-motion trial and 57,619–58,790 in the narrow one. Advancing
canvas pixels were also observed with the system's reduced-motion query
enabled, even though the reduced-motion gallery had no video elements.

The existing OpenPencil bundle (SHA-256 in the receipt) had the same
outer dialog bounds and column count. The existing category strip remains
OpenPencil-specific. Both real tile clicks kept the gallery open and left
the blank document unchanged. A separate owned synthetic frame confirmed
the existing CanvasKit renderer displays and animates the built-in
Iridescent Glass fill at both sizes. This did not exercise the candidate's
new activation path.

[Machine receipt and screenshot hashes](goodies-shader-example-r123.json).
Raw captures are in `/tmp/op-r123-goodies.scPNUK`. See
`final-wide/{tile-hover,after-d,undo}.png`,
`final-narrow/{tile-hover,after-d,undo}.png`, and
`final-local-baseline/{wide,narrow}/gallery.png`. Reference art and source
are not included in the repository or the product.

## Inference and implementation

The screen centre moved with the sidebar but stayed put through the
50% zoom-and-pan test while the document coordinates changed. This
suggests screen-space centring in the preselection canvas band to the
right of the tools, with no automatic fitting. It is not evidence of
Pen's internal algorithm.

OpenPencil uses the current canvas and camera to insert a 512 × 288 frame
with the clicked local SkSL preset and a local solid backing. The action
appends a fresh root, selects it and closes Goodies as one edit. At compact
widths OpenPencil's existing Inspector would cover the preselection
centre. In that case the example centres in the visible working band
without panning or zooming. This is a deliberate layout adaptation, not
a claim that Pen uses the same compact rule.

Only a genuinely empty **selection** gets Use Shader Example. An eligible
single shape still gets Add Shader Fill with the existing fill order,
parameters and selection intact. Ineligible or multiple selections
remain blocked, including locked and hidden layers. There is still one
keyboard and screen-reader action per preset. Existing hover-only
preview motion and its reduced-motion suppression are unchanged. The
inserted content follows the existing authored preset clock, including
Spark Burst's fixed authored sample.

## Coordinator verification

The focused shared Rust tests cover pointer activation at both widths,
pan and zoom, selection and one Undo/Redo, keyboard activation and
preservation of an existing empty frame, ineligible selections, the
selected fill path and hover-only motion. The worker made no build or
Cargo invocation. Run in the integration worktree's existing target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib goodies_tests
```

Run the isolated browser replay with the candidate's already-built
server and CanvasKit bundle. It creates empty scratch files and fresh
Chrome profiles on OS-assigned loopback ports. It verifies wide and narrow
pointer clicks, a selected authored frame, editor focus, remaining live
motion, File → Save with HTTP 200, one Undo and cold reopen in a fresh web
server and Chrome profile. Use `--baseline` with a pre-R123 bundle. The
existing R91 replay also checks selected-shape fills, edits, keyboard and
Undo in both motion modes.

```sh
r123_out=$(mktemp -d)
server=/absolute/path/to/op-host-web-server
bundle=/absolute/path/to/web-package
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/goodies_shader_example_replay.py \
  --daemon "$server" --bundle "$bundle" --out "$r123_out/normal"
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/goodies_shader_example_replay.py \
  --daemon "$server" --bundle "$bundle" --out "$r123_out/reduced" --reduce
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/goodies_shader_tiles_replay.py \
  --daemon "$server" --bundle "$bundle" --out "$r123_out/selected-and-keyboard"
```

## Integrated result

The staged release (`f9fb17268` + `ed345e376`) passed both viewports at
DPR 2 in Chrome. The same trusted click on the old package left the
dialog open and authored nothing at either width.

| Viewport | OpenPencil selected frame on screen | Changed RGB bytes inside authored area, normal / reduced | Save / startup / Undo |
| --- | --- | --- | --- |
| 1298 × 1029 | Centre ≈ (868, 514.5), matching the wide Pen sample | 101,402 / 101,251 | HTTP 200, same saved frame fields on cold startup, one Undo restores the blank document |
| 562 × 720 | Centre ≈ (290, 360) with a full Inspector. Pen's centre was ≈ (500, 360) without one | 42,809 / 42,846 | HTTP 200, same saved frame fields on cold startup, one Undo restores the blank document |

Chrome samples were taken from the canvas after Goodies closed. OpenPencil
returns focus to its editor accessibility mirror rather than Pen's BODY.
Selected-shape replay passed in both motion modes. It added just one
frontmost fill, preserved both prior fills and their opacity, then verified
parameter editing, pointer and keyboard activation, and Undo. The gallery
stopped animating when not hovered and skipped hover animation altogether
under reduced motion. The picture is not a reconstruction of Pen's
seven-child ASCII Echo scene. Multiselection, hidden targets and exact
compact placement are follow-up work (R128). The unauthenticated local
flow was exercised in Chrome. The native result here is Rust test coverage,
not a desktop window interaction or a collaborative insertion claim.

The formal wasm is 6,276,927 gzip bytes with zero `env.*` imports. The
widget boundary passed and the native–web duplication check was 3,549
lines against the unchanged 3,550-line ceiling. Rust passed 10 Goodies
checks and 235 more filtered test executions across scene templates,
Asset Center, accessibility and editor workspace. All builds used the
same Cargo `target` directory.

[Chrome preview with a disposable file](http://127.0.0.1:4316/) ·
[Wide reopened canvas](r123-goodies-integration/wide-reopened.png) ·
[Narrow selected screenshot](r123-goodies-integration/narrow-selected.png) ·
[Saved editable sample](r123-goodies-integration/shader-example.op) ·
[Integration receipts](r123-goodies-integration/receipts.json).
The preview was verified with a fresh Chrome at port 4316. This host's
Orca embedded browser could not create a plain WebGL or WebGL2 context.
Previously running previews on ports 4310–4315 were not replaced.
