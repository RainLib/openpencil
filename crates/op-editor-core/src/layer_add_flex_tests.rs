use super::*;
use crate::{walkers::find_node_mut, Viewport};
use jian_ops_schema::sizing::SizingBehavior;

const FIXTURE: &str = include_str!("../../../docs/testing/r125-shell-focus/flex-source.op");

fn selected(page: usize, id: &str) -> (EditorState, NodeId) {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
    assert!(state.set_active_page(page));
    let target = NodeId::new(id);
    state.set_single_selection(target.clone());
    (state, target)
}

#[test]
fn layer_add_flex_wraps_the_original_leaf_in_one_undo_step() {
    let (mut state, target) = selected(0, "sample-rectangle");
    // The scratch cursor is below an id in the inactive page.
    state.doc.pages.as_mut().unwrap()[1].id = "n17".into();
    state.viewport = Viewport {
        zoom: 1.3,
        pan_x: 12.0,
        pan_y: 75.0,
    };
    let viewport = state.viewport;
    let original_leaf = state.active_children()[0].clone();
    state.clipboard.push(original_leaf);
    let clipboard = state.clipboard.clone();
    let original = state.doc.clone();
    assert!(state.can_add_flex_layout(&target));
    let mut next = 1;
    let id = state
        .add_flex_layout_sequential(&target, &mut next)
        .unwrap()
        .unwrap();
    assert_eq!(id.as_str(), "n18");
    assert_eq!(next, 19);
    assert_eq!(state.selection.set, [id.clone()]);
    assert!(state.is_node_collapsed(&id));
    assert_eq!(state.viewport, viewport);
    assert_eq!(state.clipboard, clipboard);

    let mut expected_child =
        serde_json::to_value(&original.pages.as_ref().unwrap()[0].children[0]).unwrap();
    expected_child.as_object_mut().unwrap().remove("x");
    expected_child.as_object_mut().unwrap().remove("y");
    assert_eq!(
        serde_json::to_value(&state.active_children()[0]).unwrap(),
        serde_json::json!({
            "type": "frame",
            "id": id.as_str(),
            "name": "Frame 1",
            "x": 55.0,
            "y": -92.0,
            "layout": "vertical",
            "gap": 10.0,
            "padding": 10.0,
            "children": [expected_child],
        })
    );
    assert_eq!(
        state.doc.pages.as_ref().unwrap()[1],
        original.pages.as_ref().unwrap()[1]
    );
    assert!(!state.can_add_flex_layout(&id), "Add is not Remove flex");
    let applied = state.doc.clone();
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert_eq!(state.selection.set, [target]);
    assert!(!state.history.can_undo());
    assert!(state.redo());
    assert_eq!(state.doc, applied);
    assert_eq!(state.selection.set, [id]);
}

#[test]
fn layer_add_flex_converts_the_existing_frame_without_allocating() {
    let (mut state, target) = selected(1, "sample-frame");
    let PenNode::Frame(frame) = &mut state.active_children_mut()[0] else {
        panic!()
    };
    frame.container.corner_radius = Some(jian_ops_schema::node::CornerRadius::Uniform(4.0));
    frame.base.opacity = Some(NumberOrExpression::Number(0.6));
    let before = state.doc.clone();
    let mut expected = before.clone();
    let PenNode::Frame(frame) = &mut expected.pages.as_mut().unwrap()[1].children[0] else {
        panic!()
    };
    frame.container.width = None;
    frame.container.height = None;
    frame.container.layout = Some(LayoutMode::Vertical);
    frame.container.gap = Some(NumberOrExpression::Number(33.0));
    frame.container.padding = Some(Padding::LtrB([31.0, 177.0, 48.0, 18.0]));
    for child in frame.children.iter_mut().flatten() {
        child.base_mut().x = None;
        child.base_mut().y = None;
    }

    assert!(state.can_add_flex_layout(&target));
    let mut exhausted = u64::MAX;
    assert_eq!(
        state
            .add_flex_layout_sequential(&target, &mut exhausted)
            .unwrap(),
        Some(target.clone())
    );
    assert_eq!(exhausted, u64::MAX);
    assert_eq!(state.selection.set, [target.clone()]);
    assert_eq!(state.doc, expected);
    assert!(state.undo());
    assert_eq!(state.doc, before);
    assert_eq!(state.selection.set, [target.clone()]);
    assert!(!state.history.can_undo());
    assert!(state.redo());
    assert_eq!(state.doc, expected);
    assert_eq!(state.selection.set, [target]);
}

