# R43 Deck launch and editable return

**A single selected frame was an explicit launch target.** In both anonymous Pen drafts, selecting A while only B was visible launched A. Selecting B while only A was visible launched B. Slides → Present, the top-bar Start presentation button, and Meta+Enter agreed in all twelve comparisons. OpenPencil now honors that explicit selection through all three Deck entries. The no-selection control is separate. [Public Pen Web](https://app.pen.dev/) · [Replay instructions](README.md) · [Measured observations](evidence/observations.json)

## What the reference actually did

Two fresh Chrome profiles on the same Apple M5 Pro ran Pen Web anonymously, at **1298×1029** and **820×900 CSS**, dark, page scale 1 and DPR 2. The tab went offline before drawing. The authoring actions made A (640×420) and B (600×300) at equal document X and 960 apart in Y. The board shape, not the Slides highlight, identifies the stable stage. The script framed one board with a real Slides card, used the visible Zoom to 100% menu and a trusted wheel pan, then selected the other board through Layers. Separate screenshots and receipts hold the independent editor camera, current selection, trusted launch event, actual stage and returned editor.

| Pen pre-launch selection | Board visible in the editor | Rail, top bar, Meta+Enter launch | Escape without changing slides |
| --- | --- | --- | --- |
| A, wide | B at `[453.5,420.5,1053.5,720.5]` CSS [editor](evidence/pen-wide-a-selected-b-visible.png) | A [stage](evidence/pen-wide-rail-a.png) | A selected, B still in the same camera rectangle at 100% |
| B, wide | A at `[433.5,248,1069,668]` visible CSS span | B | B selected, A still in the same camera rectangle at 100% |
| A, narrow | B at `[430,356,591,656]` visible CSS span | A | A selected, B still in the same camera rectangle at 100% |
| B, narrow | A at `[430,183.5,591,603.5]` visible CSS span [editor](evidence/pen-narrow-b-selected-a-visible.png) | B [stage](evidence/pen-narrow-rail-b.png) | B selected, A still in the same camera rectangle at 100% |

The side panels sometimes clip a board's true x edge. “Visible span” is the unobscured white rectangle, not a claim about the hidden edge. Escape restored `BODY` focus. In the two selected-but-offscreen directions, ArrowRight still changed the selected inspector X from `-285` to `-284`, and one Meta+Z restored it. The pre-launch and returned visible board rectangles match exactly in the captured same-board cases.

With **no selection**, both the rail and top bar launched B when B alone was visible. They also launched B after panning below both boards so the editor was blank. All eight trials selected B on return. In fresh crossover controls at both widths, clearing prior selection B with only A visible launched A, and clearing A with only B visible launched B. That rules out simply reusing the just-cleared selection in these cases. The visible-B control changed editor zoom from 100% to 73% wide and 40% narrow and B was visible with its real inspector. The blank control also changed to 73%/40% but remained blank wide or showed B clipped at the top narrow. This supports a camera-related fallback in these conditions, not a claim about Pen's general ranking or exact reframe center. [Blank before](evidence/pen-wide-blank-before.png) · [Blank after](evidence/pen-wide-blank-return.png) · [Visible B return](evidence/pen-narrow-unselected-return.png)

Changing slides in Play is different from a same-board return. A zoomed rail launch began on selected B, ArrowRight wrapped to A, and Escape selected A and put its real inspector/canvas back in editing. This framing read about 86% wide and 11% narrow. The top-bar route also went A→B and returned to an editable B, at 92%/12%. One nudge and Undo proved the new editor targets. R37's one-off narrow observation followed a viewport resize and a Slides-row mark, not these controlled Layers selections; the exact state behind that observation is still undetermined.

## Product behavior and verification

The integrated baseline could launch the camera's board instead of a selected one through the Slides rail. Ordinary Play also began at A even when B was selected. After a blank-selection launch it could return with nothing editable selected. The fix resolves a desktop Deck launch once, before the existing R37 animation samples it. A directly selected board wins; with no selection, Web and native share OpenPencil's existing camera-centre convention for a resolved slide. On same-board Escape with an explicit starting frame the editor camera stays put. After changing slides, or after an unselected launch, the current slide becomes the editor selection and the existing editor frame-to-fit command gives it a usable camera. Child selections, multi-selection and touch keep their previous entry and return path. The rail thumbnail highlight is still an independent navigator camera indicator.

| File-bound CanvasKit at both widths | `1ec7c5ef9` | Fixed release |
| --- | --- | --- |
| Rail, A selected / B visible | Launch B, nudge B after Escape | Launch A, keep B's visible editor pose, nudge selected A |
| Rail, B selected / A visible | Launch A, nudge A after Escape | Launch B, keep A's visible editor pose, nudge selected B |
| Ordinary shortcut, B selected / A visible, then Right | A→B, return editable B at old camera | B→A, return to framed, editable A |
| Rail, blank selection / B visible or viewport below both | B, return with no nudge target | B, return to framed, editable B |
| Top-bar Play, blank selection / B visible | A, return with no nudge target | B, return to framed, editable B |

[Baseline rail](evidence/op-before-wide-rail-b.png) · [Fixed rail](evidence/op-after-wide-rail-a.png) · [Ordinary B](evidence/op-after-narrow-key-b.png) · [Editable changed slide](evidence/op-after-narrow-flip-return.png) · [Editable blank-control return](evidence/op-after-wide-blank-return.png)

The standalone [scratch `.op`](two-positions.op) follows the reference geometry. Real Layer selections and wheel input leave the file-bound document unchanged. Each fixed case checked its canonical return nudge target and one Undo. Tab to the Play toolbar followed by Escape restored `Canvas` accessibility focus. The narrow release flow used actual File → Save on the scratch copy, preserved both design pages, the Slides scenario and page 0, and reopened it in a new daemon. The reopened Play did not rewrite the saved bytes. The checked-in source hash is unchanged.

Both CanvasKit lanes used Chrome 158.0.8127.37, WebGL 2, ANGLE Metal and the same CanvasKit digest. The replayed fixed Wasm, JS glue and probe manifest byte-match a restage from `5dbe59370`. [Build receipts](evidence/builds.json)

## Preserved motion and limits

- The wide and narrow fixed rail replays submitted 27 frames after the normal launch event and 25 after Escape. Both reduced-motion runs submitted once at launch and once at Escape, with the same settled stage geometry. The Deck phases had zero duplicate-rAF or outside-rAF submissions **after event delivery**, and Play/editor idle had zero submits. The full trace also shows repeated **editor** submits during top-bar pointer hover before the `mousedown` handler in baseline and fixed builds. For example, the fixed wide case had two submits at 2398.1/2400.6 ms before delivery of that press. The older browser event timestamp is not the mode-change boundary. This pre-delivery edge was kept in the receipts and is outside this fix.
- Explicit Right still wraps B→A. R37 handoff, masks, Reduce Motion and clock ownership are unchanged. Three independent [R15 replays](evidence/r15-rows.json) checked the authored 800 ms Shader/SVG/mask route, frozen outgoing clock, terminal frame, one submit per rAF, and closed idle. The first B-only clock sample was 815/800/816 ms, with the previous dual sample still below 800 ms. The product Deck submissions are not compositor or displayed frame rates.
- **5,905 tests passed, 8 ignored.** The count is five library suites plus six targeted R27/R32/R37/R43 integration tests. Native Skia at 2× used actual host pan/pointer/action methods, stable stage pixel witnesses and a live nudge/Undo return. It was not a macOS or Windows OS-window test. [Native launch pixels](evidence/skia-narrow-stage-b.png) · [Native editor pixels](evidence/skia-wide-editable-a.png)
- The cross-crate duplication check reports the same pre-existing `preview_slideshow_step` pair on the exact integrated base and the fix. Formatting, widget boundary and file-size checks passed. No export code, fixture from another lane, account or personal document was changed. No push or deployment.

The raw archive is local at `/private/tmp/op-r43.MA56dK/r43-raw.tar.gz` (SHA-256 `2faa9a5a441a9c73795d70f815f3b9d0184dc03eaca59835e5e8663837c60faf`). It contains trusted actions, compositor frames, bridge receipts, native images and the saved scratch copy, with no browser profile directories. The derived data can be recalculated without opening Pen or running a server.
