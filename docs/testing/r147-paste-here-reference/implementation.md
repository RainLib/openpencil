# R147 · OpenPencil acceptance target

Reference only. The current Canvas branch builds `vec![SETTINGS_ROW]`,
and the supplied Web package showed only Settings at both blank points.
Do not satisfy this target by renaming or invoking *Layers* Paste,
Paste to replace, or the document keyboard shortcut. R45 places the
ordinary sibling clone at its authored origin. R49 can centre a fully
offscreen Layers source, and R53 resolves separate free-layout-frame
destinations. None is the cursor-anchored operation measured here.
[R45](../layer-menu-clipboard-replay.md) · [R49](../layer-paste-viewport-replay.md) ·
[R53](../layer-paste-container-replay.md) · [R129](../r129-context-settings/implementation.md)

## Shared hit and menu

1. Keep blank ownership in
   `op-editor-ui/src/widgets/editor_navigation_host_context.rs::open`.
   Its scene-hit, modal, composer and professional-canvas checks already
   distinguish blank space from nodes and overlay chrome. For the
   recognized blank secondary press, compute and retain the **original
   document point** using `host_canvas_geometry::canvas_doc_point`
   before clearing selection or moving the popup. A selected Frame
   outside the hit was deselected in Pen. No camera movement is needed.
2. The right-click coordinates entering
   `press_flow::open_canvas_context_menu` are not the finished
   `LayerContextMenuState.anchor_x/anchor_y`.
   `anchor_context_menu` mutates those for paint and hit testing. Give
   Canvas a separate stored point and carry it to the action before
   the menu is taken or dismissed. Apply the observed horizontal
   left flip only to blank Canvas chrome on overflow. At 760 the
   measured popup begins at x500 for pointer x662. A clamp to the
   view's right edge does not reproduce this. Leave viewport edge
   handling outside the measured cases and R129's Settings child alone.
3. In `widgets/layer_context_menu.rs` add a Canvas-only
   `LayerContextAction::PasteHere` and its own localized row before
   Settings. Use the existing rail metrics for the 28 px rows, 4 px
   padding, blue hover and one 9 px section gap. Keep the row enabled
   when the internal clipboard is empty and make that activation a
   no-op that still dismisses. Do not copy the Layers availability
   predicate, which requires a layer ID and a different destination.

## Command and accessibility

4. Route the new action in `widgets/layer_context_flow.rs` through both
   sequential and allocator-aware dispatch. In
   `op-editor-core/src/clipboard.rs` use the existing internal
   `copy_selected` payload. For initially supported finite plain
   root Rectangles, compute one delta from the stored point minus the
   copied union's top-left, then deep-clone with the existing ID
   allocator and translate every cloned root by that delta. Never
   call the Layers in-place/viewport-centre branch or shortcut
   selection-anchor/+10 branch. Stage one page-root insertion, with
   the reversed payload sequence at the front and fresh clones
   selected. The existing `paste_clipboard_to` increments its
   insertion index, so merely passing `Some(0)` would retain payload
   stack order instead of producing the observed order. Keep the
   original nodes and the current selection-anchor invariant, since
   the reference proves selected IDs but not a separate anchor ID.
   Commit exactly one history snapshot on success, none on an
   empty/malformed payload, invalid point, or allocator failure.
5. Route pointer, menu Enter and semantic activation through the same
   shared action. In `widgets/editor_menus/accessibility.rs::layer_items`
   register a stable new action ID. Preserve Layers Paste 71259 and
   Settings 71256. Use the same projected `row_rect` for paint, hit
   and AX, and do not add a new global shortcut. In
   `editor_navigation_host_impl.rs::navigation_menu_effect` use
   Canvas dismissal and focus return rather than a Layers-row return
   target. Both hosts' `widget_host/press.rs::dispatch_layer_context_action`
   must account for the new action, retaining the existing
   collaboration mutation gating and allocator behavior. Do not
   introduce system clipboard reads into this internal route.

## Verification target

The included `openpencil.mjs` uses a disposable browser and a supplied
bundle on new loopback ports. Its baseline mode has been run. Candidate
mode exercises the actual blank menu at both viewport sizes, plus a
selected Frame, the narrow left flip, the measured two clipboard orders,
the wide Enter route, original content and one Undo per populated paste.
It registers OpenPencil's own painted ruler rather than importing Pen's
camera coordinates. Only scratch-loopback document and selection reads
observe results. Activation is from trusted input.

Complement that replay with focused editor-core tests for empty/invalid
no history, allocator failure without partial insertion, one delta,
reverse stacking and Undo. Extend the existing native
`tests/editor_menus.rs` Skia harness for two-width painted and semantic
row bounds, blank hit ownership versus the Inspector or Layers, keyboard
focus, and same action in one Undo. Keep the R45/R49/R53 paste and R129
Settings replay controls passing. Nested-copy coordinates, real OS
clipboard formats, other node kinds and zooms, collision at the bottom,
and keyboard-only opening are separate reference cases.
