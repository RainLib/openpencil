# R155 left workspace assets

Components uses the authored origins indexed by the canonical document registry. The source name comes from the current node, including origins on another page. A row click or Enter inserts one page-root `Ref` at the canvas centre, above the current selection when there is one. Saving retains the original `ref` target rather than duplicating the component subtree. Select a suitable layer and use the existing Inspector Create Component action to add an origin.

Libraries lists built-in and imported UI kits separately. Select a kit to open the existing browser scoped to it, or use Import UI kit for the existing file picker. Kit insertion still makes independent copies. The legacy browser's search, categories, import/export and imported-kit removal remain available.

The two destinations share the existing desktop left dock. At narrow widths the controls stay icon-sized or compress together. Components search accepts typing and keyboard editing. Tab or an arrow key moves to a result, and Enter inserts it. Both body routes disappear from the accessibility tree and hit-testing when Preview owns the editor.

## Verification

- `component_ref_insert` core tests cover unchanged origin, fresh exact Ref, one Undo and a serialize/load/render-resolve cycle. Editing a source on another page propagates to one instance while a second instance keeps its own fill override after reload. That propagation was exercised through the shared Inspector write path, not by a Web pointer.
- `left_assets_panel` widget tests cover fixed/non-overlapping header targets, live source-name search and kit separation.
- `left_assets_tests` native `gl-host` tests cover pointer cancellation, IME, semantic focus/activation, one Undo, filtered kit opening and real Preview isolation.
- With an existing CanvasKit build and daemon, run `OPENPENCIL_REPLAY_DAEMON=/path/to/op-host-web-server node tools/replay-left-assets.mjs /tmp/op-r159-evidence /path/to/web-bundle`. It uses the synthetic fixture and disposable local browsers/files at 1298×1029 and 820×760. The R159 replay covers the drop marker, cancellation, linked insert and cold reopen of the saved drop.
- The original R155 [workspace preview build](workspace-layout-reference/README.md#integrated-layout-and-reusable-assets) passed both baseline view sizes. [Bound save and cold-reopen receipt](workspace-layout-reference/left-assets-receipt.json).

## R159 drag release

[Preview on 4329](http://127.0.0.1:4329/) opens a separate editable gallery.
Click the four-diamond Components tab and drag any origin onto the canvas.
The shared placement marker appears after 4 CSS px of travel. One linked
instance is committed at a legal release point. Releasing in chrome,
returning to the row after a drag, Escape and a browser `pointercancel`
event leave the document unchanged.

The exact optimized Web package passed at 1298 × 1029 and 820 × 760.
The two approved drops changed 552 and 1,984 sampled pixels around the
marker and kept one `ref: "primary-cta"` each after an actual Save (200)
and restart of the browser and daemon. The origin page and original fixture
were not modified. Tap, keyboard, undo, kit import, Preview isolation and
the separate two-width Comments save/reopen replay also passed.
[Drop screenshot](workspace-layout-reference/component-drop-target.png) ·
[Drop and reopen receipt](workspace-layout-reference/drag-assets-receipt.json) ·
[Layout receipt](workspace-layout-reference/drag-layout-receipt.json).

## Scope

R159 adds drag-to-place for document origins only. Beyond the movement threshold, a placement marker identifies a legal canvas point and release places the linked instance there. The marker shows the insertion point, not a rendered copy or estimated bounds. Existing variant origins appear as distinct named rows and their existing Inspector variant controls remain, but this picker does not group variant sets or preselect variant axes. Pen-style linked `.lib.pen` import, namespaces/variable mapping, refresh, and conversion of the current file into a linked library are not implemented. The local UI kit file workflow copies reusable assets and is not a substitute for those links. The existing reusable-frame marker and conversion-declared origins survive reopen. An ordinary Group or Rectangle promoted only through the existing runtime registry has no persistent reusable marker, although a Ref inserted from it retains its canonical target on disk.
