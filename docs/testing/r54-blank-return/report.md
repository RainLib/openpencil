# R54 · Keep the editor composition when the returned board stays offscreen

**Decision.** Remove only the visibility gate on the R48 same-board, unselected Deck return. When Escape selects an offscreen board, preserve the editor composition and make room for its Inspector. Do not switch to the board's Fit camera just because its fill is absent. A different slide still uses Fit. Same explicitly selected slide still restores the original editor pose. R48 launch ranking and visible-board return geometry are unchanged.

Base `00567d0ee5538836f771ef4cca67765b62ac9a7e`. Product `9bfff034994709db31ee6a046ce910e223084a92`. [Replays](README.md), [computed statistics](evidence/summary.json) and [original traces](evidence/traces.tar.gz).

## What was visible and what the wheel revealed

On 2026-11-28 I used new isolated profiles at the [public anonymous Pen editor](https://app.pen.dev/), disabled network before authoring, and authored the same three R48 frames in the two mirrored drafts through the UI. No extra markers, layer candidates, pre-existing drafts or accounts. Chrome's actual compositor PNGs are 1298×1029 and 820×900 CSS px, both DPR 2. Real Layers/Slides, top-bar button, wheel and Escape operated the samples.

The six unresolved R48 poses were reproduced. In all six the selection after Escape was the board that was just presented, even though its fill was absent from the editing band. The wide and narrow east split had **other visible art**. The other four controls had **no visible board fill in the band**. “No board” excludes the rail thumbnails, inspector swatches and paint in the outer gutters behind/around chrome. It does not mean the entire viewport is a single color.

| R48 case | Screen after Escape | Actual selected board | Measured return pan (CSS px) | Zoom label |
| --- | --- | --- | ---: | ---: |
| East split, 1298 | Blue C only | Green B | (631.47, 269.39) | 73% |
| East split, 820 | Blue C only | Green B | (447.12, 314.69) | 40% |
| East above, 1298 | No board | Red A | (−285.03, 1064.83) | 73% |
| West split, 820 | No board | Blue C | (−234.68, 335.93) | 40% |
| West above, 1298 | No board | Red A | (300.81, 1112.25) | 73% |
| West half, 1298 | No board | Blue C | (−273.75, 442.07) | 37% |

Every row also has a real ArrowRight edit of the selected board's X by one and one Undo returning it. These keys are sent after restoring the offscreen pose, not when the target is temporarily exposed.

### How an empty screenshot was measured

An empty screenshot can establish visibility but not pan. The test briefly pans until a known authored edge becomes visible, in both the pre-Present editor and stable post-Escape editor. It records the actual fill boundaries and cumulative trusted wheel deltas. For each observed edge it solves `pixel = pan_axis + zoom × document_edge − wheel_gain_axis × delivered_delta`. The launch position is independently fitted rather than treated as an exact extrapolation from the intended wheel commands. Different small steps near the two edges are held out in turn. The entire gesture is inverted and the same optical landing is repeated to check for drift before restoring again and testing the edit.

The first pilot mixed command and delivered deltas under viewport emulation and had a 70 px repeated-landing discrepancy. Its result is retained separately and not used. Command units now drive the inverse gesture, while delivered units enter the fit. The accepted recordings use two observed rAFs between wheel events and separately recover the prelaunch pose. The qualification checks use painted edges, inverse repeatability, rank of the camera equations, held-out residuals and zoom label rounding. They do not use proximity to the proposed return model. One extra narrow control initially lacked an independent opposite rim and was excluded. Its separately recorded repeat exposed both edges.

The final 16 qualified trials include the six above, both mirrored widths at 50% and 100%, opposite camera directions, visible returns and the same blank split with the rail closed. Of the 16, ten returned no board fill, two revealed a different board only and four showed the target. All 16 repeat landings had zero measured CSS-pixel drift. This compares camera projections in a browser, not internal Pen transforms or system display timing.

### Why the R48 rule holds with no visible target

Using the observed prelaunch camera and the existing 229 px Inspector yardstick, the R48 model predicts `zoom' = zoom × f` and `pan' = anchor + f × (pan − anchor)`. Here `f` is the post/pre horizontal working-width ratio, and `anchor` is the workbench's left edge and the stage's vertical midpoint. For equal left edges this is also equivalent to mapping the old working-strip centre to the new one. It is not equivalent to anchoring at the fixed window centre.

The six original gaps are within **5.10 CSS px** per axis of this model. The 16 qualified trials, including visible controls, are within **6.95 px** and **0.43 percentage points** of zoom. The effective inset recovered from the six gaps is about 229–231 CSS px. Keeping the original camera or reducing zoom against the entire window width produces markedly larger residuals. Fixed-window-centre anchoring misses the wide east split's X by 55 px, versus 1.23 px for the workbench model. Moving the vertical pivot down by half the top bar raises the median Y error from 0.83 to 9.18 CSS px. Removing the rail at the same blank pose changes the return ratio to 82% wide and 70% narrow at a 100% start. At 50% with the rail open it returns to 37% wide and 20% narrow, rather than fitting a board. The uncertainty in the extrapolated pivot itself is larger than the pan residual. These are adequate observations for the shared rule, not claims about an exact private formula or subpixel equality.

## Implementation

The only production change is in `op-preview-core::presentation_handoff`. The same-board unselected policy no longer tests the selected scene bounds against the post-Inspector band. It commits the exact existing R48 workbench transform if valid, then drives the existing R37 handoff from the stage. A missing band or nonfinite transform still goes through the existing fallback. Explicit board launch, changed-board Fit, cyclic navigation, zoom controls, reduced motion, selection, clock ownership and persistence have no code changes. R49 or R50 inputs, paste, renderer, MP4 and OS plumbing are not touched.

## Product checks

**Paired CanvasKit.** The integrated baseline and candidate completed 16 scripted launch/Escape trials each, on the same authored layouts and both DPR 2 widths with WebGL 2/ANGLE Metal on Apple M5 Pro. The measured prelaunch camera pans agree within **0.13 CSS px** and all launches pick the same board. All 16 baseline returns show the selected board. The candidate instead matches the reference topology in every case: four show the target, two show a different board only, and ten remain blank. The recovered candidate pan is within **5.88 px** of the calibrated composition model across the whole matrix. The four already-visible cases retain identical fill bounds and areas.

See [the old narrow mirrored Fit](evidence/base-east-narrow_split-return.png), [the new narrow mirrored return](evidence/fixed-east-narrow_split-return.png), [its Pen counterpart](evidence/pen-east-narrow_split-return.png), and [the independently exposed ruler](evidence/pen-east-narrow_split-ruler.png). The [west narrow return](evidence/fixed-west-narrow_split-return.png) has a blank working area, but its selection is still the editable C.

The 2× Skia host integrations ran the real WidgetHost pan/pointer/Escape/nudge/Undo paths. At both logical widths the tests check the canonical camera and real fill pixels for the blank and other-only outcomes, including 50% and a changed-slide Fit control. They are host/raster tests, not macOS or Windows system-window tests.

**Deck controls.** At both browser widths the real keyboard shortcut still gives an explicitly selected B priority over the workbench's A, the presentation switches Fit/100%, explicit navigation wraps both ways, and Escape restores the original camera and Canvas focus. The two reduced-motion tests each submit one launch and one return frame. Normal Deck launches and Escapes have no duplicate or outside-rAF submit after the delivered event and zero settled idle submits. Earlier editor hover work remains separate. Native also verifies that navigating to a different slide from a blank launch still fits that slide.

**Native and unit suites.** R27, R32, R37, R43 and R48/R54 integrations **9/9**. The five relevant library crates **5,908 passed**, eight ignored, no failures. Format, line cap on touched sources and duplication checks passed.

**Save and cold reopen.** The wide mirrored B selection was offscreen with C visible. ArrowRight edited B, one Undo restored it, and the actual File menu saved the scratch copy. Authored pages matched the fixture. On a separately bound fresh daemon and profile, the saved bytes were opened at 820×900 and the same selected-offscreen Escape plus one Undo worked again. Passive Play, Escape, camera probes and edit-plus-Undo did not change bytes or mtime before the explicit Save. The committed fixtures were untouched.

**Authored Play.** The unchanged R15 Shader/SVG/mask fixture ran on the candidate CanvasKit release three times with its authored 800 ms transition. A replay recorded 50/50 submits/rAF, A→B 50–51 per 50–51 observers, steady B 84/84, and B→A 58/58. The original terminal-pixel and bound/local-state checks passed. No repeated submit timestamp and zero submissions in the closed-idle phases. Bridge receipts are not display frames.
