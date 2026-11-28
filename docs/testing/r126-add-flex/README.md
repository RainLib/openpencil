# R126 Add flex layout

Add flex follows Frame selection in the Layers menu. Its pointer and
keyboard activations (including Shift+A) use the same shared document
transaction. It does not invoke ordinary Frame selection or the
Inspector's layout-direction picker. Layer actions remains a separate
submenu.

## Pen comparison

The [R125 witnesses](../r125-shell-focus/README.md#add-flex-layout-reference)
and [two-page source](../r125-shell-focus/flex-source.op) cover the
74 × 47 Rectangle and the 298 × 265 existing Frame from R61. In the
first case the result is a selected transparent Frame at (55, −92)
whose actual content-sized border is 94 × 67. In the second case the
frame stays at (−219, −56) with the same ID, styled fill, clip and child
IDs. It has vertical flow, gap 33 and padding [31, 177, 48, 18].

The [guest probe](pen-probe.mjs) creates each extra case by drawing in a
new anonymous Pen profile. Public static requests may load during boot.
After that, the guest is offline, Copy writes into a private in-page
sink, and each measured action and Undo uses trusted browser input.
These extra samples distinguish geometry inference from the R61 values.

| Scratch case | Pen result |
| --- | --- |
| Row drawn out of order | Horizontal, gap 40, padding [22, 29, 80, 11], End. Children sorted along X. |
| Column drawn out of order | Vertical, gap 24.5, padding [12, 151, 50, 11], Center. Children sorted along Y. |
| Wide column | Vertical despite the children's aggregate width exceeding their aggregate height. |
| One child via Shift+A | In-place vertical flow, gap 10, inferred padding [12, 190, 81, 11]. Both axes hug. |
| Identical cross-axis bands | Frame keeps its fixed cross dimension and children fill it, in either direction. A one-pixel cross offset did not use Fill. |
| Symmetric sides and touching edges | Opposite-equal padding compresses to [vertical, horizontal] or one number. Touching edges add no authored gap. |
| Both axis projections disjoint or both overlapping | Pen still chooses a flow, but these ambiguous arrangements are not enabled here. |
| Empty frame | Pen emits `fit_content(<old fixed px>)` fallbacks. The current OpenPencil layout schema does not represent that empty-frame fallback. |

Pen's rich copy omits the default horizontal layout keyword. OpenPencil
authors `horizontal` explicitly so both its Inspector and scene use
the inferred flow.

## Supported slice

The selection must be one root Rectangle leaf with finite fixed size, or
one root ordinary fixed Frame in explicit free layout. The Frame must
have one or more directly positioned, fixed Rectangle leaves inside it.
For more than one child the boxes must form an unambiguous row or column.
The inferred order follows the main-axis origins, gap is the average of
the adjacent edge clearances, and padding comes from the children's
outer bounds relative to the old frame. Cross-axis alignment minimizes
the distance the children move toward the leading edge, center or
trailing edge. When two or more children originally span exactly the
same cross-axis band, that axis uses the observed Fill behavior.

Add is disabled and Shift+A is inert for multi-selection, a selected
nested layer, empty or already-flex frames, implicit layout, non-
Rectangle children, diagonal/overlapping arrangements without one clear
axis, overflowing or unresolved bounds, and locked, hidden, transformed,
pinned, constrained, masked or animated participants. It does not
rewrite responsive/component/behavioral frames, authored-preserve
geometry, or a live collaboration document under the existing
structural-edit gate. It does not implement Remove flex. An active
dialog, editing input or geometry gesture retains priority.

## Reproduce

Run the Rust tests and rebuild the web package only in the integration
worktree that owns the existing fixed Cargo target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core layer_add_flex
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --test editor_menus
export OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server
node docs/testing/r126-add-flex/replay.mjs target/web-package-build target/pen-alignment-r126
node docs/testing/r126-add-flex/pen-probe.mjs /tmp/openpencil-r126-guest.json
```

The browser replay uses the real Layers menu at 1298 × 1029 and 820 × 760,
switches pages through the visible Pages footer, and checks the
authoritative file for both paths. It exercises pointer, menu keyboard
and Shift+A activation, focus, dialog priority, one Undo and Redo and a
real File Save to the disposable copy. Its optional `baseline` mode
checks the two source rows at both widths against a previous package
which did not implement Add.
