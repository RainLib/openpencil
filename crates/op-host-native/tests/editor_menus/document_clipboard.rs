//! Native Layers clipboard menu. Clipboard traffic stays in the editor.

use super::*;
use op_editor_core::{pen_node_ext::PenNodeExt, NodeId, Viewport};

const STACKS: &str = include_str!("../../../../docs/testing/fixtures/layer-stack-order.op");

fn siblings(host: &WidgetHostNative, nested: bool) -> &[jian_ops_schema::node::PenNode] {
    let children = host.editor_state().active_children();
    if nested {
        children[0].children().unwrap()
    } else {
        children
    }
}

pub(super) fn open(host: &mut WidgetHostNative, size: Size, name: &str, clock: &mut u64) -> u64 {
    let (row, bounds) = item(&tree(host, size), Role::TreeItem, |label| label == name);
    let (_, y) = center(bounds);
    host.apply_cursor_move(199.0, y);
    assert!(host.apply_right_press(199.0, y, size.0, size.1));
    *clock += 151;
    host.set_now_ms(*clock);
    row
}

pub(super) fn member(tree: &TreeUpdate, id: u64) -> &accesskit::Node {
    &tree.nodes.iter().find(|(node, _)| node.0 == id).unwrap().1
}

#[test]
fn document_clipboard_layer_menu_pastes_in_place_at_front_once() {
    let original = op_pen_loader::load_canonical(STACKS).unwrap().value;
    for size @ (w, _) in [(1298.0, 1029.0), (820.0, 760.0)] {
        for nested in [false, true] {
            let mut state = EditorState::from_document(original.clone());
            if nested {
                assert!(state.set_active_page(1));
            }
            let mut host = WidgetHostNative::new();
            host.install_imported_state(state);
            if w == 820.0 {
                // Keep the R45 source intersecting the working band here.
                host.editor_state_mut().viewport.pan_x = -145.0;
            }
            let ui = &mut host.editor_state_mut().editor_ui;
            ui.home.hide();
            ui.set_host_locale_override(Some(Locale::EnUs));
            let mut now = 8_000;
            let tag = if nested { "nested" } else { "root" };
            frame(&mut host, size, now, &format!("clipboard-{tag}-before"));
            let initial = host.editor_state().doc.clone();
            let camera = host.editor_state().viewport;
            let (from, to) = if w == 1298.0 {
                ("Rectangle", "Ellipse")
            } else {
                ("Ellipse", "Rectangle")
            };

            let target_row = open(&mut host, size, to, &mut now);
            let tr = tree(&mut host, size);
            let (paste, disabled) = item(&tr, Role::MenuItem, |name| name == "Paste");
            assert!(member(&tr, paste).is_disabled());
            click(&mut host, size, disabled);
            assert!(host.editor_rail_menu_active());
            assert_eq!(host.editor_state().doc, initial);
            key(&mut host, "Escape");
            now += 151;
            frame(&mut host, size, now, &format!("clipboard-{tag}-empty"));
            assert_eq!(tree(&mut host, size).focus.0, target_row);

            let source_row = open(&mut host, size, from, &mut now);
            let tr = tree(&mut host, size);
            let (copy, copy_rect) = item(&tr, Role::MenuItem, |name| name == "Copy");
            let (opener, opener_rect) = item(&tr, Role::MenuItem, |name| name == "Copy as");
            assert_eq!(opener, 71_201, "keep the existing semantic opener ID");
            assert_eq!(copy_rect.y1, opener_rect.y0);
            assert_eq!(opener_rect.y1, bounds(&tr, paste).unwrap().y0);
            if w == 1298.0 {
                click(&mut host, size, copy_rect);
            } else {
                focus_menu_item(&mut host, size, copy);
                key(&mut host, "Enter");
            }
            now += 151;
            frame(&mut host, size, now, &format!("clipboard-{tag}-copied"));
            let saved = host.editor_state().clipboard[0].clone();
            assert_eq!(
                host.editor_state().selection.anchor.as_str(),
                saved.id_str()
            );
            assert_eq!(tree(&mut host, size).focus.0, source_row);
            assert!(
                host.pending_layer_text_copy().is_none() && host.take_layer_png_copy().is_none()
            );
            assert_eq!(host.editor_state().doc, initial);
            assert!(!host.editor_state().history.can_undo());

            let originals: Vec<_> = siblings(&host, nested).to_vec();
            assert_eq!(open(&mut host, size, to, &mut now), target_row);
            frame(&mut host, size, now, &format!("clipboard-{tag}-paste-menu"));
            let tr = tree(&mut host, size);
            assert!(!member(&tr, paste).is_disabled());
            let before_selection = host.editor_state().selection.clone();
            if nested {
                assert!(host.apply_a11y_action(paste, false));
            } else if w == 1298.0 {
                focus_menu_item(&mut host, size, paste);
                key(&mut host, "Enter");
            } else {
                click(&mut host, size, bounds(&tr, paste).unwrap());
            }
            let after = host.editor_state().doc.clone();
            assert!(host.apply_a11y_action(paste, false));
            assert_eq!(
                host.editor_state().doc,
                after,
                "a second action during exit is swallowed"
            );
            now += 151;
            frame(&mut host, size, now, &format!("clipboard-{tag}-pasted"));
            let tr = tree(&mut host, size);
            let group = siblings(&host, nested);
            assert_eq!(&group[1..], originals.as_slice());
            let pasted = &group[0];
            let minted = NodeId::new(pasted.id_str());
            assert_ne!(minted.as_str(), saved.id_str());
            let mut expected = saved.clone();
            expected.base_mut().id = minted.as_str().to_owned();
            // The existing paste cloner materializes an empty child list
            // for variants whose schema supports it, such as rectangles.
            if let Some(children) = expected.children_mut() {
                assert!(children.is_empty());
            }
            assert_eq!(pasted, &expected);
            assert_eq!(host.editor_state().selection.anchor, minted);
            assert_eq!(tr.focus.0, target_row);
            assert_eq!(member(&tr, target_row).is_selected(), Some(false));
            assert_eq!(host.editor_state().viewport, camera);
            assert!(host.apply_undo());
            assert_eq!(host.editor_state().doc, initial);
            assert_eq!(host.editor_state().selection, before_selection);
            assert!(!host.editor_state().history.can_undo());
            assert!(host.apply_redo());
            assert_eq!(host.editor_state().doc, after);
            assert_eq!(host.editor_state().selection.anchor, minted);
            println!(
                "{w} {tag}: pasted {}, selected {minted}, focus {target_row}",
                saved.id_str()
            );
        }
    }
}

