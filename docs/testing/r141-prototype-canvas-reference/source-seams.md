# OpenPencil seams for canvas linking

Read against integrated `44e0d1634` and Jian `72d9ec0`. This is a
proposal for reusing the shipped authoring and playback paths, not a
description of an implemented connector. No renderer, preset, importer,
or file-format extension is needed for the proposed first slice.

## What R120 already owns

The integrated R120 artifact registered bare Frame B first as `/b`,
then A as the entry route `/`. The source button on A was edited in the
Inspector to push B with Fade 800 ms, and the button on B was edited
to go back. Real Play clicks took A → B → A. File Save returned 200
with SHA-256 `d7b5f59526504013766983e99c89b2251515ec2c7bf3b9922da483fb7e123b24`.
I read the coordinator's existing `target/pen-alignment-r120/final/product.json`
and `saved.op`. Those inputs and the repo's integrated evidence agree.
R120 explicitly leaves visible canvas linking and route management open.
[R120 run and scope](../r120-author-prototype-screens/README.md) ·
[R120 machine receipt](../r120-author-prototype-screens/evidence.json)

| Owner | Existing seam | Use for the connector |
| --- | --- | --- |
| Page and source selection | `EditorState::active_children` resolves the active document page, `SelectionState` keeps the ordered set and anchor, and `resolve_canvas_depth_targets` resolves the entered scope. `set_active_page` clears editor selection. | Capture the one selected editable source by page ID, node ID, document revision and intended action. Keep that source stable through the gesture. Don't pretend that another page's frame has bounds on the active canvas. |
| Canvas layout and pointer space | `CanvasViewport::from_editor` takes the active resolved scene. The Web/Native canvas press ladders use `LayoutScene::node_path_at_doc_point` and the shared screen-to-document conversions in `host_canvas_geometry`. Canvas region, Inspector and toolbar exclusion use the workspace layout. | Add a shared transient overlay with one layout for paint, hit, hover and accessibility. On-page targets can use resolved Frame geometry. For a different page, expose a real page-qualified visual drop target rather than measuring an invisible frame. |
| Gesture ownership | Web/Native `press_canvas_tiers.rs` already prioritize owned controls such as the gradient endpoint before general move, resize or marquee. The Web cursor/release paths are `cursor_input.rs` and `release_input.rs`, and Native uses `cursor_move_drags.rs` and `release.rs`. | Route one draft to both hosts. Only its rendered handle begins it. Higher overlays still win; a captured gesture must not also move or resize the node. End without a write on Escape, invalid release, stale source, editability loss or window blur. |
| Screen registration and targets | `prototype_screens::mark_selected_frame_as_screen` registers one editable top-level Frame and reserves the first Frame's entry route. `interaction_context` returns slash routes across the document, active page first and deduplicated. | Require an already registered source screen and a uniquely resolved, eligible existing destination. A drop must not change a marker or invent a route. The present picker returns strings; lift a shared page/frame/route descriptor for both UI surfaces. |
| Interaction write and Inspector | `interaction_edit.rs` models triggers/actions and constructs quoted route literals. `interaction_edit_apply.rs` edits the node's `events` through `PatchNodeData`. The existing Inspector summary, rows and menus read the result and own transition kind and duration. | Use one Core operation on the captured source/action slot. On a fresh source insert one `onTap` push. On an explicitly selected existing action change only its destination, preserving the verb, transition and unrelated actions. Do not silently take the first of multiple actionable links. |
| Undo and synchronization | `snapshot_for_history` keeps document, active page and selection. `history_push_past` marks the document changed and clears redo. Existing interaction edits commit after detecting a changed map. | Preview the line without altering `events`, revision, history or disk. Validate against the captured source at release and commit exactly once only if the authored map changes. A canceled, invalid, repeated or stale drop must not consume an Undo. |
| Play | Both host entries call `PreviewSession`. Routed mode projects all marked screens into a runtime document and installs `ScreenRouter`; base mode and Slides are separate. Runtime hit/input and the transition clock already consume the same events. | No new navigation or animation engine. Play must use the authored action on the actual button. Tear down the editor-only overlay on entry. Verify against route paints and the saved file, not a direct route or screen-switcher command. |

