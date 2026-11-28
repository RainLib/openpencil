//! Real Skia frames and native host input for a same-sibling replacement.

use super::document_clipboard::{member, open};
use super::*;
use op_editor_core::{walkers, NodeId, PenNodeExt, Viewport};

const FIXTURE: &str = include_str!("../../../../docs/testing/fixtures/layer-paste-replace.op");

fn host(camera: Viewport) -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    let doc = op_pen_loader::load_canonical(FIXTURE).unwrap().value;
    host.install_imported_state(EditorState::from_document(doc));
    let state = host.editor_state_mut();
    state.viewport = camera;
    state.editor_ui.home.hide();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    host
}

fn copy(host: &mut WidgetHostNative, size: Size, name: &str, now: &mut u64) -> u64 {
    let row = open(host, size, name, now);
    let (_, hit) = item(&tree(host, size), Role::MenuItem, |s| s == "Copy");
    click(host, size, hit);
    *now += 151;
    frame(host, size, *now, "replace-source-copied");
    assert_eq!(tree(host, size).focus.0, row);
    row
}

fn rgb(image: &skia_safe::Image, (x, y): (f32, f32)) -> [u8; 3] {
    let color = image
        .peek_pixels()
        .unwrap()
        .get_color(((x * 2.0) as i32, (y * 2.0) as i32));
    [color.r(), color.g(), color.b()]
}

#[test]
fn paste_to_replace_keeps_visual_corner_and_focuses_surviving_source_in_native() {
    for size @ (w, _) in [(1298.0, 1029.0), (820.0, 760.0)] {
        for nested in [false, true] {
            let scene = if nested { "nested" } else { "root" };
            let (src, tgt) = if nested {
                ("Nested Source", "Nested Target")
            } else {
                ("Root Source", "Root Target")
            };
            let (old_rgb, new_rgb, visual) = if nested {
                ([0xaa, 0x3d, 0xdd], [0x17, 0x8c, 0x57], (92.0, 406.0))
            } else {
                ([0x30, 0x5d, 0xd9], [0xe5, 0x49, 0x37], (102.0, 141.0))
            };
            let zoom = if w > 1000.0 { 1.25 } else { 0.85 };
            let center = (if w > 1000.0 { 690.0 } else { 490.0 }, 375.0);
            let camera = Viewport {
                zoom,
                pan_x: center.0 - (visual.0 + 12.0) * zoom,
                pan_y: center.1 - (visual.1 + 12.0) * zoom,
            };
            let mut host = host(camera);
            let mut now = 22_000;
            let original = host.editor_state().doc.clone();
            let copy_row = copy(&mut host, size, src, &mut now);
            let before = frame(&mut host, size, now, &format!("replace-{scene}-before"));
            assert_eq!(rgb(&before, center), old_rgb);
            let clipboard = host.editor_state().clipboard.clone();
            let target_row = open(&mut host, size, tgt, &mut now);
            frame(&mut host, size, now, &format!("replace-{scene}-menu"));
            let tr = tree(&mut host, size);
            let (replace, hit) = item(&tr, Role::MenuItem, |s| s == "Paste to replace");
            let (_, paste) = item(&tr, Role::MenuItem, |s| s == "Paste");
            assert_eq!(replace, 71_262);
            assert!(!member(&tr, replace).is_disabled());
            assert_eq!(paste.y1, hit.y0);
            let old_selection = host.editor_state().selection.clone();
            match (w > 1000.0, nested) {
                (true, false) => click(&mut host, size, hit),
                (false, true) => assert!(host.apply_a11y_action(replace, false)),
                _ => {
                    focus_menu_item(&mut host, size, replace);
                    key(&mut host, "Enter");
                }
            }
            let after = host.editor_state().doc.clone();
            assert!(host.apply_a11y_action(replace, false));
            assert_eq!(
                host.editor_state().doc,
                after,
                "exit must swallow repeated activation"
            );
            let id = host.editor_state().selection.anchor.clone();
            assert_ne!(id, old_selection.anchor);
            let mut expected = original.clone();
            let mut replacement = clipboard[0].clone();
            let pos = if nested {
                [68.0, 110.0]
            } else {
                [102.0, 141.0]
            };
            replacement.base_mut().id = id.as_str().to_owned();
            replacement.base_mut().x = Some(pos[0]);
            replacement.base_mut().y = Some(pos[1]);
            if nested {
                expected.children[3].children_mut().unwrap()[1] = replacement;
            } else {
                expected.children[1] = replacement;
            }
            assert_eq!(after, expected);
            assert_eq!(host.editor_state().clipboard, clipboard);
            assert_eq!(host.editor_state().viewport, camera);
            assert!(
                host.pending_layer_text_copy().is_none() && host.take_layer_png_copy().is_none()
            );
            now += 151;
            let painted = frame(&mut host, size, now, &format!("replace-{scene}-after"));
            assert_eq!(rgb(&painted, center), new_rgb);
            let tr = tree(&mut host, size);
            assert_eq!(tr.focus.0, copy_row);
            assert!(tr.nodes.iter().all(|(n, _)| n.0 != target_row));
            assert_eq!(member(&tr, copy_row).is_selected(), Some(false));
            let eye = member(&tr, copy_row).children()[0];
            // The native host delegates traversal beyond an active menu.
            // The platform-free test supplies the accessibility focus action.
            assert_eq!(
                host.apply_editor_navigation_key("Tab", "Tab", None, (false, false, false), false),
                None
            );
            assert!(host.apply_a11y_action(eye.0, true));
            assert_eq!(tree(&mut host, size).focus, eye);
            assert_eq!(host.editor_state().selection.anchor, id);
            assert!(host.apply_undo());
            assert_eq!(host.editor_state().doc, original);
            assert_eq!(host.editor_state().selection, old_selection);
            assert!(!host.editor_state().history.can_undo());
            assert!(host.apply_redo());
            assert_eq!(host.editor_state().doc, expected);
            assert_eq!(host.editor_state().selection.anchor, id);
            println!("{w} {scene}: replacement at {pos:?}, selected {id:?}, original source row {copy_row} focused");
        }
    }
}

