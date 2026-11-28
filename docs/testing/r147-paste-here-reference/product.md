# R147 · Blank-canvas Paste here

The blank Canvas menu now pastes the copied rectangle union's top-left at
the original secondary-press coordinate. The menu has its own bounds and can
flip left without changing that document point. All successful clones launch
from one internal clipboard snapshot, are inserted in reverse payload order
at the page root, are selected, and are undone together.

The shared rail uses the observed 160 × 73 CSS px parent, 4 px inset,
28 px rows and 9 px group gap before the existing Settings disclosure.
Pointer, Enter, Space and AX activation of item 71269 use the same action.
Opening on blank canvas clears the selection. Subsequent hover, keyboard
navigation and Escape do not change the resulting selection or history.
Paste here stays enabled for empty or declined payloads. It still dismisses
through the existing fade and returns focus to Canvas 4000.

Supported input is the editor's internal copy of unrotated, unflipped page-root
Rectangles with finite positive literal bounds. Provenance is from Copy time,
not a live query that could confuse a reparented source with a root copy.
Every root gets the same document-space delta. The action declines the whole
payload when any node's geometry is unsupported or cannot be placed, the
collaboration gate denies the operation, or IDs cannot be minted. This does
not replace Layers or node-menu Paste, Paste to replace, Cmd/Ctrl+V, or the
existing Settings child. It does not add a system clipboard read.

## Directly observed

- The existing R147 receipts cover both viewports at 100%, single and
  two-Rectangle paste, original and reverse-copy order, one Undo per paste,
  and pointer-open ArrowDown → Enter at 1298. They do not establish a
  keyboard-only opener, nested or transformed shapes, or OS clipboard
  formats. [Pen evidence](README.md)
- The additional signed-out Pen control freezes the network before
  actual input and keeps Copy entirely in the guest page. At 1298 × 1029
  and 760 × 760 (DPR 2), the blank right-click deselected the original.
  ArrowDown highlighted and AX-focused Paste here. Escape closed the
  menu, returned focus to BODY, kept the post-open selection empty and
  did not read or overwrite Copy. The next Undo removed the scratch
  drawing, the only actual edit. The final run used the Rectangle tool
  button because an initial raw R in the unfocused guest did not draw.
  [Wide Escape receipt](pen-escape-1298.json) ·
  [Compact Escape receipt](pen-escape-760.json)
- The unchanged local Web predecessor replayed on two fresh loopback
  ports and produced a byte-identical [baseline receipt](openpencil-baseline.json).
  At both widths it only had Settings and Escape left the document
  unchanged. This was a missing-row control, not a run of the Rust
  candidate.

## Operator checks

Run the public Pen control or the local supplied-package replays into a
fresh scratch directory. Browser inputs are real. The candidate asserts
projected row geometry, painted hover and keyboard focus, Escape, the left
flip, both measured copy orders, selected fresh roots, unchanged originals
and one Undo. It refuses to treat system clipboard calls as internal copy.

```sh
R147=docs/testing/r147-paste-here-reference
OUT="$(mktemp -d /tmp/op-r147-check.XXXXXX)"
node --test "$R147/oracle.test.mjs"
node "$R147/pen-escape.mjs" "$OUT/pen-escape"
node "$R147/openpencil.mjs" "$OUT/predecessor" "$OLD_PACKAGE" "$WEB_SERVER" baseline
node "$R147/openpencil.mjs" "$OUT/candidate" "$PACKAGE" "$WEB_SERVER" candidate
```

Focused editor-core tests cover both clipboard orders, exact offsets and Undo,
copy-time geometry, declined input and late allocator failure. The native
cases cover empty and declined menu dismissal, actual Skia idle/hover swatches,
Layers and Inspector ownership, pointer and semantic inputs, Enter/Space
at 100%, 125% and 200% cameras, and one ordinary Undo. The zooms above
100% and Space/semantic activation are local regression targets, not claims
about measured Pen behavior.

```sh
# Integrator only, using the existing fixed target.
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core canvas_paste_here
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --test editor_menus paste_here
python3 tools/export-i18n-catalogs.py --check
PYTHONDONTWRITEBYTECODE=1 python3 tools/test_export_i18n_catalogs.py
bash tools/check-widget-boundary.sh
```

## Integrated result

The merged Rust tree passed all **1,673** editor-core tests and **29**
native Skia editor-menu tests. Canvas Paste here preserves the copied
node's authored child-list presence. The older Layers and shortcut
paths keep their existing normalization. The same fixed Cargo target
produced the **6,233,884** byte gzipped Web package with no `env.*`
imports and **2,310** keys in each of 15 locales.

Actual Chrome at 1298 × 1029 and 760 × 760, DPR 2, passed all seven
measured rectangle placements. Menu geometry and sampled idle/hover
RGB matched Pen on both widths. All tested clones landed with **0 CSS
px** placement delta from the original context point after registering
the rendered canvas. At 760 px the menu opened at x=500 from a click
at x=662. It still pasted at the click, not the left-flipped menu. Fresh
IDs, copied fields, selection, reverse stacking, intact originals and
one Undo were verified. Escape returned to the local canvas, and the
empty clipboard stayed a no-op. Neither browser lane used the system
clipboard. The preceding 4322 package still showed only Settings in
the independent negative control.

[Integrated receipt](release.json) · [Compact left flip](760-selectedContainer-left-flip.png) ·
[Compact pasted result](760-selectedContainer-pasted.png) ·
[Wide reverse-order result](1298-multiReverse-pasted.png)

The same R147 Web artifact passed the R148 Browser replay at both widths
and the full compact R144 Goodies replay, including the real File Open
and byte-identical Save As. The local [4324 review](http://127.0.0.1:4324/)
was checked with the actual artwork, Goodies hover, Paste here menu, and
embedded Browser site. It uses a separate scratch design. The preceding
4322 review remains unchanged.

This is the measured internal-copy rectangle scope. Normal desktop OS
events, Text, Frame, transforms, nesting and system clipboard inputs are
not demonstrated by these tests. R150 tracks the next geometry slice.
