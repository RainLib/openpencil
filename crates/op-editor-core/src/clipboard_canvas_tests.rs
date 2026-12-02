use super::*;
use crate::id_allocator::SequentialIdAllocator;
use crate::test_support::{frame, rect, state_with, text};

fn fixture() -> EditorState {
    state_with(vec![
        rect("a", "A", -171.0, -286.0, 74.0, 46.0),
        rect("b", "B", -33.0, -318.0, 45.0, 30.0),
        frame(
            "container",
            "Container",
            310.0,
            250.0,
            260.0,
            200.0,
            vec![rect("child", "Child", 20.0, 25.0, 80.0, 60.0)],
        ),
    ])
}

fn copy(state: &mut EditorState, ids: &[&str]) {
    state.clear_selection();
    for id in ids {
        state.toggle_selection(NodeId::new(*id));
    }
    assert!(state.copy_selected());
}

#[test]
fn canvas_paste_here_places_the_union_and_reverses_the_payload_at_root() {
    for (ids, positions, widths) in [
        (["a", "b"], [(254.0, 14.5), (116.0, 46.5)], [45.0, 74.0]),
        (["b", "a"], [(116.0, 46.5), (254.0, 14.5)], [74.0, 45.0]),
    ] {
        let mut state = fixture();
        copy(&mut state, &ids);
        // Explicit page-root placement is independent of the usual
        // shortcut's destination selection.
        state.set_single_selection(NodeId::new("container"));
        let before = state.doc.clone();
        let selection = state.selection.clone();
        let payload = state.clipboard.clone();
        let view = state.viewport;
        let mut ids = SequentialIdAllocator::new(100);
        assert!(state
            .paste_canvas_clipboard_with_allocator(&mut ids, Point2D::new(116.0, 14.5))
            .unwrap());
        for ((clone, (x, y)), w) in state.active_children().iter().zip(positions).zip(widths) {
            let bounds = own_bounds(clone);
            assert_eq!((bounds.x, bounds.y, bounds.w), (x, y, w));
        }
        for (i, source) in payload.iter().enumerate() {
            let clone = &state.active_children()[1 - i];
            let mut restored = clone.clone();
            restored.base_mut().id = source.id_str().to_owned();
            restored.base_mut().x = source.base().x;
            restored.base_mut().y = source.base().y;
            assert_eq!(&restored, source);
        }
        assert_eq!(state.active_children()[0].id_str(), "n101");
        assert_eq!(state.active_children()[1].id_str(), "n100");
        assert_eq!(state.active_children()[2..], before.children);
        assert_eq!(
            state.selection.set,
            [NodeId::new("n100"), NodeId::new("n101")]
        );
        assert_eq!(state.selection.anchor, NodeId::new("n100"));
        assert_eq!(state.clipboard, payload);
        assert_eq!(state.viewport, view);
        assert!(state.undo());
        assert_eq!(state.doc, before);
        assert_eq!(state.selection, selection);
        assert!(!state.history.can_undo());
    }
}

#[test]
fn canvas_paste_here_uses_geometry_from_copy_time() {
    let mut state = fixture();
    copy(&mut state, &["a", "b"]);
    // Losing a source after Copy does not destroy a document-space payload.
    state.active_children_mut().remove(0);
    state.active_children_mut()[0].base_mut().x = Some(3000.0);
    let originals = state.active_children().to_vec();
    assert!(state
        .paste_canvas_clipboard_with_allocator(
            &mut SequentialIdAllocator::new(100),
            Point2D::new(116.0, 14.5),
        )
        .unwrap());
    let children = state.active_children();
    assert_eq!(own_bounds(&children[0]).x, 254.0);
    assert_eq!(children[2..], originals);
}

#[test]
fn canvas_paste_here_declines_empty_or_unresolvable_payloads_before_minting() {
    for fault in [
        "empty",
        "nested",
        "mixed",
        "rotation",
        "zero",
        "infinite",
        "unrepresentable",
    ] {
        let mut state = fixture();
        let mut point = Point2D::new(116.0, 14.5);
        match fault {
            "empty" => {}
            "nested" => {
                copy(&mut state, &["child"]);
                // A later live parent change cannot turn a local snapshot
                // into a document-space clipboard payload.
                let child = state.active_children_mut()[2]
                    .children_mut()
                    .unwrap()
                    .remove(0);
                state.active_children_mut().push(child);
            }
            "mixed" => copy(&mut state, &["a", "container"]),
            "rotation" => {
                state.active_children_mut()[1].base_mut().rotation = Some(22.0);
                copy(&mut state, &["a", "b"]);
            }
            "zero" => {
                state.active_children_mut()[0].set_width_px(0.0);
                copy(&mut state, &["a"]);
            }
            "infinite" => {
                copy(&mut state, &["a"]);
                point.x = f32::INFINITY;
            }
            "unrepresentable" => {
                state.active_children_mut()[0].base_mut().x = Some(1.0e200);
                copy(&mut state, &["a"]);
            }
            _ => unreachable!(),
        }
        let before = state.doc.clone();
        let selection = state.selection.clone();
        let clipboard = state.clipboard.clone();
        let mut allocator = SequentialIdAllocator::new(100);
        assert!(!state
            .paste_canvas_clipboard_with_allocator(&mut allocator, point)
            .unwrap());
        assert_eq!(allocator.next_counter(), 100, "{fault}");
        assert_eq!(state.doc, before, "{fault}");
        assert_eq!(state.selection, selection, "{fault}");
        assert_eq!(state.clipboard, clipboard, "{fault}");
        assert!(!state.history.can_undo(), "{fault}");
    }
}

