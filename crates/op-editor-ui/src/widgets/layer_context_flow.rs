//! Layer / page context-menu row dispatch, split out of `press_flow.rs`
//! to honor the 800-line cap. Re-exported from `press_flow` so both
//! hosts keep their existing `press_flow::…` import paths.

use jian_ops_schema::node::PenNode;
use op_editor_core::clipboard::LayerPasteView;
use op_editor_core::editor_ui_state::editor_menus::{MenuFocus, MenuKind};
use op_editor_core::host_press_transitions as core_press;
use op_editor_core::id_allocator::SequentialIdAllocator;
use op_editor_core::ui_draft::LayerContextTarget;
use op_editor_core::walkers::{find_node, find_parent_and_index};
use op_editor_core::{
    BooleanOp, CollabDocumentMutation, CollabEditSource, CollabGateAction,
    CollabUnsupportedFeature, EditorState, IdAllocError, IdAllocator, NodeId, PenNodeExt, Rect,
};

use crate::widgets::layer_context_menu::LayerContextAction;
use crate::widgets::{editor_workspace, host_canvas_geometry as geometry};

/// Residual host work after [`apply_layer_context_action`]. Both hosts
/// mark dirty afterwards regardless of the variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayerContextStep {
    /// Fully applied by the shared dispatch.
    Done,
    /// Host runs its `apply_group()`.
    Group,
    /// Host runs its `apply_boolean_op(op)`.
    Boolean(BooleanOp),
    /// The host supplies the current rendered boxes before distribution.
    AlignSelection(op_editor_core::AlignAction),
    /// Host re-fits the viewport on the active page.
    Refit,
}

