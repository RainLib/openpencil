use super::*;
use crate::clipboard::LayerPasteView;
use crate::id_allocator::SequentialIdAllocator;
use crate::test_support::{frame, rect, state_with};
use crate::{Point2D, Rect};
use jian_ops_schema::node::container::LayoutMode;

fn fixture() -> EditorState {
    state_with(vec![
        frame(
            "a",
            "Frame A",
            -213.0,
            -342.0,
            233.0,
            233.0,
            vec![rect("source", "Source", 38.0, 37.0, 45.0, 33.0)],
        ),
        rect("sentinel", "Neighbor", 525.0, 60.0, 10.0, 15.0),
        frame(
            "b",
            "Frame B",
            -197.0,
            -36.0,
            248.0,
            227.0,
            vec![
                rect("front", "Front", 58.0, 144.0, 39.0, 34.0),
                rect("back", "Back", 26.0, 41.0, 36.0, 30.0),
            ],
        ),
    ])
}

#[test]
fn cross_frame_layers_paste_uses_live_parent_and_one_history_entry() {
    for name in ["b", "front", "back"] {
        let mut state = fixture();
        let source = NodeId::new("source");
        let target = NodeId::new(name);
        state.set_single_selection(source);
        assert!(state.copy_selected());
        state.set_single_selection(target.clone());
        // Revalidate the actual destination at activation, not at Copy.
        state.active_children_mut()[2].set_width_px(318.0);
        let old = state.doc.clone();
        let old_selection = state.selection.clone();
        let clipboard = state.clipboard.clone();
        let viewport = state.viewport;
        let mut ids = SequentialIdAllocator::new(100);
        let view = LayerPasteView {
            visible: Rect::xywh(100.0, 200.0, 20.0, 50.0),
            centre: Point2D::new(110.0, 225.0),
        };
        assert!(state.can_paste_layer_clipboard(&target));
        assert!(state
            .paste_layer_clipboard_with_allocator(&target, &mut ids, Some(view))
            .unwrap());
        let group = state.active_children()[2].children().unwrap();
        assert_eq!(
            (group[0].base().x, group[0].base().y),
            (Some(136.5), Some(97.0))
        );
        assert_eq!(
            group.iter().map(PenNodeExt::id_str).collect::<Vec<_>>(),
            ["n100", "front", "back"]
        );
        assert_eq!(state.selection.anchor.as_str(), "n100");
        let mut expected = old.clone();
        expected.children[2]
            .children_mut()
            .unwrap()
            .insert(0, group[0].clone());
        assert_eq!(state.doc, expected, "only the destination frame may change");
        assert_eq!(state.clipboard, clipboard);
        assert_eq!(state.viewport, viewport);
        let new = state.doc.clone();
        assert!(state.undo());
        assert_eq!(state.doc, old);
        assert_eq!(state.selection, old_selection);
        assert!(!state.history.can_undo());
        assert!(state.redo());
        assert_eq!(state.doc, new);
    }
}

#[test]
fn cross_frame_layers_paste_revalidates_lock_layout_transform_and_stale_source() {
    for fault in ["frame-lock", "child-lock", "flex", "rotation", "stale"] {
        let mut state = fixture();
        let source = NodeId::new("source");
        state.set_single_selection(source.clone());
        assert!(state.copy_selected());
        let container = NodeId::new("b");
        let target = if matches!(fault, "flex" | "frame-lock") {
            container.clone()
        } else {
            NodeId::new("front")
        };
        state.set_single_selection(target.clone());
        assert!(state.can_paste_layer_clipboard(&target));
        match fault {
            "frame-lock" | "child-lock" => assert!(state.toggle_node_locked(&target)),
            "flex" => {
                let PenNode::Frame(b) = &mut state.active_children_mut()[2] else {
                    unreachable!()
                };
                b.container.layout = Some(LayoutMode::Horizontal);
            }
            "rotation" => state.active_children_mut()[2].base_mut().rotation = Some(9.0),
            "stale" => assert!(walkers::remove_from_children(
                state.active_children_mut(),
                &source
            )),
            _ => unreachable!(),
        }
        let old = state.doc.clone();
        let mut ids = SequentialIdAllocator::new(100);
        assert!(!state.can_paste_layer_clipboard(&target), "{fault}");
        assert!(!state
            .paste_layer_clipboard_with_allocator(&target, &mut ids, None)
            .unwrap());
        assert_eq!(state.doc, old);
        assert_eq!(state.selection.anchor, target);
        assert_eq!(ids.next_counter(), 100);
        assert!(!state.history.can_undo());
    }
}

#[test]
fn legacy_clipboard_paste_into_frame_still_appends_with_the_shortcut_offset() {
    let mut state = fixture();
    state.set_single_selection(NodeId::new("source"));
    assert!(state.copy_selected());
    state.set_single_selection(NodeId::new("b"));
    assert_eq!(state.paste_clipboard(&mut 100, 8.0), [NodeId::new("n100")]);
    let children = state.active_children()[2].children().unwrap();
    assert_eq!(children[0].id_str(), "front");
    assert_eq!(children[1].id_str(), "back");
    assert_eq!(children[2].id_str(), "n100");
    assert_eq!(
        (children[2].base().x, children[2].base().y),
        (Some(46.0), Some(45.0))
    );
}
