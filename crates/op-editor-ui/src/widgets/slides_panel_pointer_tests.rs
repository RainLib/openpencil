//! Press/release and reorder gestures for the Slides rail.

use super::*;
use crate::widgets::slides_panel::DRAG_THRESHOLD_PX;

#[test]
fn pointer_release_selects_and_activates_that_slide() {
    let mut deck = deck_state(THREE_BOARDS);
    let (_, layout) = laid_out(&deck);
    let point = row_centre(&layout, 1);
    assert_eq!(
        press(&mut deck, &layout, point),
        SlidesPress::Claimed(Some(SlidesPanelTarget::Slide(1)))
    );
    assert!(deck.selection.is_empty(), "press only seeds the gesture");
    assert_eq!(
        release_plain(&mut deck, &layout),
        SlidesRelease::Activate {
            index: 1,
            framing: SlideFraming::PointerSelection { reselect: false },
        }
    );
    assert_eq!(deck.selection.set, [NodeId::new("slide-2")]);
    assert_eq!(deck.editor_ui.slides_panel.pressed, None);
    assert!(deck.history.past.is_empty(), "selection is not an edit");
}

#[test]
fn only_plain_pointer_selection_uses_the_selection_framing() {
    let mut deck = deck_state(THREE_BOARDS);
    let (chips, layout) = laid_out(&deck);
    let target = SlidesPanelTarget::Slide(1);
    let navigate = SlidesRelease::Activate {
        index: 1,
        framing: SlideFraming::Navigate,
    };
    assert_eq!(activate(&mut deck, target, true), navigate);
    press(&mut deck, &layout, row_centre(&layout, 1));
    assert_eq!(release(&mut deck, &layout, &chips, true), navigate);
    deck.editor_ui.canvas_direct_select_held = true;
    press(&mut deck, &layout, row_centre(&layout, 1));
    assert_eq!(release(&mut deck, &layout, &chips, false), navigate);
    deck.editor_ui.canvas_direct_select_held = false;
    deck.editor_ui.touch = true;
    press(&mut deck, &layout, row_centre(&layout, 1));
    assert_eq!(release(&mut deck, &layout, &chips, false), navigate);
    assert!(deck.selection.is_empty());
}

#[test]
fn a_press_off_the_rail_is_not_the_panels() {
    let mut deck = deck_state(THREE_BOARDS);
    let (_, layout) = laid_out(&deck);
    assert_eq!(
        press(&mut deck, &layout, Point2D::new(900.0, 400.0)),
        SlidesPress::Missed
    );
    assert_eq!(release_plain(&mut deck, &layout), SlidesRelease::Idle);
}

#[test]
fn releasing_off_the_pressed_row_cancels() {
    let mut deck = deck_state(THREE_BOARDS);
    let (_, layout) = laid_out(&deck);
    press(&mut deck, &layout, row_centre(&layout, 0));
    // The cursor wandered onto a different row without travelling far
    // enough to be a drag: neither slide activates.
    deck.editor_ui.slides_panel.hover = Some(SlidesPanelTarget::Slide(2));
    assert_eq!(release_plain(&mut deck, &layout), SlidesRelease::Cancelled);
}

#[test]
fn dragging_a_row_past_a_neighbour_reorders() {
    let mut deck = deck_state(THREE_BOARDS);
    deck.set_single_selection(NodeId::new("slide-2"));
    let (_, layout) = laid_out(&deck);
    press(&mut deck, &layout, row_centre(&layout, 0));
    let target = row_centre(&layout, 2);
    assert!(cursor_move(&mut deck, &layout, target), "the drag moved");
    assert_eq!(
        release_plain(&mut deck, &layout),
        SlidesRelease::Reorder { from: 0, to: 1 },
        "dropping on row 2's lower half lands after row 1"
    );
    assert_eq!(deck.selection.set, [NodeId::new("slide-2")]);
}