/// Id-minting policy for the context-menu dispatch. Both hosts share the
/// duplicate and paste operations instead of forking the whole match.
enum LayerContextIds<'a> {
    /// Standalone `n{counter}` allocation off the host counter.
    Sequential(&'a mut u64),
    /// Collaboration session allocation from an owner-assigned namespace.
    Allocator(&'a mut dyn IdAllocator),
}

pub(super) fn can_stack_layer(state: &EditorState, id: &NodeId) -> bool {
    state.editor_ui.editor_menus.layer_row.as_ref() == Some(id)
        && state.selection_count() == 1
        && state.is_selected(id)
        && state.is_subtree_unlocked(id)
}

pub(super) fn can_copy_layer(state: &EditorState, id: &NodeId) -> bool {
    state.editor_ui.editor_menus.layer_row.as_ref() == Some(id)
        && state.selection_count() == 1
        && state.is_selected(id)
        && find_node(state.active_children(), id).is_some()
}

pub(super) fn can_delete_layers(state: &EditorState) -> bool {
    !state.selection.is_empty()
        && state
            .selection
            .set
            .iter()
            .all(|id| state.is_subtree_unlocked(id))
}

pub(super) fn can_group_root_layers(state: &EditorState) -> bool {
    state.selection_count() > 1
        && can_delete_layers(state)
        && state.selection.set.iter().all(|id| {
            state
                .active_children()
                .iter()
                .any(|node| node.id_str() == id.as_str())
        })
}

fn allows_unsupported_context_mutation(
    state: &EditorState,
    feature: CollabUnsupportedFeature,
) -> bool {
    state
        .editor_ui
        .collab
        .gate(
            CollabGateAction::Document(CollabDocumentMutation::Unsupported(feature)),
            CollabEditSource::User,
        )
        .is_ok()
}

pub(super) fn can_add_flex(state: &EditorState, id: &NodeId) -> bool {
    allows_unsupported_context_mutation(state, CollabUnsupportedFeature::NodeReplacement)
        && state.can_add_flex_layout(id)
}

pub(super) fn can_flip_layer(state: &EditorState, id: &NodeId) -> bool {
    if !can_stack_layer(state, id) || !state.is_editable(id) {
        return false;
    }
    let roots = state.active_children();
    let Some(node) = find_node(roots, id) else {
        return false;
    };
    if !matches!(node, PenNode::Rectangle(_) | PenNode::Frame(_))
        || node.base().rotation.unwrap_or(0.0).rem_euclid(360.0) != 0.0
    {
        return false;
    }
    // We observed an unturned rectangle under one plain frame and a
    // root frame. Do not reinterpret a rotated/nested coordinate basis.
    match find_parent_and_index(roots, id) {
        Some((None, _)) => true,
        Some((Some(parent), _)) => roots.iter().any(|n| {
            let b = n.base();
            n.id_str() == parent.as_str()
                && matches!(n, PenNode::Frame(f) if f.reusable != Some(true))
                && b.locked != Some(true)
                && b.visible != Some(false)
                && b.flip_x != Some(true)
                && b.flip_y != Some(true)
                && b.rotation.unwrap_or(0.0).rem_euclid(360.0) == 0.0
        }),
        None => false,
    }
}

fn layer_paste_view(state: &EditorState, (w, h): (f32, f32)) -> Option<LayerPasteView> {
    if !editor_workspace::active(state) {
        return None;
    }
    let band = geometry::usable_canvas_rect(state, w, h);
    let stage = geometry::canvas_rect(state, w, h);
    let right = band.origin.x + band.size.x;
    let bottom = band.origin.y + band.size.y;
    // A floating tool column and its gutter sit inside the usable band.
    // Its width is independent of the toolbar's current vertical contents.
    let left = if geometry::toolbar_fits(band.size.x) {
        let tools = geometry::toolbar_rect(state, 0.0, w, h);
        tools.origin.x + tools.size.x + editor_workspace::INSET
    } else {
        band.origin.x
    };
    if left >= right || band.origin.y >= bottom {
        return None;
    }
    let doc = |x, y| geometry::canvas_doc_point_unclamped(state, x, y);
    let tl = doc(left, band.origin.y);
    let br = doc(right, bottom);
    Some(LayerPasteView {
        visible: Rect::xywh(tl.x, tl.y, br.x - tl.x, br.y - tl.y),
        centre: doc((left + right) * 0.5, stage.origin.y + stage.size.y * 0.5),
    })
}

fn stack_layer(state: &mut EditorState, id: NodeId, front: bool) -> Option<bool> {
    if !can_stack_layer(state, &id) {
        return None;
    }
    let children = state.active_children();
    let (parent, _) = find_parent_and_index(children, &id)?;
    let siblings = if let Some(parent) = parent {
        find_node(children, &parent)?.children()?
    } else {
        children
    };
    let edge = if front {
        siblings.first()
    } else {
        siblings.last()
    }?;
    let anchor = NodeId::new(edge.id_str());
    // Pen still lets the user activate the command at the edge. Do not
    // dirty the document or consume an undo entry for that activation.
    if id == anchor {
        return Some(false);
    }
    Some(core_press::with_doc_history(state, |state| {
        if front {
            state.reorder_before(id, anchor)
        } else {
            state.reorder_after(id, anchor)
        }
    }))
}

/// Layer / page context-menu row dispatch.
pub fn apply_layer_context_action(
    state: &mut EditorState,
    next_node_id: &mut u64,
    action: LayerContextAction,
    target: LayerContextTarget,
    now_ms: u64,
    viewport: (f32, f32),
) -> LayerContextStep {
    // Standalone editors retain the normal exhausted-id no-op behavior.
    apply_layer_context_ids(
        state,
        &mut LayerContextIds::Sequential(next_node_id),
        action,
        target,
        now_ms,
        viewport,
    )
    .unwrap_or(LayerContextStep::Done)
}

/// Allocator-aware form of [`apply_layer_context_action`] — every fresh id
/// comes from the collaboration session's namespace.
pub fn apply_layer_context_action_with_allocator(
    state: &mut EditorState,
    allocator: &mut dyn IdAllocator,
    action: LayerContextAction,
    target: LayerContextTarget,
    now_ms: u64,
    viewport: (f32, f32),
) -> Result<LayerContextStep, IdAllocError> {
    apply_layer_context_ids(
        state,
        &mut LayerContextIds::Allocator(allocator),
        action,
        target,
        now_ms,
        viewport,
    )
}

fn apply_layer_context_ids(
    state: &mut EditorState,
    ids: &mut LayerContextIds<'_>,
    action: LayerContextAction,
    target: LayerContextTarget,
    now_ms: u64,
    viewport: (f32, f32),
) -> Result<LayerContextStep, IdAllocError> {
    use LayerContextAction as A;
    use LayerContextTarget as T;
    let step = match (action, target) {
        (A::Copy, T::Layer(id)) => {
            if can_copy_layer(state, &id) {
                let _ = state.copy_selected();
            }
            LayerContextStep::Done
        }
        (A::Paste, T::Layer(id)) => {
            if state.editor_ui.editor_menus.layer_row.as_ref() == Some(&id)
                && state.can_paste_layer_clipboard(&id)
            {
                let view = layer_paste_view(state, viewport);
                match ids {
                    LayerContextIds::Sequential(next) => {
                        let mut allocator =
                            SequentialIdAllocator::for_document(&state.doc, **next)?;
                        if state.paste_layer_clipboard_with_allocator(&id, &mut allocator, view)? {
                            **next = allocator.next_counter();
                        }
                    }
                    LayerContextIds::Allocator(allocator) => {
                        let _ =
                            state.paste_layer_clipboard_with_allocator(&id, *allocator, view)?;
                    }
                }
            }
            LayerContextStep::Done
        }
        (A::PasteHere, T::Canvas) => {
            let Some(point) = state
                .editor_ui
                .layer_context_menu
                .as_ref()
                .filter(|menu| menu.target == T::Canvas)
                .and_then(|menu| menu.canvas_paste_point)
            else {
                return Ok(LayerContextStep::Done);
            };
            if !state.clipboard.is_empty()
                && !state.editor_ui.editor_menus.closing(MenuKind::Layer)
                && allows_unsupported_context_mutation(
                    state,
                    CollabUnsupportedFeature::ClipboardPaste,
                )
            {
                match ids {
                    LayerContextIds::Sequential(next) => {
                        let mut allocator =
                            SequentialIdAllocator::for_document(&state.doc, **next)?;
                        if state.paste_canvas_clipboard_with_allocator(&mut allocator, point)? {
                            **next = allocator.next_counter();
                        }
                    }
                    LayerContextIds::Allocator(allocator) => {
                        let _ = state.paste_canvas_clipboard_with_allocator(*allocator, point)?;
                    }
                }
            }
            LayerContextStep::Done
        }
        (A::PasteToReplace, T::Layer(id)) => {
            if state.editor_ui.editor_menus.layer_row.as_ref() == Some(&id) {
                let source = match ids {
                    LayerContextIds::Sequential(next) => {
                        if !state.can_replace_layer_from_clipboard(&id) {
                            return Ok(LayerContextStep::Done);
                        }
                        let mut allocator =
                            SequentialIdAllocator::for_document(&state.doc, **next)?;
                        let source = state.replace_layer_from_clipboard(&id, &mut allocator)?;
                        if source.is_some() {
                            **next = allocator.next_counter();
                        }
                        source
                    }
                    LayerContextIds::Allocator(allocator) => {
                        state.replace_layer_from_clipboard(&id, *allocator)?
                    }
                };
                if let Some(source) = source {
                    state
                        .editor_ui
                        .editor_menus
                        .return_to_layer_row_on_dismissal(source);
                }
            }
            LayerContextStep::Done
        }
        (A::Duplicate, T::Layer(id)) => {
            // Act on the whole multi-selection when the right-clicked
            // row is part of it; otherwise retarget to just this row.
            if !state.is_selected(&id) {
                state.set_single_selection(id);
            }
            match ids {
                LayerContextIds::Sequential(next_node_id) => {
                    state.commit_history();
                    let _ = state.duplicate_selected(next_node_id, 10.0);
                }
                LayerContextIds::Allocator(allocator) => {
                    // Snapshot before the mutation but push it only once the
                    // clone lands, so an exhausted namespace cannot leave a
                    // no-op entry on the undo stack.
                    let snapshot = state.snapshot_for_history();
                    if state
                        .duplicate_selected_with_allocator(*allocator, 10.0)?
                        .is_some()
                    {
                        state.history_push_past(snapshot);
                    }
                }
            }
            LayerContextStep::Done
        }
        (A::Delete, T::Layer(id)) => {
            if state.editor_ui.editor_menus.layer_row.as_ref() == Some(&id)
                && !can_delete_layers(state)
            {
                return Ok(LayerContextStep::Done);
            }
            // Keep the multi-selection so Delete removes every selected
            // layer, not just the right-clicked one.
            if !state.is_selected(&id) {
                state.set_single_selection(id);
            }
            state.commit_history();
            let _ = state.delete_selected();
            LayerContextStep::Done
        }
        (A::GroupSelection, T::Layer(id)) => {
            if state.editor_ui.editor_menus.layer_row.as_ref() == Some(&id)
                && !can_group_root_layers(state)
            {
                LayerContextStep::Done
            } else {
                LayerContextStep::Group
            }
        }
        (A::FrameSelection, T::Layer(id)) => {
            if state.editor_ui.editor_menus.layer_row.as_ref() != Some(&id)
                || !state.can_frame_layer_selection(&id)
            {
                return Ok(LayerContextStep::Done);
            }
            let frame = match ids {
                LayerContextIds::Sequential(next) => {
                    let mut allocator = SequentialIdAllocator::for_document(&state.doc, **next)?;
                    let frame = state.frame_layer_selection(&id, &mut allocator)?;
                    if frame.is_some() {
                        **next = allocator.next_counter();
                    }
                    frame
                }
                LayerContextIds::Allocator(allocator) => {
                    state.frame_layer_selection(&id, *allocator)?
                }
            };
            if let Some(frame) = frame {
                state
                    .editor_ui
                    .editor_menus
                    .return_to_layer_row_on_dismissal(frame);
            }
            LayerContextStep::Done
        }
        (A::AddFlexLayout, T::Layer(id)) => {
            if !allows_unsupported_context_mutation(
                state,
                CollabUnsupportedFeature::NodeReplacement,
            ) {
                return Ok(LayerContextStep::Done);
            }
            let frame = match ids {
                LayerContextIds::Sequential(next) => {
                    state.add_flex_layout_sequential(&id, *next)?
                }
                LayerContextIds::Allocator(allocator) => state.add_flex_layout(&id, *allocator)?,
            };
            if let Some(frame) = frame {
                let menus = &mut state.editor_ui.editor_menus;
                if menus.layer_row.as_ref() == Some(&id) {
                    menus.return_to_layer_row_on_dismissal(frame);
                } else if matches!(&menus.returned_focus, Some(MenuFocus::LayerRow(row) | MenuFocus::Eye(row)) if row == &id)
                {
                    menus.returned_focus = Some(MenuFocus::LayerRow(frame));
                }
            }
            LayerContextStep::Done
        }
        (A::BringToFront | A::SendToBack, T::Layer(id)) => {
            let _ = stack_layer(state, id, action == A::BringToFront);
            LayerContextStep::Done
        }
        (A::FlipHorizontal | A::FlipVertical, T::Layer(id)) => {
            if can_flip_layer(state, &id) {
                use super::property_panel::shape::{self, ShapeAction};
                shape::apply(
                    state,
                    if action == A::FlipHorizontal {
                        ShapeAction::FlipX
                    } else {
                        ShapeAction::FlipY
                    },
                );
            }
            LayerContextStep::Done
        }
        (A::DistributeHorizontal | A::DistributeVertical, T::Layer(id)) => {
            if state.selection.contains(&id)
                && super::property_panel::move_alignment::distribution_available(state)
            {
                let axis = if action == A::DistributeHorizontal {
                    op_editor_core::AlignAction::DistributeH
                } else {
                    op_editor_core::AlignAction::DistributeV
                };
                if super::property_panel::move_alignment::uses_scene(state) {
                    return Ok(LayerContextStep::AlignSelection(axis));
                }
                if state.align_selected(axis) {
                    state.mark_document_changed();
                }
            }
            LayerContextStep::Done
        }
        // TS boolean rows act on the current selection and push history
        // explicitly (`layer-panel.tsx:389-407`); the host's
        // `apply_boolean_op` does both.
        (
            A::BooleanUnion | A::BooleanSubtract | A::BooleanIntersect | A::BooleanExclude,
            T::Layer(_),
        ) => {
            let op = match action {
                A::BooleanSubtract => BooleanOp::Subtract,
                A::BooleanIntersect => BooleanOp::Intersect,
                A::BooleanExclude => BooleanOp::Exclude,
                _ => BooleanOp::Union,
            };
            LayerContextStep::Boolean(op)
        }
        (A::ToggleLock, T::Layer(id)) => {
            // TS toggleLock runs through mutateWithHistory
            // (document-store-node-actions.ts:176-188).
            core_press::with_doc_history(state, |s| s.toggle_node_locked(&id));
            LayerContextStep::Done
        }
        (A::ToggleVisibility, T::Layer(id)) => {
            // TS toggleVisibility runs through mutateWithHistory
            // (document-store-node-actions.ts:162-174).
            core_press::with_doc_history(state, |s| s.toggle_node_hidden(&id));
            LayerContextStep::Done
        }
        (A::CreateComponent, T::Layer(id)) => {
            let _ = state.create_component_from_node_name(&id);
            LayerContextStep::Done
        }
        (A::DetachComponent | A::DetachInstance, T::Layer(id)) => {
            // Reusable component sheds its flag; a Ref instance
            // materializes into an independent subtree (#22).
            let _ = state.detach_component(&id);
            LayerContextStep::Done
        }
        // Page CRUD pushes history in TS (document-store-pages.ts:19-121)
        // — snapshot-before-mutate, skipped when the guard rejects the op.
        (A::DuplicatePage, T::Page(idx)) => {
            if core_press::with_doc_history(state, |s| s.duplicate_page(idx).is_some()) {
                LayerContextStep::Refit
            } else {
                LayerContextStep::Done
            }
        }
        (A::MovePageUp, T::Page(idx)) => {
            core_press::with_doc_history(state, |s| s.move_page_up(idx));
            LayerContextStep::Done
        }
        (A::MovePageDown, T::Page(idx)) => {
            core_press::with_doc_history(state, |s| s.move_page_down(idx));
            LayerContextStep::Done
        }
        (A::DeletePage, T::Page(idx)) => {
            let deleting_active = idx == state.ui.active_page_index;
            if core_press::with_doc_history(state, |s| s.remove_page(idx)) && deleting_active {
                LayerContextStep::Refit
            } else {
                LayerContextStep::Done
            }
        }
        (A::RenamePage, T::Page(idx)) => {
            if state.start_rename_page(idx) {
                if let Some(rename) = state.ui.layer_rename.as_mut() {
                    rename.input.touch(now_ms);
                }
            }
            LayerContextStep::Done
        }
        (A::RenameLayer, T::Layer(id)) => {
            if state.start_rename_layer(id) {
                if let Some(rename) = state.ui.layer_rename.as_mut() {
                    rename.input.touch(now_ms);
                }
            }
            LayerContextStep::Done
        }
        // Mismatched action/target — no-op.
        _ => LayerContextStep::Done,
    };
    Ok(step)
}
