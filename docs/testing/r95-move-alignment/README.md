# R95 · Move multi-selection alignment

R95 replaces the floating selection rail with six named Inspector buttons for the measured Move case. It follows [R92](../r92-scale-chrome/README.md) and does not add alignment to Scale.

## Trusted comparison

In disposable anonymous Pen, dark DPR 2 at 820 × 900 and 1298 × 1029, two rectangles, Rectangle + Ellipse, Rectangle + Text and three shapes all showed Left, Center, Right, Top, Middle and Bottom in that order. The first cell was at `[607, 129, 30.828125, 24]` narrow and `[1085, 129, 30.828125, 24]` wide. Each axis used one 92.5 px surface and the groups were separated by 6 px. The rail band was clear. A real Align left click moved the rectangle's first filled pixel from x353.5 to x274 narrow, and from x558.5 to x479 wide, matching the ellipse. The click focused Align left, Tab focused Align center, and one keyboard Undo restored each original pose. The capture did not expose a Lock action on the hovered Ellipse row, its Layers context menu or Settings submenu. No locked behavior is inferred for Pen. No distribution or Boolean actions were found in the measured three-shape Inspector or canvas context menu.

The read-only OpenPencil baseline was `ac90859aa17d9faa07ff3e18648f5cfc6e8aeb9f32b826e8f4aa49c18ffe6271` at both sizes. This package predates R92, so it also still paints the Scale rail. The rectangle and rectangle/ellipse rail changed 58,552 physical pixels and had no named Inspector alignment buttons in the Chrome mirror. Actual rail clicks aligned the second rectangle and aligned the ellipse to the rectangle's top. Both rail distribution buttons committed the expected center positions, then a single Ctrl+Z restored the file per operation. The existing Layers context offered Union, Subtract, Intersect and Exclude. Pointer Union produced a Boolean Result and single Undo restored the authored payload. A real Cmd/Ctrl-add selection of a locked rectangle and another root left both unchanged on legacy Align left. Rectangle + diagonal Path still had the legacy rail. The candidate replay correctly rejected this old bundle on the first Move pixel assertion.

## Scope and remaining differences

- The new row requires Move, an open Design Inspector, and editable root rectangles, full ellipses or fixed-size text with finite, untransformed authored boxes. The authored-geometry and collaboration gates still apply. The ordered focus IDs and commands are shared with the existing Path Alignment row, and focus belongs to the full selected batch. Locked/hidden, unsupported, transformed, nested, and collapsed/Code Inspector cases keep the previous entry points. Scale still follows R92.
- For three or more eligible layers, right-click a selected layer on the canvas or in **Layers** and use **Distribute horizontally** or **Distribute vertically**. The Layers menu also exposes those rows to keyboard/accessibility. The four existing Boolean operations stay in the same selection context menu. These are OpenPencil preservation paths, not claims about Pen. Two layers cannot distribute, just as before.
- In OpenPencil the supported aggregate Inspector retains Code as a small header control and keeps its existing Position, Layout, Appearance and Export content. Those are not a full Pen Inspector match. Automatic-size text retains the legacy inspector/rail behavior even though the anonymous Text + Rectangle sample exposed alignment. Locked Pen behavior, light/touch chrome, OS-level focus, and the candidate native runner were not established in this worker.

## Replays

Use a fresh output folder. Each OpenPencil lane uses a scratch [fixture](fixture.op), a Chrome profile and an ephemeral daemon port. These commands do not operate on port 4310 or the user's files.

```sh
proof=$(mktemp -d)
node docs/testing/r95-move-alignment/reference.mjs "$proof/pen" narrow
node docs/testing/r95-move-alignment/reference.mjs "$proof/pen" wide
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server"
node docs/testing/r95-move-alignment/replay.mjs baseline "$PWD/target/web-package" "$proof/baseline"
# After the parent integrates and rebuilds R95, use the candidate package.
node docs/testing/r95-move-alignment/replay.mjs verify "$PWD/target/web-package" "$proof/candidate"
```

`verify` checks actual dark pixels and both groups' CSS hit/AX bounds, the former rail and inter-group gutter, all six Tab stops and reverse Tab, an Enter edit and exactly one Undo, mixed shape and fixed-text alignment, both context distributions and Undo, existing Boolean functionality, locked and unsupported fallback, and R92's Scale state. The earlier R92 replay is historical and expects the Move rail at its original revision. The focused Rust tests for integration are `cargo test --locked -p op-editor-ui --lib move_alignment` and `cargo test --locked -p op-editor-ui --lib path_alignment`. The worker ran only reference/baseline Chrome replays and static checks, not a candidate build or the Rust tests.

The parent ran the candidate replay at both widths on the same production Web package. Each lane used 124 trusted events. The former rail had zero changed pixels for rectangles, mixed ellipse and fixed-size text and in Scale. Locked and diagonal-Path selections kept their legacy rail. The same package was then served at 4310. [Release evidence](../r95-r96-release/README.md)