#[test]
fn layer_add_flex_sorts_by_geometry_and_infers_real_gap_and_alignment() {
    for (boxes, expected_ids, mode, gap, padding, align) in [
        (
            [
                [11.0, 59.0, 34.0, 28.0],
                [166.0, 22.0, 45.0, 74.0],
                [73.0, 44.0, 41.0, 56.0],
            ],
            ["source", "neighbor", "target"],
            LayoutMode::Horizontal,
            40.0,
            [22.0, 29.0, 80.0, 11.0],
            AlignItems::End,
        ),
        (
            [
                [25.0, 101.0, 60.0, 29.0],
                [11.0, 12.0, 37.0, 22.0],
                [44.0, 61.0, 45.0, 18.0],
            ],
            ["target", "neighbor", "source"],
            LayoutMode::Vertical,
            24.5,
            [12.0, 151.0, 50.0, 11.0],
            AlignItems::Center,
        ),
        (
            [
                [10.0, 12.0, 207.0, 30.0],
                [16.0, 63.0, 200.0, 30.0],
                [12.0, 110.0, 208.0, 20.0],
            ],
            ["source", "target", "neighbor"],
            LayoutMode::Vertical,
            19.0,
            [12.0, 20.0, 50.0, 10.0],
            AlignItems::Center,
        ),
    ] {
        let (mut state, target) = selected(1, "sample-frame");
        let PenNode::Frame(frame) = &mut state.active_children_mut()[0] else {
            panic!()
        };
        frame.container.width = Some(SizingBehavior::Number(240.0));
        frame.container.height = Some(SizingBehavior::Number(180.0));
        for (child, [x, y, w, h]) in frame.children.as_mut().unwrap().iter_mut().zip(boxes) {
            child.base_mut().x = Some(x);
            child.base_mut().y = Some(y);
            child.set_width_px(w);
            child.set_height_px(h);
        }
        let mut allocator = SequentialIdAllocator::new(9);
        assert_eq!(
            state.add_flex_layout(&target, &mut allocator).unwrap(),
            Some(target)
        );
        assert_eq!(allocator.next_counter(), 9);
        let PenNode::Frame(frame) = &state.active_children()[0] else {
            panic!()
        };
        assert_eq!(frame.container.layout, Some(mode));
        assert_eq!(frame.container.gap, Some(NumberOrExpression::Number(gap)));
        assert_eq!(frame.container.padding, Some(Padding::LtrB(padding)));
        assert_eq!(frame.container.align_items, Some(align));
        let ids: Vec<_> = frame
            .children
            .as_ref()
            .unwrap()
            .iter()
            .map(PenNodeExt::id_str)
            .collect();
        assert_eq!(ids, expected_ids);
    }
}