#[test]
fn a_drag_dropped_where_it_started_changes_nothing() {
    let mut deck = deck_state(THREE_BOARDS);
    let (_, layout) = laid_out(&deck);
    let start = row_centre(&layout, 1);
    press(&mut deck, &layout, start);
    cursor_move(&mut deck, &layout, Point2D::new(start.x, start.y + 1.0));
    assert!(!deck.editor_ui.slides_panel.drag.unwrap().started);
    cursor_move(
        &mut deck,
        &layout,
        Point2D::new(start.x, start.y + DRAG_THRESHOLD_PX + 1.0),
    );
    cursor_move(&mut deck, &layout, start);
    assert_eq!(release_plain(&mut deck, &layout), SlidesRelease::Cancelled);
    assert!(deck.selection.is_empty());
    assert!(deck.history.past.is_empty());
}

#[test]
fn projected_order_only_commits_inside_the_scroll_band() {
    let mut deck = deck_state(THREE_BOARDS);
    let (chips, layout) = laid_out(&deck);
    let tabs = tab_row_desc(&deck);
    let labels = action_labels(&deck, 0);
    let render = |state: &EditorState| widget(None, state, &tabs, labels.labels(), &layout, 0);
    let first = row_centre(&layout, 0);
    let last = row_centre(&layout, 2);
    let present = layout.actions.present;
    for outside in [
        Point2D::new(900.0, last.y),
        present.origin + present.size * 0.5,
    ] {
        press(&mut deck, &layout, first);
        cursor_move(&mut deck, &layout, last);
        let preview = render(&deck);
        assert_eq!([0, 1, 2].map(|slot| preview.source_index(slot)), [1, 0, 2]);
        assert_eq!(preview.ghost_slot, Some(1));
        assert_eq!(
            slides(&deck),
            chips,
            "the preview never writes the document"
        );
        let (owns, changed) = SidebarPointerSurface::Slides(&layout).hover(&mut deck, outside);
        assert!(
            owns && changed,
            "moving outside hides the preview but keeps capture"
        );
        let outside = render(&deck);
        assert!(outside.projection.is_none() && outside.ghost_slot.is_none());
        assert_eq!(release_plain(&mut deck, &layout), SlidesRelease::Cancelled);
    }
    press(&mut deck, &layout, last);
    cursor_move(&mut deck, &layout, Point2D::new(900.0, first.y));
    cursor_move(&mut deck, &layout, Point2D::new(first.x, first.y - 1.0));
    let preview = render(&deck);
    assert_eq!([0, 1, 2].map(|slot| preview.source_index(slot)), [2, 0, 1]);
    assert_eq!(
        release_plain(&mut deck, &layout),
        SlidesRelease::Reorder { from: 2, to: 0 }
    );
}

#[test]
fn a_new_document_revision_or_the_stage_invalidates_an_armed_drop() {
    let mut deck = deck_state(THREE_BOARDS);
    let (_, layout) = laid_out(&deck);
    for stage in [false, true] {
        press(&mut deck, &layout, row_centre(&layout, 0));
        cursor_move(&mut deck, &layout, row_centre(&layout, 2));
        if stage {
            deck.editor_ui.preview.mode = true;
        } else {
            deck.mark_document_changed();
        }
        assert_eq!(release_plain(&mut deck, &layout), SlidesRelease::Cancelled);
        assert!(deck.history.past.is_empty());
    }
}

#[test]
fn landing_fades_only_after_a_real_move_and_skips_reduced_motion() {
    let mut deck = deck_state(THREE_BOARDS);
    let document = deck.doc.clone();
    commit_reorder(&mut deck, "slide-1", 1, 100);
    assert_eq!(landing_at(&deck, 100), Some((1, 0.0)));
    let (_, mid) = landing_at(&deck, 160).expect("a frame during the landing");
    assert!(mid > 0.0 && mid < 1.0);
    assert_eq!(deck.history.past.len(), 1);
    sample_reorder(&mut deck, 220);
    assert!(deck.editor_ui.slides_panel.landing.is_none());
    assert!(deck.undo());
    assert_eq!(deck.doc, document);
    assert!(!deck.undo());

    deck.editor_ui.reduced_motion = true;
    commit_reorder(&mut deck, "slide-1", 1, 300);
    assert!(deck.editor_ui.slides_panel.landing.is_none());
    assert_eq!(slides(&deck)[1].id, "slide-1");
    assert!(deck.undo());
    assert_eq!(deck.doc, document);
    commit_reorder(&mut deck, "slide-1", 0, 330);
    assert!(deck.history.past.is_empty());
}
