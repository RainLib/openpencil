//! Selection-overlay tests — single/multi select chrome, dimension capsule, node-drag suppression and drop indicator.
//!
//! Split out of `canvas_viewport_tests.rs` to keep every file under
//! the repository's 800-line cap. Shared fixtures (`RecordingBackend`,
//! scene builders, transform-replay helpers) stay in that spine.

use super::*;

#[test]
fn single_selection_overlay_omits_name_and_paints_dimensions() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![named_rect_node("n2", "Schedule Card 1")];
    state.set_single_selection(op_editor_core::NodeId::new("n2"));
    let scene = sample_scene();
    let viewport = CanvasViewport::from_editor(&state, &scene);
    let mut backend = RecordingBackend::default();
    {
        let mut cx = PaintCx {
            backend: &mut backend,
        };
        viewport.paint(&mut cx, Rect::xywh(0.0, 0.0, 800.0, 600.0));
    }

    assert!(!backend.texts.iter().any(|text| text == "Schedule Card 1"));
    assert!(
        backend
            .texts
            .iter()
            .all(|text| !text.starts_with("Selected:")),
        "single-select overlay must not paint a count label"
    );
    assert!(
        backend.texts.iter().any(|text| text == "120 × 40"),
        "single-select overlay should paint bottom dimensions; texts: {:?}",
        backend.texts
    );
}

#[test]
fn single_selection_has_four_grips_and_white_text_on_its_dimension_chip() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![named_rect_node("n2", "Schedule Card 1")];
    state.set_single_selection(op_editor_core::NodeId::new("n2"));
    let scene = sample_scene();
    let viewport = CanvasViewport::from_editor(&state, &scene);
    let mut backend = RecordingBackend::default();
    {
        let mut cx = PaintCx {
            backend: &mut backend,
        };
        viewport.paint(&mut cx, Rect::xywh(0.0, 0.0, 800.0, 600.0));
    }

    let color = backend
        .texts
        .iter()
        .zip(backend.text_colors.iter())
        .find_map(|(text, color)| (text == "120 × 40").then_some(*color))
        .expect("selected dimensions label should be painted");
    assert_eq!(color, Color::WHITE.to_jian());
    let grip_count = backend
        .fill_rects
        .iter()
        .filter(|r| r.size == Point2D::splat(8.0))
        .count();
    assert_eq!(grip_count, 4);
}

#[test]
fn live_browser_canvas_chrome_hides_handles_without_clearing_selection() {
    use op_editor_core::{browser_layer, NodeId};
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0.0","children":[
          {"type":"rectangle","id":"browser","role":"openpencil:browser-layer:v1",
           "explain":"{\"url\":\"https://example.org/\"}","x":40,"y":40,"width":360,"height":420}
        ]}"#,
    )
    .unwrap()
    .value;
    let id = NodeId::new("browser");
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.set_single_selection(id.clone());
    browser_layer::set_inline_capability(&mut state, true);
    let scene = op_pen_loader::editor_state_to_layout_scene(&state);
    assert!(CanvasViewport::from_editor(&state, &scene)
        .selection_label
        .is_some());

    browser_layer::set_inline_active(&mut state, true);
    let viewport = CanvasViewport::from_editor(&state, &scene);
    assert!(viewport.selected_set.is_empty() && viewport.selection_label.is_none());
    assert!(!viewport.selection_transform_enabled);
    assert_eq!(state.selection.anchor, id);

    browser_layer::set_inline_active(&mut state, false);
    assert!(CanvasViewport::from_editor(&state, &scene)
        .selection_label
        .is_some());
}

#[test]
fn scale_union_uses_live_draft_grips_and_dimensions() {
    use crate::widgets::selection_scale::ScaleGesture;
    use op_editor_core::{EditorState, NodeId, Tool, Viewport};
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0.0","children":[
          {"type":"rectangle","id":"a","x":40,"y":40,"width":50,"height":40},
          {"type":"rectangle","id":"b","x":120,"y":60,"width":40,"height":60}
        ]}"#,
    )
    .unwrap()
    .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.agent_settings.snap_to_objects = false;
    state.viewport = Viewport::IDENTITY;
    state.tool = Tool::Scale;
    state.set_single_selection(NodeId::new("a"));
    state.toggle_selection(NodeId::new("b"));
    let scene = op_pen_loader::editor_state_to_layout_scene(&state);
    let canvas_rect = Rect::xywh(0., 0., 800., 600.);
    let mut gesture =
        ScaleGesture::begin(&state, &scene, canvas_rect, Point2D::new(160., 120.)).unwrap();
    let original = state.doc.clone();
    gesture.update(&state, Point2D::new(220., 140.), false);
    let cache = op_pen_loader::SceneBuildCache::default();
    let (draft, _) = gesture.preview(&state, &cache).unwrap();
    let mut canvas = CanvasViewport::from_editor(&state, &draft);
    canvas.set_scale_preview_geometry(&state, Some(&gesture));
    let mut backend = RecordingBackend::default();
    canvas.paint(
        &mut PaintCx {
            backend: &mut backend,
        },
        canvas_rect,
    );
    assert!(backend.fill_rects.contains(&Rect::xywh(216., 156., 8., 8.)));
    assert!(!backend.fill_rects.contains(&Rect::xywh(156., 116., 8., 8.)));
    assert!(backend.texts.iter().any(|text| text == "180 x 120"));
    assert_eq!(state.doc, original);
    assert!(!state.history.can_undo());
}

