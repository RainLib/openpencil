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
    cursor_move(
        &mut deck,
        &layout,
        Point2D::new(start.x, start.y + DRAG_THRESHOLD_PX + 1.0),
    );
    assert_eq!(release_plain(&mut deck, &layout), SlidesRelease::Cancelled);
}