fn test_host(nested: bool, camera: Viewport) -> WidgetHostNative {
    let original = op_pen_loader::load_canonical(STACKS).unwrap().value;
    let mut state = EditorState::from_document(original);
    if nested {
        assert!(state.set_active_page(1));
    }
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    let editor = host.editor_state_mut();
    editor.viewport = camera;
    editor.editor_ui.home.hide();
    editor
        .editor_ui
        .set_host_locale_override(Some(Locale::EnUs));
    host
}

#[test]
fn offscreen_root_paste_renders_at_the_current_viewport_centre() {
    for (size, camera, screen_x) in [
        (
            (1298.0, 1029.0),
            Viewport {
                pan_x: -310.0,
                pan_y: -1024.0,
                zoom: 1.5,
            },
            753.5,
        ),
        ((820.0, 760.0), Viewport::IDENTITY, 514.5),
    ] {
        let screen_y = size.1 * 0.5;
        let w = size.0;
        let mut host = test_host(false, camera);
        let mut now = 9000;
        frame(&mut host, size, now, "offscreen-before");
        let initial = host.editor_state().doc.clone();
        let source_row = open(&mut host, size, "Ellipse", &mut now);
        let (_, copy) = item(&tree(&mut host, size), Role::MenuItem, |n| n == "Copy");
        click(&mut host, size, copy);
        now += 151;
        frame(&mut host, size, now, "offscreen-copied");
        assert_eq!(tree(&mut host, size).focus.0, source_row);
        let clipboard = host.editor_state().clipboard[0].clone();
        let row = open(&mut host, size, "Rectangle", &mut now);
        let (paste, hit) = item(&tree(&mut host, size), Role::MenuItem, |n| n == "Paste");
        assert!(!member(&tree(&mut host, size), paste).is_disabled());
        frame(&mut host, size, now, "offscreen-menu");
        if w == 1298.0 {
            click(&mut host, size, hit);
        } else {
            focus_menu_item(&mut host, size, paste);
            key(&mut host, "Enter");
        }
        now += 151;
        let image = frame(&mut host, size, now, "offscreen-pasted");
        assert_eq!(tree(&mut host, size).focus.0, row);
        assert_eq!(
            member(&tree(&mut host, size), row).is_selected(),
            Some(false)
        );
        let node = &host.editor_state().active_children()[0];
        let id = NodeId::new(node.id_str());
        assert_eq!(host.editor_state().selection.anchor, id);
        assert_ne!(node.base().x, clipboard.base().x);
        let mut expected = clipboard.clone();
        expected.base_mut().id = id.as_str().to_owned();
        expected.base_mut().x = Some(
            f64::from((screen_x - camera.pan_x) / camera.zoom)
                - clipboard.width_px().unwrap() / 2.0,
        );
        expected.base_mut().y = Some(
            f64::from((screen_y - camera.pan_y) / camera.zoom)
                - clipboard.height_px().unwrap() / 2.0,
        );
        assert_eq!(node, &expected);
        assert_eq!(host.editor_state().viewport, camera);
        assert_eq!(host.editor_state().clipboard, vec![clipboard]);
        let color = image.peek_pixels().unwrap().get_color((
            ((screen_x + 16.0) * 2.0) as i32,
            ((screen_y + 12.0) * 2.0) as i32,
        ));
        assert_eq!([color.r(), color.g(), color.b()], [0x76, 0x9c, 0xd2]);
        let doc = host.editor_state().doc.clone();
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, initial);
        assert!(!host.editor_state().history.can_undo());
        assert!(host.apply_redo());
        assert_eq!(host.editor_state().doc, doc);
        println!("{w} CSS px: rendered {id} at {screen_x},{screen_y} with an unchanged camera");
    }
}

