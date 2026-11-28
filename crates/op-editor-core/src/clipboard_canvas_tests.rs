use super::*;
use crate::id_allocator::SequentialIdAllocator;
use crate::test_support::{frame, rect, state_with};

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
