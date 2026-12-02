use super::*;

#[test]
fn neutral_camera_hover_selection_and_focus_are_distinct_on_skia() {
    for view in VIEWS {
        for (theme, idle, hover, selected, ring) in [
            (
                ThemeMode::Dark,
                [35, 34, 37],
                [49, 49, 51],
                [40, 55, 81],
                [59, 130, 246],
            ),
            (
                ThemeMode::Light,
                [250, 250, 250],
                [235, 235, 235],
                [213, 228, 252],
                [49, 115, 229],
            ),
        ] {
            let mut host = new_host(false);
            host.editor_state_mut().editor_ui.theme_mode = theme;
            paint(&mut host, view, "");
            let (id, bounds) = named(&tree(&mut host, view), "R48 C");
            let c = center(bounds);
            let away = Point2D::new(view.0 * 0.76, view.1 * 0.84);
            let old = host.editor_state().doc.clone();
            pointer(&mut host, view, c);
            host.apply_cursor_move(away.x, away.y);
            let mut picked = paint(&mut host, view, "");
            assert_eq!(pixel(&mut picked, 360.0, 432.0), selected);
            let camera = host.editor_state().viewport;
            assert!(host.apply_escape());
            assert!(host.editor_state().selection.is_empty());
            let mut neutral = paint(&mut host, view, "");
            assert_eq!(host.editor_state().viewport, camera);
            assert_eq!(pixel(&mut neutral, 360.0, 432.0), idle);
            assert_eq!(pixel(&mut neutral, c.x, c.y), [112, 169, 248]);

            assert!(host.apply_cursor_move(c.x, c.y));
            let mut hovered = paint(&mut host, view, "");
            assert_eq!(pixel(&mut hovered, 360.0, 432.0), hover);
            host.editor_state_mut().tool = op_editor_core::Tool::Hand;
            assert!(
                host.apply_cursor_move(away.x, away.y),
                "clearing the row hover alone requests a redraw"
            );
            let mut exited = paint(&mut host, view, "");
            assert_eq!(pixel(&mut exited, 360.0, 432.0), idle);
            assert!(!host.apply_cursor_move(away.x, away.y));
            host.editor_state_mut().tool = op_editor_core::Tool::Select;
            assert!(host.apply_cursor_move(c.x, c.y));
            assert!(host.apply_press(c.x, c.y, view.0, view.1));
            let mut held = paint(&mut host, view, "");
            assert_eq!(pixel(&mut held, 360.0, 432.0), hover);
            assert!(host.editor_state().selection.is_empty());
            host.apply_cursor_move(389.0, c.y);
            host.apply_release_with_viewport(view.0, view.1);
            assert!(host.editor_state().selection.is_empty());

            assert!(host.apply_a11y_action(id.0, true));
            let mut focused = paint(&mut host, view, "");
            assert_eq!(pixel(&mut focused, 360.0, 432.0), idle);
            assert_eq!(pixel(&mut focused, 21.0, 432.0), ring);
            assert_eq!(active(&tree(&mut host, view)), Some("R48 C"));

            let present = center(named(&tree(&mut host, view), "Present").1);
            pointer(&mut host, view, present);
            assert_eq!(
                host.editor_state()
                    .preview_slideshow()
                    .unwrap()
                    .current_board(),
                Some("r48-c"),
                "the unselected rail still presents the nearest board"
            );
            let mut stage = paint(&mut host, view, "");
            assert_eq!(
                pixel(&mut stage, view.0 / 2.0, view.1 / 2.0),
                [112, 169, 248]
            );
            assert_eq!(host.editor_state().doc, old);
            assert!(host.editor_state().history.past.is_empty());
        }
    }
}