#[test]
fn layer_paste_rechecks_a_locked_target_parent_and_removed_source_at_activation() {
    use op_editor_core::walkers::remove_from_children;
    let size = (820.0, 760.0);
    for changed in ["stack-nested-rect", "stack-nested", "stack-nested-ellipse"] {
        let mut host = test_host(true, Viewport::IDENTITY);
        let mut now = 12000;
        frame(
            &mut host,
            size,
            now,
            &format!("paste-guard-{changed}-before"),
        );
        open(&mut host, size, "Ellipse", &mut now);
        let (_, copy) = item(&tree(&mut host, size), Role::MenuItem, |n| n == "Copy");
        click(&mut host, size, copy);
        now += 151;
        frame(&mut host, size, now, "paste-guard-copied");
        let row = open(&mut host, size, "Rectangle", &mut now);
        let (paste, hit) = item(&tree(&mut host, size), Role::MenuItem, |n| n == "Paste");
        assert!(!member(&tree(&mut host, size), paste).is_disabled());
        // The menu was open and actionable, then an authored edit invalidated
        // it. A stale pointer or semantic request must not consume history.
        let id = NodeId::new(changed);
        if changed.ends_with("ellipse") {
            assert!(remove_from_children(
                host.editor_state_mut().active_children_mut(),
                &id
            ));
        } else {
            assert!(host.editor_state_mut().toggle_node_locked(&id));
        }
        let doc = host.editor_state().doc.clone();
        let selection = host.editor_state().selection.clone();
        assert!(host.apply_a11y_action(paste, false));
        click(&mut host, size, hit);
        assert_eq!(host.editor_state().doc, doc);
        assert_eq!(host.editor_state().selection, selection);
        assert!(!host.editor_state().history.can_undo());
        assert!(member(&tree(&mut host, size), paste).is_disabled());
        frame(&mut host, size, now, &format!("paste-guard-{changed}"));
        key(&mut host, "Escape");
        frame(&mut host, size, now + 151, "paste-guard-dismissed");
        assert_eq!(tree(&mut host, size).focus.0, row);
    }
}
