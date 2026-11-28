# R130 · Responsive Inspector on the working canvas

## Direct observations in private Pen documents

These are new interactions in signed-out, unsynced Pen documents at DPR 2.
CDP supplied actual pointer and keyboard input. Inspector bounds and the
visible X/Y/W/H values came from live DOM, and the selected-frame size badge
was measured from screenshots. No Pen assets are used in the implementation.
[Raw reference receipt](responsive-inspector-r130-reference.json) ·
[R128 placement and selection receipt](goodies-shader-selection-r128.md)

| Viewport, sidebar open | Ordinary Rectangle selected | Trusted Shader tile clicked with no selection |
| --- | --- | --- |
| 562 × 720 | Inspector card `display:none` | One selected Frame, Inspector hidden, badge centre `x=500` |
| 760 × 720 | Inspector card `display:none` | One selected Frame, Inspector hidden, badge centre `x=599` |
| 820 × 720 | Full card `[591,52,221,660]` | Full card, badge centre `x=629` after deliberately folding it |

At both compact widths, closing the sidebar reveals a 221 × 40 header.
The actual disclosure target is the trailing `lucide-panel-right-open` button
`[516,60,24,24]` at 562 and `[714,60,24,24]` at 760. A trusted click opens
the 221 × 660 full card without changing the selection or observed 100% zoom.
The same trailing control folds it back. At 760 a subsequent sidebar
open/close hides and restores the explicitly open Inspector. The inserted
examples reported `X=-63, Y=-144, W=512, H=288` in the full card and one Undo
restored every disposable Shader document to empty. At each compact width,
the size badge stayed at the same screen x before and after closing the sidebar.

A live resize on a wide-start Rectangle establishes the sidebar-open cut
between 767 (hidden) and 768 (full). Returning wide restores the original
full presentation. A fresh compact-start Rectangle remains folded when first
widened without a disclosure click. A deliberate fold also persists when
widening, and at 1100 the card anchored at x871. These are distinct cases.

## Implementation and remaining geometry

The shared core derives Full, Header, or Hidden. Automatic compact behavior
does not write the user's explicit collapse preference. The initial compact
fold lives in transient workspace state. With an open sidebar below 768 CSS
pixels no right surface exists. With the sidebar closed the header overlays
the canvas and can disclose the full, editable Inspector. Header hit-testing
owns only its card, so the rest of that column still belongs to the canvas.
The full body owns the right reserve and Inspector fields. The browser and
native hosts publish the same logical width for paint, input, and accessibility.
Disappearing Inspector fields lose unsubmitted drafts and keyboard ownership.
Only the disclosure button reports its actual expanded state in accessibility.

**Placement is unchanged by R130.** R128 uses the preselection centre and
never repositions the layer. At 562 the Pen sidebar ends at x386, its tool
rail ends at x430, and the badge centre is x500. OpenPencil's existing
minimum 200 px canvas band clamps the sidebar to x362 and tool rail to x406.
The resulting preselection centre x488 is 12 px left of Pen, from half
the 24 px rail difference. At 760 both preselection centres are x599.
No Shader-specific adjustment was added. Altering the 562 sidebar sizing
would affect the shared dock and is not part of this change.

The old R123 Wasm `c487be3404e70d992671b5ee2420bd912f705bb6bd9dfad827544924f14db95d`
was checked in real isolated Chrome. Its compact full pane moved the
projected frame centre from x488 to x289.76 at 562 and from x599 to x457
at 760. The same browser replay now expects no new right rail, unchanged
authored projection, moving canvas pixels, and one Undo in the R128+R130
candidate. Ordinary selection is a separate lane with header paint, trusted
pointer and keyboard disclosure, discarded drafts and wide restoration.
The two compact widths do not resize or pan the document on disclosure.

## Integration and replay

Apply after R128 (`efcba1b16`) in the integration branch. A scratch apply
against integration head `cc30d403e` found no R130 source conflicts after
the R128 source. R128 itself overlaps the parent's
`goodies_shader_example_replay.py` and `goodies_shader_tiles_replay.py`.
Preserve the parent's Save/reopen checks and the helper's `saved_document`
route while merging R128's custom fixture and selection assertions. The
new R130 replay uses the unchanged shared daemon entry and tests placement
and compact motion separately.

When combining with R127, add `&& state.property_panel_visible()` to
`op_editor_core::primary_gradient::available`. That one predicate guards
existing gradient sessions, their Escape, release and empty-canvas input,
and lets the existing session sync close a drawer whose Inspector is no
longer Full. The R127 implementation is not in this child. Do not change
the Linear entry or popup geometry. In the integrated R127 `replay.mjs`
read `bounds(get(2010))` and wait for it after the first `pickPath()` at 760.
If `pane` is absent, click the disclosure's centre with the existing
`b.click(center(...))`, then wait for the full Path pane and continue the
existing checks. The wide lane needs no disclosure. The existing Space pan
in the R127 replay is deliberate fixture setup, separate from the R130 layout.

Use only the build owner's fixed target and a supplied prebuilt server and bundle.
The replay creates a private browser, scratch document and loopback port
selected by the OS. It refuses 4310–4315.

```sh
OUT="$(mktemp -d /tmp/op-r130-replay.XXXXXX)"
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/responsive_inspector_replay.py \
  --daemon "$WEB_SERVER" --bundle "$INTEGRATION_PACKAGE" --out "$OUT"
```

Use `--legacy` only with the old R123 hash above. Once integrated, run the
same Rust tests in `editor_workspace_tests` and the existing
`a_shader_example_inserts_once_in_the_existing_camera_and_selects_the_frame`
test. Repeat the integrated R127 replay at 760 and 1100, R118 model picker at
820, and the existing 820 dock, menu and Layers Flex controls.

No candidate was built in the child, so candidate Rust/native or Web results
are not claimed. The child ran the real Pen trials, the five-lane old Web
replay, and the current R127 760 Gradient and R118 820 model replays on the
existing diagnostic bundle
`b86cf9b3634b654140081508b7773ec3e11f287c43d5e0c2e3311e91adc287c4`.
Raw Chrome screenshots and receipts remain in `/tmp/op-r130-inspector.hhw1sb`.

The integrated package has since passed all five responsive lanes and the
broader browser regressions. [Integrated result with screenshots](r128-r132-integration/README.md)
