# R48 · Deck launch and editable return with no board selected

**Decision.** Use board-centre distance from the editor's working strip, not from the entire window. For same-board Escape, retain the editor composition while making horizontal room for the new Inspector. Keep OpenPencil's fit-to-edit fallback if the returned board would have no usable intersection with the working strip. This is a shared professional Deck change, not an application Play or renderer change.

Base is `72fbabefd96586b5ac7670f88a4897d1e95366d1`. Product commit is `ca4bd1e88dc02b0b943ad8f45329ec7745f787c4`. [Replay commands](README.md), [trace archive](evidence/traces.tar.gz), and [compact statistics](evidence/summary.json).

## What the public UI actually did

On 2026-11-28, isolated Chrome 158 profiles visited the [public Pen app](https://app.pen.dev/). Each run entered a new anonymous blank and went offline before authoring. The two deliberately different creation orders were west **C, B, A** and east **A, C, B**, with reverse Layers order. East mirrors the geometry horizontally and translates it vertically. The red 630×420, green 260×300 and blue 500×260 frames were authored through clicks and inspector fields. Real Slides cards, Layers, top-bar Play, wheel pan, status zoom and Escape controlled the trials. The two browser sizes were 1298×1029 and 820×900 CSS px, both DPR 2 and dark. The screenshots are from Chrome's compositor. No logged-in, OS-window, or user-file evidence is used.

| Counterfactual | Physical result at both widths |
| --- | --- |
| East, A and B visible around the gap, rail open | Launches **A** with either B or C last selected, from Slides Present and the top bar. Full-window centre is closer to B. |
| East, same gap and same measured document pan, rail closed | Launches **B**. The launch changes without a camera or prior-selection change. |
| East, edge where only A is visible, centre outside both | Top-bar Play opens **A** with the rail open, **B** with it closed. A strip defined by the sidebar alone incorrectly predicts B for the open control. |
| West, centre inside A, wide A has more exposed area | Launches **B**, even though A's rectangle edge is closer and its rectangle contains the viewport point. |
| West, edge with only A visible, rail closed | Launches **B**, so the candidates are not limited to visible boards. |
| Certified blank, mirrored opposite sides | Launches **C** on west and **B** on east with no plate pixels before Present. A reversible last visible rim certifies these poses. |
| East gap at 50%, rail open | Launches **A**. Escape reduces the editor zoom to make room for the Inspector. |

The 76 trials include 58 poses measured from clean optical axes, eight blank poses certified by a visible rim and its reverse, and ten long wheel projections retained but not used to settle the ranking. One unqualified narrow blank aim landed on the other side of the expected ranking. Including it as a precise pose would overstate what was measured. The working-strip model matched **66/66** qualified cases. Sidebar without a toolbar allowance matched **64/66**, full-window centre **36/66**, nearest rectangle boundary **30/66**, maximum raw/exposed coverage **26/66** and **33/66**, first exposed slide **43/66**, previous selection **14/66**, and first slide **27/66**. The sweep moves the camera at fixed zoom with alternating prior selections. These are comparisons across samples, not Pen source code or a demonstrated exact tie order.

### Escape preserves the editor composition when the board stays in view

Escape returned the board shown on stage as the editable selection. In the decisive controls, ArrowRight changed its X by one and one Undo restored it, even when the selected target had no visible fill after Escape. Pen settled on body focus. The case traces hold exposed plate bounds separately from the Inspector fields and focus.

The observed horizontal working-band left edge was 438 px with rail, 52 px without it. The width budget lost about 229 px to the new Inspector. Scaling the prior camera by the ratio of the widths around that left edge and the stage's vertical midpoint fits the qualified labels and the surviving optical edges.

| Prior view | Wide return | Narrow return |
| --- | ---: | ---: |
| 100%, rail open | 73% | 40% |
| 100%, rail closed | 82% | 70% |
| 50%, rail open | 37% | 20% |

All **66/66** qualified displayed zoom labels agree after rounding. From 393 potentially observable non-boundary fill edges, median absolute residual is **0.56 CSS px** and P95 **1.13 px**. Six edges are flagged in the summary, including viewport/top-overlay clips and an ambiguous narrow blue region. At the wide east gap with rail, Pen's red A fill ends at approximately `[613,339,1065,645.5]` after Escape. The matched OpenPencil run ends at `[613,339,1068.5,646]`. Each right edge is clipped by its own Inspector. With the rail closed and the same editor pan, the picked green B returns at about `[292,409,502.5,652]` in Pen and `[292.5,409,503,652.5]` on the candidate.

Six qualified reference returns had no visible fill for the selected board. This can include a different board entering view while the selected one stays offscreen. Where a rim is measurable (west wide, blank before Present), the composition is preserved. Where the selected board would stay outside the working strip, the product keeps its editable fit fallback. We make no claim to match exact Pen pan on a blank return. Navigation to a different slide keeps the existing explicit return-to-fit rule. A same-board explicit launch keeps the original editor camera. Touch, multi-selection, a selected descendant, document data and the Deck handoff clock do not change.

## Product verification

The base and candidate used release CanvasKit, an identical bridge and the same loopback file-bound harness. Chrome reported a WebGL 2 CanvasKit context on ANGLE/Metal, Apple M5 Pro, macOS 26.7.3. The candidate was first staged with the code still in the worktree. The committed re-stage is byte-identical in wasm, loader and bridge snippets. Its manifest is included. The replay captures actual input delivery, viewport and pose witnesses, selection, terminal fill, one nudge and Undo, and byte hash/mtime. Escape after Play focus restores the editor Canvas focus. In-memory editing never implicitly writes the fixture.

Both builds completed 40 paired trials. The 32 directly measurable camera-pose pairs returned identical pre-launch pan from the pixel decoder. Including the four reversible-rim controls, **24/36** qualified baseline launches matched Pen versus **36/36** candidate launches. Four long blank aims per build still lack a separate rim measurement and are excluded from those totals.

Browser reduced-motion checks at both widths submit one stage frame on launch and one editor frame after Escape. Without reduction, stage entry and editor return are tracked separately. After each delivered launch or Escape there is no duplicate bridge submission for a single rAF timestamp and no outside-rAF submit. Idle on both sides produces zero draws. The trace retains editor hover work before delivery. It does not measure physical-display FPS.

The wide mirrored sample was edited, undone, and saved through the real File menu. Authored pages survived serialization exactly. A fresh daemon bound to a copy of those bytes reopened it at 820×900, presented it, and edited/undid the returned A. Both committed fixtures are untouched. The explicit keyboard control proves that B wins over the working-band A at the mirrored gap. Fit/100% keeps the actual board size, ArrowRight from last B wraps to A and ArrowLeft wraps back to B, and Escape restores the original editor framing.

The unchanged R15 routed Shader/SVG/mask ran three times in the real browser. The A replay and the A→B primary window each recorded **50 submits / 50 rAF observations** per trial, steady B **84/84**, and B→A **58/58**. Terminal pixels and bound/local state assertions passed with the original authored 800 ms transition. The first B-only bridge completion was 815–833 ms from delivered press in these traces. All closed-idle windows submitted zero frames. These are bridge receipts, not display frames.

Native uses the actual Rust WidgetHost, host pan/pointer/Escape/Undo paths, and 2× Skia raster pixels at both logical widths. Its R48 tests assert selected colours, exact camera target, accessible edit and a single Undo, including the wide blank rim and intentional narrow fit fallback. The R27, R32, R37, R43 and R48 native integrations passed **8/8**. The editor core, editor UI, native host, Web host, and preview core library suites passed **5,905** tests, with **8** ignored and no failures. Format, the line cap on touched sources, and cross-crate duplication checks passed. This is native host coverage, not macOS/Windows system-window input or scan-out verification.

Primitives, Layers routing, renderer/vendor, the FX-06 export gate, persisted schema, and remote/deployed state are unchanged. OS fullscreen, exact tie behaviour, and any remaining pre-press hover work are outside this replay.