#[test]
fn active_node_drag_hides_the_selection_outline_handles_and_size_chip() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![named_rect_node("n2", "Schedule Card 1")];
    state.set_single_selection(op_editor_core::NodeId::new("n2"));
    let scene = sample_scene();
    let mut viewport = CanvasViewport::from_editor(&state, &scene);
    viewport.node_drag_active = true;
    let mut backend = RecordingBackend::default();
    {
        let mut cx = PaintCx {
            backend: &mut backend,
        };
        viewport.paint(&mut cx, Rect::xywh(0.0, 0.0, 800.0, 600.0));
    }

    assert!(
        backend.texts.iter().all(|text| text != "120 × 40"),
        "dragging should not paint the selected-size capsule; texts: {:?}",
        backend.texts
    );
    assert_eq!(backend.strokes, 1, "only the authored frame stroke");
    assert!(!backend
        .stroke_lines
        .iter()
        .any(|(a, b, _)| *a == Point2D::new(60.0, 80.0) && *b == Point2D::new(180.0, 80.0)));
}

#[test]
fn active_node_drag_suppresses_focus_and_child_hover_outlines() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![named_frame_node("n1", "Frame")];
    state.set_single_selection(op_editor_core::NodeId::new("n2"));
    state.editor_ui.canvas_hover_node = Some(op_editor_core::NodeId::new("n1"));
    let scene = sample_scene();
    let mut viewport = CanvasViewport::from_editor(&state, &scene);
    viewport.node_drag_active = true;
    let mut backend = RecordingBackend::default();
    {
        let mut cx = PaintCx {
            backend: &mut backend,
        };
        viewport.paint(&mut cx, Rect::xywh(0.0, 0.0, 800.0, 600.0));
    }

    assert!(
        backend
            .stroke_colors
            .iter()
            .all(|color| *color != HOVER_OUTLINE_COLOR),
        "dragging should suppress both the focus outline and all direct-child hierarchy hints"
    );
    let frame_label_color = backend
        .texts
        .iter()
        .zip(backend.text_colors.iter())
        .find_map(|(text, color)| (text == "Frame").then_some(*color))
        .expect("root frame label should paint");
    assert_ne!(
        frame_label_color,
        viewport.theme.primary.to_jian(),
        "dragging should suppress the transient root-title hover tint too"
    );
}

#[test]
fn active_node_drag_overlay_paints_selected_node_at_absolute_drag_origin() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![named_rect_node("n2", "Schedule Card 1")];
    state.set_single_selection(op_editor_core::NodeId::new("n2"));
    let scene = sample_scene();
    let mut viewport = CanvasViewport::from_editor(&state, &scene);
    viewport.node_drag_active = true;
    viewport.node_drag_overlay = Some(CanvasNodeDragOverlay {
        node_id: "n2".to_string(),
        target_origin_doc: Point2D::new(100.0, 100.0),
    });
    let mut backend = RecordingBackend::default();
    {
        let mut cx = PaintCx {
            backend: &mut backend,
        };
        viewport.paint(&mut cx, Rect::xywh(0.0, 0.0, 800.0, 600.0));
    }

    assert!(
        !backend
            .fill_rects
            .iter()
            .any(|rect| *rect == Rect::xywh(60.0, 80.0, 120.0, 40.0)),
        "drag overlay should hide the selected node at its layout slot"
    );
    assert!(
        backend
            .fill_rects
            .iter()
            .any(|rect| *rect == Rect::xywh(100.0, 100.0, 120.0, 40.0)),
        "drag overlay should paint the selected node at the absolute cursor-following origin; fills: {:?}",
        backend.fill_rects
    );
    assert!(!backend
        .stroke_lines
        .iter()
        .any(|(a, b, _)| *a == Point2D::new(100.0, 100.0) && *b == Point2D::new(220.0, 100.0)));
}