Selection and page APIs are in [selection](../../../crates/op-editor-core/src/selection.rs),
[selection resolution](../../../crates/op-editor-core/src/selection_resolve.rs),
[active document roots](../../../crates/op-editor-core/src/mutators.rs) and
[page mutators](../../../crates/op-editor-core/src/page_mutators.rs).
Relevant view and input seams are [canvas geometry](../../../crates/op-editor-ui/src/widgets/host_canvas_geometry.rs),
[canvas builder](../../../crates/op-editor-ui/src/widgets/canvas_viewport/builders.rs),
[Web canvas press](../../../crates/op-host-web/src/widget_host/press_canvas_tiers.rs),
[Web cursor](../../../crates/op-host-web/src/widget_host/cursor_input.rs),
[Web release](../../../crates/op-host-web/src/widget_host/release_input.rs),
[Native canvas press](../../../crates/op-host-native/src/widget_host/press_canvas_tiers.rs),
[Native cursor](../../../crates/op-host-native/src/widget_host/cursor_move_drags.rs) and
[Native release](../../../crates/op-host-native/src/widget_host/release.rs).
The recent [shared gradient host](../../../crates/op-editor-ui/src/widgets/primary_gradient/host.rs)
is an example of a dedicated shared overlay owner, not a mandate for the
gradient-specific Escape policy. Here Escape should cancel.

For the write, see [screen registration](../../../crates/op-editor-core/src/prototype_screens.rs),
[interaction model](../../../crates/op-editor-core/src/interaction_edit.rs),
[interaction commands and context](../../../crates/op-editor-core/src/interaction_edit_apply.rs),
[page-aware patch dispatch](../../../crates/op-editor-core/src/command_apply.rs),
[Inspector summary and rows](../../../crates/op-editor-ui/src/widgets/property_panel_interactions.rs),
[menus](../../../crates/op-editor-ui/src/widgets/property_panel_interactions_menu.rs) and
[history](../../../crates/op-editor-core/src/history.rs).
The Inspector calls `apply_selected_interaction_edit`. A drag should
validate the captured page and source before using that selected-node path,
or use the page-qualified equivalent. Chaining Add trigger, change kind and
set destination as separate public edits is not one transaction. Reuse the
underlying action construction and match the existing transition-preserving
parameter rewrite. Leave the rest of the raw map, including unrecognized
entries, intact.

## Cross-page target identity matters

In the mounted Jian schema, `screen_projection::collect_screens` only
projects top-level marked Frames with slash paths. Its nonresponsive
duplicate routing uses first-wins document order. Breakpoint variants
have separate rules. The Inspector's active-first string dedup is useful
for display but isn't a stable screen identity for hit testing. The first
slice should use unambiguous routes only and reject a missing/changed or
ambiguous target at commit. Registration already rejects a new mark on a
hidden or locked Frame, but the route collector is not itself a full
design visibility/editability filter.
[Mounted screen projection](../../../vendor/jian/crates/jian-ops-schema/src/screen_projection.rs)

The proposed small cross-page affordance is an off-page target tray
owned by the same canvas gesture. Each target identifies its document
page, Frame and route. Hover paints a genuine target state and the
connector endpoint stops on that target. While held, leave the authoring
page and source selection alone. A committed off-page connection can
end at a labeled off-page marker, with visibility derived from current
selection and events. On-page and off-page layout need not have the same
target shape, but both must commit through the same operation and preserve
the same source semantics. Do not add a duplicate link store or serialize
screen coordinates. Color, curvature, placement and visual metrics are
OpenPencil design choices until a comparable Pen interaction is observed.

## Keep runtime and presentation separate

`PreviewSession::enter_with_host_motion_preference` handles authored
route projection, pointer dispatch and the existing transition clock in
both hosts. Its native GL auto-wire fallback operates on a preview-only
clone and is skipped once the document has any authored route. The
acceptance registers both Frames explicitly and uses real tap hit targets.
Slides skips routed projection altogether. No generic presentation
switch, browser hyperlink or generated navigation should make a
connector test pass.
[Web Preview entry](../../../crates/op-host-web/src/preview_host.rs) ·
[Native Preview entry](../../../crates/op-host-native/src/widget_host/mode_transition_host.rs) ·
[Preview session](../../../crates/op-preview-core/src/session.rs) ·
[runtime input](../../../crates/op-preview-core/src/input_event.rs) ·
[transition clock](../../../crates/op-preview-core/src/transition.rs)

Focused follow-up tests can cover invalid and no-op drops, captured owner
cancellation, an exact one-step add or retarget, unknown-event preservation,
and paint/hit agreement at both viewport widths. The separate
[local acceptance](acceptance.md) then checks the actual canvas gesture,
Inspector, Play and the disk/cold reader in one disposable run.
