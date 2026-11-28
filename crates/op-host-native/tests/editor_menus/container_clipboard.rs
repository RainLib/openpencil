//! Cross-frame Layers paste through real native hit, keyboard and a11y routes.

use super::document_clipboard::{member, open};
use super::*;
use op_editor_core::{walkers, NodeId, PenNodeExt, Viewport};

const SCRATCH: &str = include_str!("../../../../docs/testing/fixtures/layer-paste-containers.op");

fn host_with_camera(camera: Viewport) -> WidgetHostNative {
    let doc = op_pen_loader::load_canonical(SCRATCH).unwrap().value;
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(doc));
    let state = host.editor_state_mut();
    state.viewport = camera;
    state.editor_ui.home.hide();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    host
}

fn copy(host: &mut WidgetHostNative, size: Size, source: &str, now: &mut u64) {
    let origin = open(host, size, source, now);
    let (_, hit) = item(&tree(host, size), Role::MenuItem, |name| name == "Copy");
    click(host, size, hit);
    *now += 151;
    frame(host, size, *now, "container-copy");
    assert_eq!(tree(host, size).focus.0, origin);
}

#[test]
fn frame_or_child_row_pastes_into_the_real_frame_in_native_skia() {
    let b_id = NodeId::new("frame-b");
    for size @ (w, h) in [(1298.0, 1029.0), (820.0, 760.0)] {
        let (sx, zoom) = if w == 1298.0 {
            (750.0, 1.25)
        } else {
            (515.0, 0.85)
        };
        let sy = h / 2.0;
        let camera = Viewport {
            zoom,
            pan_x: sx + 73.0 * zoom,
            pan_y: sy - 77.5 * zoom,
        };
        for (tag, source, target, rgb) in [
            ("child", "Source Near", "Target Back", [0xe0, 0x9c, 0x61]),
            ("frame", "Source Far", "Frame B", [0x71, 0xbb, 0x94]),
            ("root", "Root Shape", "Frame B", [0x91, 0xa8, 0xec]),
        ] {
            let mut host = host_with_camera(camera);
            if tag == "frame" {
                host.editor_state_mut()
                    .editor_ui
                    .collapsed_layers
                    .insert(b_id.clone());
            }
            let mut now = 13000;
            frame(&mut host, size, now, &format!("container-{tag}-before"));
            let old = host.editor_state().doc.clone();
            copy(&mut host, size, source, &mut now);
            let saved = host.editor_state().clipboard.clone();
            let row = open(&mut host, size, target, &mut now);
            frame(&mut host, size, now, &format!("container-{tag}-menu"));
            let tr = tree(&mut host, size);
            let (paste, hit) = item(&tr, Role::MenuItem, |name| name == "Paste");
            assert!(!member(&tr, paste).is_disabled());
            let old_selection = host.editor_state().selection.clone();
            match tag {
                "child" => click(&mut host, size, hit),
                "frame" => {
                    focus_menu_item(&mut host, size, paste);
                    key(&mut host, "Enter");
                }
                _ => assert!(host.apply_a11y_action(paste, false)),
            }
            now += 151;
            let result = frame(&mut host, size, now, &format!("container-{tag}-pasted"));
            let tr = tree(&mut host, size);
            let new_id = host.editor_state().selection.anchor.clone();
            let cloned =
                walkers::find_node(host.editor_state().active_children(), &new_id).unwrap();
            assert_ne!(cloned.id_str(), saved[0].id_str());
            assert_eq!(tr.focus.0, row);
            assert_eq!(member(&tr, row).is_selected(), Some(false));
            assert!(!host.editor_state().is_node_collapsed(&b_id));
            assert!(tr.nodes.iter().any(|(_, n)| n.role() == Role::TreeItem
                && n.label() == Some(source)
                && n.is_selected() == Some(true)));
            let mut expected_clone = saved[0].clone();
            expected_clone.base_mut().id = new_id.as_str().to_owned();
            expected_clone.base_mut().x = Some((248.0 - cloned.width_px().unwrap()) / 2.0);
            expected_clone.base_mut().y = Some((227.0 - cloned.height_px().unwrap()) / 2.0);
            assert!(expected_clone.children_mut().unwrap().is_empty());
            let mut expected = old.clone();
            assert_eq!(expected.children[1].id_str(), b_id.as_str());
            expected.children[1]
                .children_mut()
                .unwrap()
                .insert(0, expected_clone);
            assert_eq!(host.editor_state().doc, expected);
            assert_eq!(host.editor_state().clipboard, saved);
            assert_eq!(host.editor_state().viewport, camera);
            assert!(
                host.pending_layer_text_copy().is_none() && host.take_layer_png_copy().is_none()
            );
            let pixel = result
                .peek_pixels()
                .unwrap()
                .get_color((((sx + 5.0) * 2.0) as i32, ((sy + 4.0) * 2.0) as i32));
            assert_eq!([pixel.r(), pixel.g(), pixel.b()], rgb);
            assert!(host.apply_undo());
            assert_eq!(host.editor_state().doc, old);
            assert_eq!(host.editor_state().selection, old_selection);
            assert!(!host.editor_state().history.can_undo());
            assert!(host.apply_redo());
            assert_eq!(host.editor_state().doc, expected);
            assert_eq!(host.editor_state().selection.anchor, new_id);
            println!("{w} {tag} tray paste {new_id} at centre of Frame B, focus {row}");
        }
    }
}