#[test]
fn active_node_drag_drop_indicator_omits_dragged_ghost_rect() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![named_rect_node("n2", "Schedule Card 1")];
    state.set_single_selection(op_editor_core::NodeId::new("n2"));
    let scene = sample_scene();
    use op_editor_core::editor_ui_state::{
        CanvasDropIndicator, CanvasOverlayLine, CanvasOverlayRect,
    };
    let accent = crate::widgets::canvas_viewport_overlay::SELECTION_ACCENT;
    for zoom in [1.0, 0.25] {
        state.viewport.zoom = zoom;
        let mut viewport = CanvasViewport::from_editor(&state, &scene);
        viewport.node_drag_active = true;
        viewport.drop_indicator = Some(CanvasDropIndicator {
            ghost: CanvasOverlayRect::new(420.0, 30.0, 96.0, 48.0),
            target: Some(CanvasOverlayRect::new(540.0, 30.0, 120.0, 80.0)),
            insertion: Some(CanvasOverlayLine::new(540.0, 60.0, 660.0, 60.0)),
        });
        let mut backend = RecordingBackend::default();
        viewport.paint(
            &mut PaintCx {
                backend: &mut backend,
            },
            Rect::xywh(0.0, 0.0, 800.0, 600.0),
        );

        let x = 540.0 * zoom;
        let y = 30.0 * zoom;
        assert!(!backend
            .fill_rects
            .contains(&Rect::xywh(x, y, 120.0 * zoom, 80.0 * zoom)));
        assert!(!backend.fill_rects.contains(&Rect::xywh(
            420.0 * zoom,
            y,
            96.0 * zoom,
            48.0 * zoom
        )));
        let stroke = |x1, y1, x2, y2, width| {
            backend
                .stroke_lines
                .iter()
                .zip(&backend.stroke_line_widths)
                .any(|(line, w)| {
                    *line == (Point2D::new(x1, y1), Point2D::new(x2, y2), accent) && *w == width
                })
        };
        assert!(stroke(x - 1.5, y - 1.5, 660.0 * zoom + 1.5, y - 1.5, 3.0));
        let y = 60.0 * zoom;
        assert!(stroke(x, y, x + 8.0, y, 2.0));
        assert!(stroke(x + 16.0, y, x + 24.0, y, 2.0));
        assert!(!stroke(x + 8.0, y, x + 16.0, y, 2.0));
    }
}

#[test]
fn selected_root_frame_paints_one_name_label() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![named_frame_node("n1", "Frame")];
    state.set_single_selection(op_editor_core::NodeId::new("n1"));
    let scene = sample_scene();
    let mut viewport = CanvasViewport::from_editor(&state, &scene);
    for held in [false, true] {
        viewport.node_drag_active = held;
        let mut backend = RecordingBackend::default();
        {
            let mut cx = PaintCx {
                backend: &mut backend,
            };
            viewport.paint(&mut cx, Rect::xywh(0.0, 0.0, 800.0, 600.0));
        }

        let painted_count = backend.texts.iter().filter(|text| *text == "Frame").count();
        assert_eq!(
            painted_count, 1,
            "selected root frame should not draw both the root label and selection pill"
        );
        let position = backend
            .texts
            .iter()
            .zip(backend.text_positions.iter())
            .find_map(|(text, position)| (text == "Frame").then_some(*position))
            .expect("selected root frame label should be painted");
        assert_eq!(
            position.x, 40.0,
            "selected root frame label should use the plain root-title position, not pill padding"
        );
    }
}

#[test]
fn multi_selection_overlay_omits_count_label_and_paints_union_dimensions() {
    let _guard = crate::agent_indicator_test_support::lock();
    op_editor_core::agent_indicators::clear();
    let mut state = EditorState::new();
    state.doc.children = vec![
        named_rect_node("n2", "Schedule Card 1"),
        named_rect_node("n3", "Schedule Card 2"),
    ];
    state.selection.set = vec![
        op_editor_core::NodeId::new("n2"),
        op_editor_core::NodeId::new("n3"),
    ];
    state.selection.anchor = op_editor_core::NodeId::new("n3");
    let scene = sample_scene();
    let viewport = CanvasViewport::from_editor(&state, &scene);
    let mut backend = RecordingBackend::default();
    {
        let mut cx = PaintCx {
            backend: &mut backend,
        };
        viewport.paint(&mut cx, Rect::xywh(0.0, 0.0, 800.0, 600.0));
    }

    assert!(!backend
        .texts
        .iter()
        .any(|text| text == "Selected: 2 objects"));
    assert!(
        backend.texts.iter().all(|text| text != "Schedule Card 1"),
        "multi-select overlay must not paint individual selected node names"
    );
    assert!(
        backend.texts.iter().any(|text| text == "200 × 60"),
        "multi-select overlay should paint union dimensions; texts: {:?}",
        backend.texts
    );
}
