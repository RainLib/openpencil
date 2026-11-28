//! Layers-only stack commands, real Skia geometry and the row/control focus split.

use super::*;
use op_editor_core::{pen_node_ext::PenNodeExt, NodeId};

const STACKS: &str = include_str!("../../../../docs/testing/fixtures/layer-stack-order.op");
const FRONT: &str = "Bring to Front";
const BACK: &str = "Send to Back";

fn setup(page: usize) -> WidgetHostNative {
    let doc = op_pen_loader::load_canonical(STACKS).unwrap().value;
    let mut state = EditorState::from_document(doc);
    if page != 0 {
        assert!(state.set_active_page(page));
    }
    state.editor_ui.home.hide();
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.editor_state_mut()
        .editor_ui
        .set_host_locale_override(Some(Locale::EnUs));
    host
}

fn order(host: &WidgetHostNative, nested: bool) -> Vec<String> {
    let roots = host.editor_state().active_children();
    let nodes = if nested {
        roots[0].children().unwrap()
    } else {
        roots
    };
    nodes.iter().map(|node| node.id_str().to_owned()).collect()
}

fn root(host: &mut WidgetHostNative, size: Size, label: &str, now: &mut u64) -> u64 {
    let (row, rect) = item(&tree(host, size), Role::TreeItem, |name| name == label);
    let (_, y) = center(rect);
    host.apply_cursor_move(199.0, y);
    assert!(host.apply_right_press(199.0, y, size.0, size.1));
    *now += 151;
    let name = if host.editor_state().ui.active_page_index == 0 {
        "stack-parent"
    } else {
        "nested-parent"
    };
    frame(host, size, *now, name);
    row
}

fn choose(
    host: &mut WidgetHostNative,
    size: Size,
    command: &str,
    via: &str,
    row: u64,
    now: &mut u64,
) -> skia_safe::Image {
    let (action, rect) = item(&tree(host, size), Role::MenuItem, |name| name == command);
    match via {
        "pointer" => click(host, size, rect),
        "semantic" => assert!(host.apply_a11y_action(action, false)),
        _ => {
            for _ in 0..8 {
                if tree(host, size).focus.0 == action {
                    break;
                }
                key(host, "ArrowDown");
            }
            assert_eq!(tree(host, size).focus.0, action);
            key(host, "Enter");
        }
    }
    // Repeated activation while the root exits cannot apply again.
    let after = host.editor_state().doc.clone();
    assert!(host.apply_a11y_action(action, false));
    assert_eq!(host.editor_state().doc, after);
    *now += 151;
    let image_name = match (host.editor_state().ui.active_page_index, command == FRONT) {
        (0, true) => "stack-front",
        (0, false) => "stack-back",
        (_, true) => "nested-front",
        (_, false) => "nested-back",
    };
    let image = frame(host, size, *now, image_name);
    let closed = tree(host, size);
    assert_eq!(closed.focus.0, row);
    assert!(bounds(&closed, LAYER_MENU_ID).is_none());
    image
}

fn overlap(image: &skia_safe::Image) -> [u8; 3] {
    let pixel = image.peek_pixels().unwrap().get_color((570 * 2, 302 * 2));
    [pixel.r(), pixel.g(), pixel.b()]
}