#[test]
fn replace_disables_stale_rows_at_native_activation_without_spending_history() {
    let size = (820.0, 760.0);
    for fault in ["empty", "locked target", "locked parent", "deleted source"] {
        let mut host = host(Viewport::IDENTITY);
        let mut now = 26_000;
        frame(&mut host, size, now, "replace-guard-before");
        if fault != "empty" {
            copy(&mut host, size, "Nested Source", &mut now);
        }
        let origin = open(&mut host, size, "Nested Target", &mut now);
        let tr = tree(&mut host, size);
        let (replace, hit) = item(&tr, Role::MenuItem, |s| s == "Paste to replace");
        assert_eq!(member(&tr, replace).is_disabled(), fault == "empty");
        let state = host.editor_state_mut();
        match fault {
            "locked target" => assert!(state.toggle_node_locked(&NodeId::new("nested-target"))),
            "locked parent" => assert!(state.toggle_node_locked(&NodeId::new("replace-frame"))),
            "deleted source" => assert!(walkers::remove_from_children(
                state.active_children_mut(),
                &NodeId::new("nested-source")
            )),
            _ => {}
        }
        let doc = state.doc.clone();
        let clipboard = state.clipboard.clone();
        assert!(host.apply_a11y_action(replace, false));
        click(&mut host, size, hit);
        frame(&mut host, size, now, &format!("replace-guard-{fault}"));
        assert!(member(&tree(&mut host, size), replace).is_disabled());
        assert_eq!(host.editor_state().doc, doc);
        assert_eq!(host.editor_state().clipboard, clipboard);
        assert!(!host.editor_state().history.can_undo());
        key(&mut host, "Escape");
        frame(&mut host, size, now + 151, "replace-guard-closed");
        assert_eq!(tree(&mut host, size).focus.0, origin);
    }
}