#[test]
fn cross_frame_menu_refuses_a_locked_frame_or_a_stale_copy_on_activation() {
    let size = (820.0, 760.0);
    for (target, fault) in [
        ("Frame B", "direct-lock"),
        ("Target Back", "parent-lock"),
        ("Frame B", "source-removed"),
    ] {
        let mut host = host_with_camera(Viewport::IDENTITY);
        let mut now = 15000;
        frame(&mut host, size, now, "container-guard-before");
        copy(&mut host, size, "Source Near", &mut now);
        let row = open(&mut host, size, target, &mut now);
        let (paste, hit) = item(&tree(&mut host, size), Role::MenuItem, |name| {
            name == "Paste"
        });
        assert!(!member(&tree(&mut host, size), paste).is_disabled());
        let state = host.editor_state_mut();
        if fault == "source-removed" {
            assert!(walkers::remove_from_children(
                state.active_children_mut(),
                &NodeId::new("source-near"),
            ));
        } else {
            assert!(state.toggle_node_locked(&NodeId::new("frame-b")));
        }
        let old = state.doc.clone();
        assert!(host.apply_a11y_action(paste, false));
        click(&mut host, size, hit);
        assert_eq!(host.editor_state().doc, old);
        assert!(!host.editor_state().history.can_undo());
        assert!(member(&tree(&mut host, size), paste).is_disabled());
        frame(&mut host, size, now, &format!("container-guard-{fault}"));
        key(&mut host, "Escape");
        frame(&mut host, size, now + 151, "container-guard-closed");
        assert_eq!(tree(&mut host, size).focus.0, row);
    }
}

#[test]
fn ordinary_native_paste_command_still_appends_with_its_existing_offset() {
    let size = (820.0, 760.0);
    let mut host = host_with_camera(Viewport {
        zoom: 1.0,
        pan_x: 588.0,
        pan_y: 302.5,
    });
    frame(&mut host, size, 17000, "ordinary-command-before");
    let (_, source) = item(&tree(&mut host, size), Role::TreeItem, |s| {
        s == "Source Near"
    });
    click(&mut host, size, source);
    assert!(host.apply_copy());
    let (_, frame_row) = item(&tree(&mut host, size), Role::TreeItem, |s| s == "Frame B");
    click(&mut host, size, frame_row);
    let old = host.editor_state().doc.clone();
    assert!(host.apply_paste());
    let group = host.editor_state().active_children()[1].children().unwrap();
    assert_eq!(group[0].id_str(), "target-front");
    assert_eq!(group[1].id_str(), "target-back");
    assert_eq!(
        (group[2].base().x, group[2].base().y),
        (Some(48.0), Some(47.0))
    );
    assert_eq!(
        host.editor_state().selection.anchor.as_str(),
        group[2].id_str()
    );
    frame(&mut host, size, 17151, "ordinary-command-pasted");
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, old);
    assert!(!host.editor_state().history.can_undo());
}
