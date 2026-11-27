use super::*;

const W: f32 = 1298.0;
const H: f32 = 1029.0;

#[test]
fn palette_is_fixed_and_scales_around_its_measured_top_centre() {
    let mut state = EditorState::new();
    toggle(&mut state, View::Commands, 1_000);
    let body = Surface::new(&state, View::Commands, W, H).unwrap();
    assert!((body.card.origin.y - 144.05).abs() < 0.02);
    assert_eq!(body.card.origin.x, 369.0);
    assert_eq!(body.card.size, Point2D::new(560.0, 448.0));
    let first = Motion::for_view(&state, View::Commands, 1_000).unwrap();
    assert_eq!((first.scale, first.opacity), (0.98, 0.0));
    state
        .editor_ui
        .editor_navigation
        .begin_palette_frame(1_020, false);
    let middle = Motion::for_view(&state, View::Commands, 1_070).unwrap();
    assert!((middle.opacity - 0.8392).abs() < 0.002);
    let mid_box = body.scale_rect(body.card, middle.scale);
    assert_eq!(mid_box.origin.y, body.card.origin.y);
    assert!((mid_box.origin.x + mid_box.size.x * 0.5 - 649.0).abs() < 0.001);
    assert_eq!(next_frame(&state, 1_119), Some(1_120));
    assert_eq!(next_frame(&state, 1_120), None);
    assert_eq!(
        Motion::for_view(&state, View::Commands, 1_120)
            .unwrap()
            .opacity,
        1.0
    );
    dismiss(&mut state, 1_200);
    assert!(!owns_text(&state));
    assert_eq!(visual_view(&state, 1_200), Some(View::Commands));
    state
        .editor_ui
        .editor_navigation
        .begin_palette_frame(1_205, false);
    assert!(
        (Motion::for_view(&state, View::Commands, 1_255)
            .unwrap()
            .opacity
            - 0.1608)
            .abs()
            < 0.002
    );
    state
        .editor_ui
        .editor_navigation
        .begin_palette_frame(1_305, false);
    assert_eq!(visual_view(&state, 1_305), None);
}

#[test]
fn clipped_palette_wheel_and_keyboard_do_not_move_its_search_header() {
    let mut state = EditorState::new();
    state.editor_ui.reduced_motion = true;
    toggle(&mut state, View::Commands, 0);
    let w = 520.0;
    let h = 470.0;
    let first = Surface::new(&state, View::Commands, w, h).unwrap();
    assert_eq!(first.card.origin.x, 16.0);
    assert!(first.card.origin.y + first.card.size.y <= h - 16.0);
    assert!(first.visible_row_rect(first.rows.len() - 1).is_none());
    assert!(first.max_offset > 0.0);
    assert_eq!(
        scroll(
            &mut state,
            first.body.origin + Point2D::new(20.0, 30.0),
            -700.0,
            w,
            h,
            0
        ),
        Some(true)
    );
    let last = Surface::new(&state, View::Commands, w, h).unwrap();
    let last_row = last.visible_row_rect(last.rows.len() - 1).unwrap();
    let point = last_row.origin + last_row.size * 0.5;
    assert_eq!(
        action_at(&state, point, w, h, 0),
        Some(Action::Tool(Tool::Pen))
    );
    assert!(action_at(
        &state,
        first.input_rect().origin + Point2D::splat(5.0),
        w,
        h,
        0
    )
    .is_none());
    assert_eq!(last.card, first.card);
    assert_eq!(last.input_rect(), first.input_rect());
    assert_eq!(next_frame(&state, 0), None);
    assert_eq!(
        Motion::for_view(&state, View::Commands, 0).unwrap().opacity,
        1.0
    );
    dismiss(&mut state, 0);
    assert_eq!(visual_view(&state, 0), None);
}

#[test]
fn deferred_text_is_not_double_inserted_and_disabled_actions_do_not_run() {
    let mut state = EditorState::new();
    toggle(&mut state, View::Commands, 0);
    let plain = (false, false, false);
    assert_eq!(
        key(&mut state, "u", Some("u"), plain, true, (W, H), 0),
        Outcome::DeferText
    );
    assert!(state.editor_ui.editor_navigation.input.text().is_empty());
    assert!(text(&mut state, "undo", 0));
    assert_eq!(
        key(&mut state, "Enter", None, plain, true, (W, H), 0),
        Outcome::Handled
    );
    assert!(owns_text(&state));
    assert_eq!(
        key(&mut state, "a", None, (true, false, false), true, (W, H), 0),
        Outcome::Handled
    );
    assert!(text(&mut state, &"界".repeat(300), 0));
    assert_eq!(
        state
            .editor_ui
            .editor_navigation
            .input
            .text()
            .chars()
            .count(),
        256
    );
}

#[test]
fn embedded_palette_does_not_offer_an_unavailable_file_action() {
    let mut state = EditorState::new();
    state.editor_ui.embed = op_editor_core::EmbedHost::VsCode;
    assert!(!rows(&state, View::Commands)
        .iter()
        .any(|row| row.action == Action::Dashboard));
}
