use super::*;
use crate::{walkers, SequentialIdAllocator, Viewport};

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/layer-frame-selection.op");

fn editor() -> EditorState {
    EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value)
}

fn select(state: &mut EditorState, names: &[&str]) -> NodeId {
    state.clear_selection();
    for name in names {
        state.toggle_selection(NodeId::new(*name));
    }
    state.selection.anchor.clone()
}

#[test]
fn frame_keeps_ids_world_positions_paint_order_and_one_history_entry() {
    for (names, parent, bounds, local) in [
        (
            vec!["root-source", "root-target"],
            None,
            [30.25, 60.5, 110.0, 121.0],
            vec![(57.0, 61.0), (0.0, 0.0)],
        ),
        (
            vec!["root-target", "root-source"],
            None,
            [30.25, 60.5, 110.0, 121.0],
            vec![(57.0, 61.0), (0.0, 0.0)],
        ),
        (
            vec!["nested-source", "nested-target"],
            Some("existing-frame"),
            [18.25, 31.5, 103.0, 126.0],
            vec![(49.0, 73.0), (0.0, 0.0)],
        ),
        (
            vec!["root-target"],
            None,
            [87.25, 121.5, 53.0, 60.0],
            vec![(0.0, 0.0)],
        ),
    ] {
        let mut state = editor();
        let target = select(&mut state, &names);
        let original_selection = state.selection.clone();
        let original = state.doc.clone();
        let viewport = Viewport {
            zoom: 1.3,
            pan_x: -100.0,
            pan_y: 55.5,
        };
        state.viewport = viewport;
        state.clipboard.push(original.children[1].clone());
        let clipboard = state.clipboard.clone();
        assert!(state.can_frame_layer_selection(&target));
        let id = state
            .frame_layer_selection(&target, &mut SequentialIdAllocator::new(5))
            .unwrap()
            .unwrap();
        assert_eq!(id.as_str(), "n5");
        assert_eq!(state.selection.set, [id.clone()]);
        assert!(state.is_node_collapsed(&id));
        assert_eq!(state.viewport, viewport);
        assert_eq!(state.clipboard, clipboard);

        let mut unwrapped = state.doc.clone();
        let (siblings, position) = if let Some(parent) = parent {
            let parent =
                walkers::find_node_mut(&mut unwrapped.children, &NodeId::new(parent)).unwrap();
            (parent.children_mut().unwrap(), 1)
        } else {
            (&mut unwrapped.children, 2)
        };
        let PenNode::Frame(frame) = siblings.remove(position) else {
            panic!("the selected cohort must become an editable frame")
        };
        assert_eq!(frame.base.id, id.as_str());
        assert_eq!(frame.base.name.as_deref(), Some("Frame 2"));
        assert_eq!(
            [frame.base.x, frame.base.y],
            [Some(bounds[0]), Some(bounds[1])]
        );
        assert_eq!(
            frame.container.width,
            Some(SizingBehavior::Number(bounds[2]))
        );
        assert_eq!(
            frame.container.height,
            Some(SizingBehavior::Number(bounds[3]))
        );
        assert_eq!(frame.container.layout, Some(LayoutMode::None));
        assert!(frame.container.fill.is_none());
        let mut children = frame.children.unwrap();
        assert_eq!(children.len(), local.len());
        for (child, (x, y)) in children.iter_mut().zip(local) {
            let base = child.base_mut();
            assert_eq!((base.x, base.y), (Some(x), Some(y)));
            base.x = Some(bounds[0] + x);
            base.y = Some(bounds[1] + y);
        }
        siblings.splice(position..position, children);
        assert_eq!(unwrapped, original);

        let applied = state.doc.clone();
        assert!(state.undo());
        assert_eq!(state.selection, original_selection);
        assert_eq!(state.doc, original);
        assert!(!state.history.can_undo());
        assert!(state.redo());
        assert_eq!(state.selection.set, [id]);
        assert_eq!(state.doc, applied);
    }
}

#[test]
fn frame_never_skips_ineligible_or_noncontiguous_members() {
    let blocked = [
        vec!["root-target", "root-behind"],
        vec!["root-source", "nested-target"],
        vec!["untouched-rotated"],
        vec!["existing-frame", "root-front"],
        vec!["missing-node"],
    ];
    for names in blocked {
        let mut state = editor();
        let target = select(&mut state, &names);
        assert_blocked(&mut state, &target);
    }
}

#[test]
fn frame_revalidates_locks_and_parent_layout_after_menu_preflight() {
    for guard in [
        "target",
        "other-member",
        "ancestor",
        "hidden",
        "collapsed",
        "layout",
        "implicit-layout",
        "unpositioned",
        "fractional-offset",
        "outer",
    ] {
        let mut state = editor();
        let target = select(&mut state, &["nested-source", "nested-target"]);
        assert!(state.can_frame_layer_selection(&target));
        let parent = NodeId::new("existing-frame");
        let roots = &mut state.doc.children;
        match guard {
            "target" => {
                walkers::find_node_mut(roots, &target)
                    .unwrap()
                    .base_mut()
                    .locked = Some(true)
            }
            "other-member" => {
                walkers::find_node_mut(roots, &NodeId::new("nested-source"))
                    .unwrap()
                    .base_mut()
                    .locked = Some(true)
            }
            "ancestor" => roots[0].base_mut().locked = Some(true),
            "hidden" => roots[0].base_mut().visible = Some(false),
            "collapsed" => {
                state.editor_ui.collapsed_layers.insert(parent);
            }
            "layout" | "implicit-layout" => {
                let PenNode::Frame(parent) = &mut roots[0] else {
                    panic!("fixture parent")
                };
                parent.container.layout = (guard == "layout").then_some(LayoutMode::Horizontal);
            }
            "unpositioned" | "fractional-offset" => {
                let base = walkers::find_node_mut(roots, &target).unwrap().base_mut();
                if guard == "unpositioned" {
                    base.x = None;
                    base.y = None;
                } else {
                    base.x = Some(base.x.unwrap() + 0.25);
                }
            }
            "outer" => {
                walkers::find_node_mut(roots, &NodeId::new("nested-source"))
                    .unwrap()
                    .base_mut()
                    .x = Some(-0.25)
            }
            _ => unreachable!(),
        }
        assert_blocked(&mut state, &target);
    }
}

#[test]
fn failed_id_reservation_does_not_consume_the_history_or_selection() {
    let mut state = editor();
    let target = select(&mut state, &["root-target"]);
    let original = state.doc.clone();
    assert!(state
        .frame_layer_selection(&target, &mut SequentialIdAllocator::new(u64::MAX))
        .is_err());
    assert_eq!(state.doc, original);
    assert_eq!(state.selection.set, [target]);
    assert!(!state.history.can_undo());
}

fn assert_blocked(state: &mut EditorState, target: &NodeId) {
    let original = state.doc.clone();
    let selection = state.selection.clone();
    let mut allocator = SequentialIdAllocator::new(10);
    assert!(!state.can_frame_layer_selection(target));
    assert_eq!(
        state.frame_layer_selection(target, &mut allocator).unwrap(),
        None
    );
    assert_eq!(allocator.next_counter(), 10);
    assert_eq!(state.doc, original);
    assert_eq!(state.selection, selection);
    assert!(!state.history.can_undo());
}
