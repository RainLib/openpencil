//! Professional Layers parent and tools through the native host and Skia.

use super::document_clipboard::{member, open};
use super::*;
use op_editor_core::{NodeId, PenNodeExt, Viewport};

fn scratch(w: f32) -> WidgetHostNative {
    let fixture = include_str!("../../../../docs/testing/fixtures/layer-paste-replace.op");
    let mut doc = op_pen_loader::load_canonical(fixture).unwrap().value;
    doc.children.rotate_right(1);
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(doc));
    let state = host.editor_state_mut();
    let z = if w > 1000.0 { 1.0 } else { 0.5 };
    let x = if w > 1000.0 { 570.0 } else { 436.0 };
    state.viewport = Viewport {
        zoom: z,
        pan_x: x - 20.0 * z,
        pan_y: 250.0 - 300.0 * z,
    };
    state.editor_ui.home.hide();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    host
}

fn pixel(img: &skia_safe::Image, camera: Viewport, x: f32, y: f32) -> [u8; 3] {
    let sample = img.peek_pixels().unwrap().get_color((
        ((camera.pan_x + x * camera.zoom) * 2.0) as i32,
        ((camera.pan_y + y * camera.zoom) * 2.0) as i32,
    ));
    [sample.r(), sample.g(), sample.b()]
}

#[test]
fn layer_parent_mirrors_one_selected_frame_and_keeps_existing_tools() {
    for size @ (w, _) in [(1298.0, 1029.0), (820.0, 760.0)] {
        let mut host = scratch(w);
        let mut now = 35_000;
        let old = host.editor_state().doc.clone();
        let camera = host.editor_state().viewport;
        let initial = frame(&mut host, size, now, "r61-before");
        let x = 20.0 + 31.0 + 41.0 / 2.0;
        let y = 300.0 + 28.0 + 33.0 / 2.0;
        let green = [23, 140, 87];
        assert_eq!(pixel(&initial, camera, x, y), green);
        for horizontal in [true, false] {
            let name = if horizontal {
                "Flip horizontal"
            } else {
                "Flip vertical"
            };
            let source_row = open(&mut host, size, "Replace Frame", &mut now);
            let active = tree(&mut host, size);
            let (id, hit) = item(&active, Role::MenuItem, |n| n == name);
            assert!(!member(&active, id).is_disabled());
            let (_, copy) = item(&active, Role::MenuItem, |n| n == "Copy");
            let (_, last) = item(&active, Role::MenuItem, |n| n == "Layer actions");
            let parent = bounds(&active, LAYER_MENU_ID).unwrap();
            assert_eq!(
                (parent.x0, parent.y0, parent.y1 - parent.y0),
                (201.0, copy.y0 - 4.0, 454.0)
            );
            assert_eq!(last.y1 + 4.0, parent.y1);
            if horizontal == (w > 1000.0) {
                click(&mut host, size, hit);
            } else {
                focus_menu_item(&mut host, size, id);
                key(&mut host, "Enter");
            }
            now += 151;
            let painted = frame(
                &mut host,
                size,
                now,
                if horizontal {
                    "r61-flip-x"
                } else {
                    "r61-flip-y"
                },
            );
            let (new_x, new_y) = if horizontal {
                (40.0 + 241.0 - x, y)
            } else {
                (x, 600.0 + 245.0 - y)
            };
            assert_eq!(
                pixel(&painted, camera, new_x, new_y),
                green,
                "genuine transformed child in Skia"
            );
            assert_ne!(pixel(&painted, camera, x, y), green);
            assert_eq!(tree(&mut host, size).focus.0, source_row);
            let mut expected = old.clone();
            if horizontal {
                expected.children[0].base_mut().flip_x = Some(true);
            } else {
                expected.children[0].base_mut().flip_y = Some(true);
            }
            assert_eq!(host.editor_state().doc, expected);
            assert_eq!(host.editor_state().viewport, camera);
            assert!(host.apply_undo());
            assert_eq!(host.editor_state().doc, old);
            assert!(!host.editor_state().history.can_undo());
            assert!(host.apply_redo());
            assert_eq!(host.editor_state().doc, expected);
            assert!(host.apply_undo());
        }
        let row = open(&mut host, size, "Replace Frame", &mut now);
        let (opener, hit) = item(&tree(&mut host, size), Role::MenuItem, |n| {
            n == "Layer actions"
        });
        if w > 1000.0 {
            focus_menu_item(&mut host, size, opener);
            key(&mut host, "ArrowRight");
        } else {
            let (x, y) = center(hit);
            host.apply_cursor_move(x, y);
            frame(&mut host, size, now + 101, "r61-tools-enter");
        }
        now += 260;
        frame(&mut host, size, now, "r61-tools");
        let tr = tree(&mut host, size);
        assert!(bounds(&tr, 71_280).is_some());
        assert_eq!(member(&tr, opener).is_expanded(), Some(true));
        let (rename, _) = item(&tr, Role::MenuItem, |n| n == "Rename");
        assert_eq!(tr.focus.0, if w > 1000.0 { rename } else { opener });
        key(&mut host, "Escape");
        now += 151;
        frame(&mut host, size, now, "r61-child-escaped");
        assert_eq!(tree(&mut host, size).focus.0, opener);
        key(&mut host, "Escape");
        now += 151;
        frame(&mut host, size, now, "r61-parent-escaped");
        assert_eq!(tree(&mut host, size).focus.0, row);

        open(&mut host, size, "Replace Frame", &mut now);
        assert!(host.apply_a11y_action(opener, false));
        now += 151;
        frame(&mut host, size, now, "r61-tools-reopened");
        let tr = tree(&mut host, size);
        let (_, lock) = item(&tr, Role::MenuItem, |n| n == "Toggle Lock");
        click(&mut host, size, lock);
        now += 151;
        frame(&mut host, size, now, "r61-locked");
        assert_eq!(
            host.editor_state().active_children()[0].base().locked,
            Some(true)
        );
        assert_eq!(tree(&mut host, size).focus.0, row);
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, old);
        assert!(!host.editor_state().history.can_undo());
        assert_eq!(
            host.editor_state().selection.anchor,
            NodeId::new("replace-frame")
        );
    }
}