#[test]
fn canvas_paste_here_allocator_failure_has_no_partial_layer_or_undo() {
    let mut state = fixture();
    copy(&mut state, &["a", "b"]);
    let before = state.doc.clone();
    let selection = state.selection.clone();
    assert_eq!(
        state.paste_canvas_clipboard_with_allocator(
            &mut SequentialIdAllocator::new(u64::MAX - 1),
            Point2D::new(116.0, 14.5),
        ),
        Err(IdAllocError::CounterExhausted)
    );
    assert_eq!(state.doc, before);
    assert_eq!(state.selection, selection);
    assert!(!state.history.can_undo());
}

#[test]
fn canvas_paste_here_captures_mixed_resolved_bounds_and_keeps_the_child_local() {
    let mut note = text("note", "Note", 30.0, -40.0, 10.0, 10.0, "R150 gj");
    let PenNode::Text(body) = &mut note else {
        unreachable!()
    };
    body.width = None;
    body.height = None;
    let mut turned = rect("turned", "Turned", -6.0, 18.0, 58.0, 41.0);
    turned.base_mut().rotation = Some(30.0);
    let mut state = state_with(vec![
        note,
        frame(
            "board",
            "Board",
            75.0,
            32.0,
            69.0,
            87.0,
            vec![rect("child", "Child", 6.0, 11.0, 20.0, 10.0)],
        ),
        turned,
    ]);
    state.select_all_top_level();
    let mut resolved = Vec::new();
    assert!(state.copy_selected_with_canvas_bounds(|node| {
        resolved.push(node.id_str().to_owned());
        let [x, y, w, h] = match node.id_str() {
            "note" => [30.0, -40.0, 54.5, 19.0],
            "board" => [75.0, 32.0, 69.0, 87.0],
            "turned" => [-12.0, 12.0, 70.0, 64.5],
            _ => unreachable!("only root boxes are resolved"),
        };
        Some(DocRect { x, y, w, h })
    }));
    assert_eq!(resolved, ["note", "board", "turned"]);
    let payload = state.clipboard.clone();
    state.active_children_mut()[0].base_mut().y = Some(900.0);
    let _ = state.active_children_mut().pop();
    state.clear_selection();
    let before = state.doc.clone();
    assert!(state
        .paste_canvas_clipboard_with_allocator(
            &mut SequentialIdAllocator::new(100),
            Point2D::new(100.0, 200.0),
        )
        .unwrap());
    let roots = state.active_children();
    let pose = |node: &PenNode| (node.base().x, node.base().y);
    // A single (+112,+240) delta came from the copied transformed Rectangle's
    // left and the text layout's top, not the edited or missing live originals.
    assert_eq!(pose(&roots[0]), (Some(106.0), Some(258.0)));
    assert_eq!(roots[0].base().rotation, Some(30.0));
    assert_eq!(pose(&roots[1]), (Some(187.0), Some(272.0)));
    assert_eq!(pose(&roots[2]), (Some(142.0), Some(200.0)));
    assert_eq!(roots[2].width_px(), None, "intrinsic text stays intrinsic");
    let child = &roots[1].children().unwrap()[0];
    assert_eq!(pose(child), (Some(6.0), Some(11.0)));
    assert_ne!(child.id_str(), "child");
    assert!(!state.selection.set.contains(&NodeId::new(child.id_str())));
    assert_eq!(roots[3..], before.children);
    assert_eq!(state.clipboard, payload);
    assert!(state.undo());
    assert_eq!(state.doc, before);
    assert!(!state.history.can_undo());
}

#[test]
fn canvas_paste_here_needs_every_root_box_but_ordinary_paste_keeps_its_payload() {
    for selection in [["a", "child"], ["a", "container"]] {
        let mut state = fixture();
        for id in selection {
            state.toggle_selection(NodeId::new(id));
        }
        let mut rect_calls = 0;
        assert!(state.copy_selected_with_canvas_bounds(|node| {
            assert_eq!(
                node.id_str(),
                "container",
                "the nested item is never resolved"
            );
            rect_calls += 1;
            None
        }));
        assert_eq!(rect_calls, if selection[1] == "container" { 1 } else { 0 });
        state.clear_selection();
        let before = state.doc.clone();
        let mut allocator = SequentialIdAllocator::new(100);
        assert!(!state
            .paste_canvas_clipboard_with_allocator(&mut allocator, Point2D::new(0.0, 0.0))
            .unwrap());
        assert_eq!(state.doc, before);
        assert_eq!(allocator.next_counter(), 100);
        assert!(!state.history.can_undo());
        assert_eq!(
            state
                .paste_clipboard_with_allocator(&mut allocator, 10.0)
                .unwrap()
                .len(),
            2
        );
    }
}

#[test]
fn canvas_paste_here_keeps_rounded_unturned_rectangles_without_guessing_turned_ink() {
    use jian_ops_schema::node::container::CornerRadius;

    let mut source = rect("corner", "Corner", 0.0, 0.0, 60.0, 20.0);
    let PenNode::Rectangle(shape) = &mut source else {
        unreachable!()
    };
    shape.base.rotation = Some(30.0);
    shape.container.corner_radius = Some(CornerRadius::Uniform(8.0));
    let mut state = state_with(vec![source]);
    state.select_all_top_level();
    assert!(state.copy_selected_with_canvas_bounds(|_| panic!("unmeasured rotated corners")));
    let mut ids = SequentialIdAllocator::new(100);
    let point = Point2D::new(200.0, 300.0);
    assert!(!state
        .paste_canvas_clipboard_with_allocator(&mut ids, point)
        .unwrap());
    assert!(!state.history.can_undo());
    state.active_children_mut()[0].base_mut().rotation = None;
    assert!(state.copy_selected());
    assert!(state
        .paste_canvas_clipboard_with_allocator(&mut ids, point)
        .unwrap());
    assert_eq!(state.active_children()[0].base().x, Some(200.0));
}