#[test]
fn layer_add_flex_infers_cross_fill_only_for_identical_child_bands() {
    for offset in [0.0, 1.0] {
        let (mut state, target) = selected(1, "sample-frame");
        let PenNode::Frame(frame) = &mut state.active_children_mut()[0] else {
            panic!()
        };
        frame.container.width = Some(SizingBehavior::Number(240.0));
        frame.container.height = Some(SizingBehavior::Number(180.0));
        let children = frame.children.as_mut().unwrap();
        children.truncate(2);
        for (child, [x, y, h]) in children
            .iter_mut()
            .zip([[13.0, 11.0, 22.0], [13.0 + offset, 60.0, 30.0]])
        {
            child.base_mut().x = Some(x);
            child.base_mut().y = Some(y);
            child.set_width_px(41.0);
            child.set_height_px(h);
        }
        assert!(state
            .add_flex_layout_sequential(&target, &mut 1)
            .unwrap()
            .is_some());
        let PenNode::Frame(frame) = &state.active_children()[0] else {
            panic!()
        };
        assert_eq!(frame.container.layout, Some(LayoutMode::Vertical));
        assert_eq!(frame.container.gap, Some(NumberOrExpression::Number(27.0)));
        assert_eq!(
            frame.container.padding,
            Some(Padding::LtrB([11.0, 186.0 - offset, 90.0, 13.0]))
        );
        assert_eq!(
            frame.container.width,
            (offset == 0.0).then_some(SizingBehavior::Number(240.0))
        );
        assert_eq!(frame.container.height, None);
        for child in frame.children.as_ref().unwrap() {
            let PenNode::Rectangle(rect) = child else {
                panic!()
            };
            let expected = if offset == 0.0 {
                SizingBehavior::Keyword(SizingKeyword::FillContainer)
            } else {
                SizingBehavior::Number(41.0)
            };
            assert_eq!(rect.container.width, Some(expected));
        }
    }
}

#[test]
fn layer_add_flex_revalidates_and_leaves_unsupported_selections_untouched() {
    for guard in [
        "locked",
        "rotated",
        "hidden",
        "nested",
        "multi",
        "outside",
        "ambiguous",
        "empty",
        "implicit",
        "already-flex",
        "preserve",
        "stale-target",
    ] {
        let (mut state, mut target) = selected(1, "sample-frame");
        assert!(state.can_add_flex_layout(&target));
        let child_id = NodeId::new("source");
        let PenNode::Frame(frame) = &mut state.active_children_mut()[0] else {
            panic!()
        };
        match guard {
            "locked" => frame.children.as_mut().unwrap()[0].base_mut().locked = Some(true),
            "rotated" => frame.base.rotation = Some(90.0),
            "hidden" => frame.base.visible = Some(false),
            "nested" => {
                target = child_id;
                state.set_single_selection(target.clone());
            }
            "multi" => state.toggle_selection(child_id),
            "outside" => frame.children.as_mut().unwrap()[0].base_mut().x = Some(-1.0),
            "ambiguous" => {
                for (child, x) in frame
                    .children
                    .as_mut()
                    .unwrap()
                    .iter_mut()
                    .zip([10.0, 100.0, 190.0])
                {
                    child.base_mut().x = Some(x);
                }
            }
            "empty" => frame.children.as_mut().unwrap().clear(),
            "implicit" => frame.container.layout = None,
            "already-flex" => frame.container.layout = Some(LayoutMode::Horizontal),
            "preserve" => state.editor_ui.preserve_authored_geometry = true,
            "stale-target" => state.set_single_selection(child_id),
            _ => unreachable!(),
        };
        let before = state.doc.clone();
        let selected = state.selection.clone();
        let mut next = 7;
        assert!(!state.can_add_flex_layout(&target), "{guard}");
        assert_eq!(
            state
                .add_flex_layout_sequential(&target, &mut next)
                .unwrap(),
            None,
            "{guard}"
        );
        assert_eq!(next, 7);
        assert_eq!(state.doc, before);
        assert_eq!(state.selection, selected);
        assert!(!state.history.can_undo());
    }
}

#[test]
fn layer_add_flex_does_not_modify_the_tree_on_failed_wrap_allocation() {
    let (mut state, target) = selected(0, "sample-rectangle");
    let source = find_node_mut(state.active_children_mut(), &target).unwrap();
    source.base_mut().opacity = Some(NumberOrExpression::Number(0.7));
    let before = state.doc.clone();
    let mut allocator = SequentialIdAllocator::new(u64::MAX);
    assert!(state.add_flex_layout(&target, &mut allocator).is_err());
    assert_eq!(state.doc, before);
    assert_eq!(state.selection.set, [target]);
    assert!(!state.history.can_undo());
}
