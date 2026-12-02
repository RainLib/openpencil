use super::*;
use crate::widgets::editor_menus::move_tools;
use crate::widgets::test_capture_backend::CaptureBackend;
use op_editor_core::ThemeMode;

fn editor() -> EditorState {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.theme_mode = ThemeMode::Light;
    state.editor_ui.reduced_motion = true;
    state
}

fn painted(state: &EditorState, rect: Rect) -> CaptureBackend {
    let mut backend = CaptureBackend::default();
    Toolbar::for_editor(state).paint(
        &mut PaintCx {
            backend: &mut backend,
        },
        rect,
    );
    backend
}

fn rail_with_main_column_at_292(state: &EditorState) -> Rect {
    let toolbar = Toolbar::for_editor(state);
    let top = if toolbar.hides_sidebar_circle() {
        292.0
    } else {
        248.0
    };
    Rect::xywh(8.0, top, 36.0, toolbar.intrinsic_height())
}

#[test]
fn r86_light_rail_paints_selected_and_quiet_regions_without_moving_the_slots() {
    let mut state = editor();
    let rail = rail_with_main_column_at_292(&state);
    let body = Color::rgb_u8(250, 250, 250);
    let selection = Rect::xywh(12.0, 296.0, 28.0, 28.0);
    let frame = Rect::xywh(12.0, 448.0, 28.0, 28.0);
    let frame_wash = Color::rgba_u8(2, 2, 2, 0.05);

    for tool in [Tool::Select, Tool::Scale] {
        op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, tool);
        state.editor_ui.toolbar_hover = Some(ToolbarHover::Tool(Tool::Frame));
        let idle_selection = painted(&state, rail);
        let bar = Toolbar::for_editor(&state);
        assert_eq!(bar.slots(rail)[1].rect, selection);
        assert!(idle_selection
            .round_fills
            .contains(&(selection, 14.0, body)));
        assert!(idle_selection
            .round_fills
            .contains(&(frame, 14.0, frame_wash)));
        assert_eq!(
            idle_selection
                .round_fills
                .contains(&(Rect::xywh(8.0, 248.0, 36.0, 36.0), 18.0, body)),
            !bar.hides_sidebar_circle()
        );
        for xy in [Point2D::new(26.0, 338.0), Point2D::new(10.0, 310.0)] {
            assert!(bar.owns_surface(rail, xy));
            assert_eq!(bar.hit_test(rail, xy), None);
        }
        let glyph_ink = Color::rgb_u8(39, 39, 42);
        assert!(idle_selection
            .svg_strokes
            .iter()
            .any(|(_, pt, size, color, stroke)| {
                (*pt, *size, *color, *stroke) == (Point2D::new(20.0, 324.0), 12.0, glyph_ink, 0.75)
            }));

        state.editor_ui.toolbar_hover = Some(ToolbarHover::Tool(tool));
        let hover = painted(&state, rail);
        assert!(hover
            .round_fills
            .contains(&(selection, 14.0, LIGHT_SELECTED_HOVER)));
        assert!(!hover.round_fills.iter().any(|(rect, _, _)| *rect == frame));
    }
}

#[test]
fn r86_light_move_tools_reuses_the_rail_cursor_and_paints_local_row_feedback() {
    let mut state = editor();
    move_tools::toggle(&mut state, 0);
    state.editor_ui.editor_menus.move_tools_hover = Some(1);
    let mut backend = CaptureBackend::default();
    move_tools::paint(&mut backend, &state, (820.0, 900.0), 0);
    let top = if Toolbar::for_editor(&state).hides_sidebar_circle() {
        303.0
    } else {
        325.0
    };
    assert!(backend.round_fills.contains(&(
        Rect::xywh(55.0, top, 118.0, 28.0),
        6.0,
        LIGHT_SELECTED_HOVER,
    )));
    assert!(backend
        .svg_strokes
        .iter()
        .any(|(path, at, size, ink, stroke)| {
            path == "M3.75 3.75 21.75 9.75 12.75 12.75 9.75 21.75Z"
                && (*at, *size, *ink, *stroke)
                    == (
                        Point2D::new(77.0, top - 22.0),
                        16.0,
                        Color::rgb_u8(113, 113, 122),
                        1.0,
                    )
        }));
}

#[test]
fn r86_light_frame_has_filled_crossings_on_the_measured_half_pixel_grid() {
    let state = editor();
    let backend = painted(&state, rail_with_main_column_at_292(&state));
    let ink = Color::rgb_u8(39, 39, 42);
    for rect in [
        Rect::xywh(21.5, 456.0, 1.0, 12.0),
        Rect::xywh(29.5, 456.0, 1.0, 12.0),
        Rect::xywh(20.0, 457.5, 12.0, 1.0),
        Rect::xywh(20.0, 465.5, 12.0, 1.0),
    ] {
        assert!(backend.rect_fills.contains(&(rect, ink)), "{rect:?}");
    }
}