#[test]
fn layer_parent_localizes_new_roles_and_leaves_canvas_context_menu_alone() {
    use op_editor_ui::widgets::{
        editor_menus,
        layer_context_menu::{LayerContextAction, LayerContextMenu},
    };
    use op_editor_ui::Point2D;

    let size = (1298.0, 1029.0);
    let mut host = scratch(size.0);
    let mut now = 42_000;
    host.editor_state_mut()
        .editor_ui
        .set_host_locale_override(Some(Locale::ZhCn));
    frame(&mut host, size, now, "r61-locale-before");
    open(&mut host, size, "Replace Frame", &mut now);
    let tr = tree(&mut host, size);
    for text in ["水平翻转", "垂直翻转", "图层操作"] {
        assert!(tr
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::MenuItem && node.label() == Some(text)));
    }
    assert!(host.apply_a11y_action(71_263, false));
    now += 151;
    frame(&mut host, size, now, "r61-zh-tools");
    assert_eq!(tree(&mut host, size).focus.0, 71_281);
    key(&mut host, "Escape");
    key(&mut host, "Escape");
    now += 151;
    frame(&mut host, size, now, "r61-tools-dismissed");

    // The paint on the canvas really contains the selected frame here.
    let (x, y) = (647.0, 344.0);
    host.apply_cursor_move(x, y);
    assert!(host.apply_right_press(x, y, size.0, size.1));
    let state = host.editor_state();
    assert!(!editor_menus::layer_open(state));
    let menu =
        LayerContextMenu::for_state(state, state.editor_ui.layer_context_menu.clone().unwrap());
    let rect = menu.rect();
    assert_eq!((rect.origin.x, rect.origin.y, rect.size.x), (x, y, 168.0));
    assert_eq!(
        menu.hit_test(rect.origin + Point2D::new(20.0, 16.0)),
        Some(LayerContextAction::RenameLayer)
    );
    frame(&mut host, size, now, "r61-legacy-canvas");
}