#[test]
fn stack_menu_uses_the_whole_sibling_cohort_and_one_history_entry_on_both_sizes() {
    for size @ (w, _) in [(1298.0, 1029.0), (820.0, 760.0)] {
        let mut host = setup(0);
        let mut now = 6000;
        let before_image = frame(&mut host, size, now, "stack-before");
        let row = root(&mut host, size, "Rectangle", &mut now);
        let baseline = host.editor_state().doc.clone();
        let camera = host.editor_state().viewport;
        let selection = host.editor_state().selection.clone();
        let before = order(&host, false);
        assert_eq!(before, ["stack-frame", "stack-ellipse", "stack-rect"]);

        let menu = tree(&mut host, size);
        let find = |name| item(&menu, Role::MenuItem, |n| n == name).1;
        assert_eq!(find(FRONT).y0 - find("Paste to replace").y1, 9.0);
        assert_eq!(find(BACK).y0, find(FRONT).y1);
        assert_eq!(find("Group Selection").y0 - find(BACK).y1, 9.0);
        let front_image = choose(&mut host, size, FRONT, "pointer", row, &mut now);
        assert_eq!(overlap(&before_image), [245, 171, 101]);
        assert_eq!(overlap(&front_image), [204, 204, 204]);
        let after = host.editor_state().doc.clone();
        let front = order(&host, false);
        assert_eq!(front, ["stack-rect", "stack-frame", "stack-ellipse"]);
        assert_eq!(host.editor_state().viewport, camera);
        assert_eq!(host.editor_state().selection, selection);
        assert_eq!(
            host.editor_state().doc.pages.as_ref().unwrap()[1],
            baseline.pages.as_ref().unwrap()[1]
        );
        root(&mut host, size, "Rectangle", &mut now);
        choose(&mut host, size, FRONT, "semantic", row, &mut now);
        assert_eq!(host.editor_state().doc, after);
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, baseline);
        assert!(
            !host.editor_state().history.can_undo(),
            "front moves in one edit and its edge is free"
        );
        assert!(host.apply_redo());
        assert_eq!(host.editor_state().doc, after);

        root(&mut host, size, "Rectangle", &mut now);
        let back_image = choose(&mut host, size, BACK, "keyboard", row, &mut now);
        assert_eq!(overlap(&back_image), overlap(&before_image));
        assert_eq!(host.editor_state().doc, baseline);
        root(&mut host, size, "Rectangle", &mut now);
        choose(&mut host, size, BACK, "pointer", row, &mut now);
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, after);
        assert!(host.apply_redo());
        assert_eq!(host.editor_state().doc, baseline);

        key(&mut host, "Enter");
        assert_eq!(
            host.editor_state().doc,
            baseline,
            "row focus does not activate the eye"
        );
        let (eye, _) = item(&tree(&mut host, size), Role::Button, |name| {
            name == "Rectangle · Toggle Visibility"
        });
        assert!(host.apply_a11y_action(eye, true));
        assert_eq!(tree(&mut host, size).focus.0, eye);
        key(&mut host, "Enter");
        assert_eq!(
            tree(&mut host, size)
                .nodes
                .iter()
                .find(|(id, _)| id.0 == eye)
                .unwrap()
                .1
                .toggled(),
            Some(Toggled::False)
        );
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, baseline);
        println!("{w}: {before:?} => {front:?} => {before:?}, row {row}, separate eye {eye}");
    }
}

#[test]
fn nested_layer_stays_in_its_parent_and_locked_or_stale_rows_cannot_reorder() {
    let size = (1298.0, 1029.0);
    let mut now = 6800;
    let mut host = setup(1);
    frame(&mut host, size, now, "nested-before");
    let row = root(&mut host, size, "Rectangle", &mut now);
    let original = host.editor_state().doc.clone();
    let baseline = order(&host, true);
    let root_order = order(&host, false);
    choose(&mut host, size, FRONT, "semantic", row, &mut now);
    assert_eq!(
        order(&host, true),
        ["stack-nested-rect", "stack-nested-ellipse"]
    );
    assert_eq!(order(&host, false), root_order);
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, original);
    assert_eq!(order(&host, true), baseline);

    root(&mut host, size, "Rectangle", &mut now);
    let (stale, _) = item(&tree(&mut host, size), Role::MenuItem, |label| {
        label == FRONT
    });
    host.editor_state_mut()
        .set_single_selection(NodeId::new("stack-nested-ellipse"));
    assert!(!host.apply_a11y_action(stale, false));
    assert_eq!(host.editor_state().doc, original);
    assert!(!host.editor_state().history.can_undo());
    key(&mut host, "Escape");
    now += 151;
    frame(&mut host, size, now, "nested-stale-closed");

    root(&mut host, size, "Outside reference", &mut now);
    assert!(!tree(&mut host, size)
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some(FRONT)));
    assert!(!host.apply_a11y_action(stale, false));
    assert_eq!(host.editor_state().doc, original);

    key(&mut host, "Escape");
    now += 151;
    frame(&mut host, size, now, "nested-locked-closed");
    let state = host.editor_state_mut();
    state.set_single_selection(NodeId::new("stack-nested-rect"));
    state.toggle_selection(NodeId::new("stack-nested-ellipse"));
    root(&mut host, size, "Rectangle", &mut now);
    assert_eq!(host.editor_state().selection_count(), 2);
    assert!(!host.apply_a11y_action(stale, false));
    assert_eq!(host.editor_state().doc, original);
}
