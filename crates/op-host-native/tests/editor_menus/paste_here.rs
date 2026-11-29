//! Font-independent raster swatches, shared hit geometry and live condition dispatch.

use super::document_clipboard::member;
use super::*;
use op_editor_core::editor_ui_state::ThemeMode;
use op_editor_core::{NodeId, PenNodeExt, Viewport};
use op_editor_ui::widgets::host_canvas_geometry::property_panel_rect;

const PASTE_HERE: u64 = 71_269;
const SETTINGS: u64 = 71_256;
const CANVAS: u64 = 4000;
const WIDE: Size = (1298.0, 1029.0);
const NARROW: Size = (760.0, 760.0);
const FIXTURE: &str = r#"{
    "version":"1.1","children":[
        {"type":"rectangle","id":"a","name":"A","x":-171,"y":-286,"width":74,"height":46},
        {"type":"rectangle","id":"b","name":"B","x":-33,"y":-318,"width":45,"height":30},
        {"type":"frame","id":"frame","name":"Outside Frame","x":20,"y":-165,"width":92,"height":70,
         "layout":"none","children":[
           {"type":"rectangle","id":"nested","x":6,"y":11,"width":20,"height":10}
         ]}
    ]
}"#;

fn host(size: Size, zoom: f32) -> (WidgetHostNative, Viewport) {
    host_for(FIXTURE, size, zoom)
}

fn host_for(fixture: &str, size: Size, zoom: f32) -> (WidgetHostNative, Viewport) {
    let mut host = WidgetHostNative::new();
    let doc = op_pen_loader::load_canonical(fixture).unwrap().value;
    assert!(host.install_imported_state(EditorState::from_document(doc)));
    let state = host.editor_state_mut();
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = true;
    state.editor_ui.reduced_motion = false;
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    state
        .editor_ui
        .set_host_theme_override(Some(ThemeMode::Dark));
    let camera = Viewport {
        pan_x: size.0 / 2.0 + 26.0,
        pan_y: size.1 / 2.0,
        zoom,
    };
    state.viewport = camera;
    (host, camera)
}

fn swatch(image: &skia_safe::Image, row: Rect) -> [u8; 3] {
    let [x, y] = [row.x1 - 13.0, (row.y0 + row.y1) / 2.0];
    let c = image
        .peek_pixels()
        .unwrap()
        .get_color(((x * 2.0) as i32, (y * 2.0) as i32));
    [c.r(), c.g(), c.b()]
}

#[test]
fn paste_here_geometry_hover_and_empty_escape_share_the_canvas_menu() {
    for (size, (x, y), (left, top)) in [
        (WIDE, (724.0, 408.0), (726.0, 403.0)),
        (NARROW, (662.0, 585.0), (500.0, 580.0)),
    ] {
        let (mut host, camera) = host(size, 1.0);
        host.editor_state_mut()
            .set_single_selection(NodeId::new("frame"));
        let before = host.editor_state().doc.clone();
        frame(&mut host, size, 1000, "paste-here-before");
        assert!(host.apply_right_press(x, y, size.0, size.1));
        assert_eq!(host.editor_state().selection_count(), 0);
        let idle = frame(&mut host, size, 1250, "paste-here-idle");
        let tr = tree(&mut host, size);
        assert_eq!(tr.focus.0, LAYER_MENU_ID);
        assert_eq!(
            bounds(&tr, LAYER_MENU_ID).unwrap(),
            Rect::new(left, top, left + 160.0, top + 73.0)
        );
        let row = bounds(&tr, PASTE_HERE).unwrap();
        assert_eq!(
            row,
            Rect::new(left + 4.0, top + 4.0, left + 156.0, top + 32.0)
        );
        assert_eq!(
            bounds(&tr, SETTINGS).unwrap(),
            Rect::new(left + 4.0, top + 41.0, left + 156.0, top + 69.0)
        );
        let item = member(&tr, PASTE_HERE);
        assert_eq!(
            (item.role(), item.label()),
            (Role::MenuItem, Some("Paste here"))
        );
        assert!(!item.is_disabled());
        assert_eq!(swatch(&idle, row), [39, 39, 42]);

        let (hx, hy) = center(row);
        host.apply_cursor_move(hx, hy);
        let hovered = frame(&mut host, size, 1251, "paste-here-hover");
        assert_eq!(tree(&mut host, size).focus.0, PASTE_HERE);
        assert_eq!(swatch(&hovered, row), [59, 130, 246]);
        key(&mut host, "Escape");
        frame(&mut host, size, 1500, "paste-here-escape");
        let tr = tree(&mut host, size);
        assert_eq!(tr.focus.0, CANVAS);
        assert!(bounds(&tr, LAYER_MENU_ID).is_none());
        assert_eq!(host.editor_state().doc, before);
        assert_eq!(host.editor_state().selection_count(), 0);
        assert!(!host.editor_state().history.can_undo());

        assert!(host.apply_right_press(x, y, size.0, size.1));
        frame(&mut host, size, 1750, "paste-here-empty");
        key(&mut host, "ArrowDown");
        assert_eq!(tree(&mut host, size).focus.0, PASTE_HERE);
        key(&mut host, "Enter");
        frame(&mut host, size, 2000, "paste-here-empty-dismissed");
        let tr = tree(&mut host, size);
        assert_eq!(tr.focus.0, CANVAS);
        assert!(bounds(&tr, LAYER_MENU_ID).is_none());
        assert_eq!(host.editor_state().doc, before);
        assert_eq!(host.editor_state().viewport, camera);
        assert!(!host.editor_state().history.can_undo());
    }
}

#[test]
fn paste_here_pointer_enter_space_and_ax_use_the_same_camera_and_single_undo() {
    for (size, (x, y), zoom, activate) in [
        (WIDE, (724.0, 408.0), 1.0, "Enter"),
        (WIDE, (724.0, 408.0), 1.25, " "),
        (NARROW, (662.0, 585.0), 1.0, "pointer"),
        (NARROW, (662.0, 585.0), 2.0, "AX"),
    ] {
        let (mut host, camera) = host(size, zoom);
        let state = host.editor_state_mut();
        state.set_single_selection(NodeId::new("a"));
        state.toggle_selection(NodeId::new("b"));
        assert!(host.apply_copy());
        let before = host.editor_state().doc.clone();
        frame(&mut host, size, 2000, "paste-here-source-ready");
        assert!(host.apply_right_press(x, y, size.0, size.1));
        frame(&mut host, size, 2250, "paste-here-root");
        let row = bounds(&tree(&mut host, size), PASTE_HERE).unwrap();
        match activate {
            "pointer" => click(&mut host, size, row),
            "AX" => {
                assert!(host.apply_a11y_action(PASTE_HERE, true));
                assert_eq!(tree(&mut host, size).focus.0, PASTE_HERE);
                assert!(host.apply_a11y_action(PASTE_HERE, false));
            }
            key_name => {
                key(&mut host, "ArrowDown");
                assert_eq!(tree(&mut host, size).focus.0, PASTE_HERE);
                key(&mut host, key_name);
            }
        }

        let state = host.editor_state();
        let roots = state.active_children();
        assert_eq!(roots[2..], before.children);
        let [a, b] = [&roots[1], &roots[0]];
        assert_eq!([a.width_px(), b.width_px()], [Some(74.0), Some(45.0)]);
        // The professional stage is window-local; these are not the
        // menu's final edge, the sidebar width or the click on the row.
        let origin = [(x - camera.pan_x) / zoom, (y - camera.pan_y) / zoom].map(f64::from);
        assert_eq!([a.base().x, b.base().y], origin.map(Some));
        assert_eq!(b.base().x, Some(origin[0] + 138.0));
        assert_eq!(a.base().y, Some(origin[1] + 32.0));
        assert_eq!(
            state.selection.set,
            [NodeId::new(a.id_str()), NodeId::new(b.id_str())]
        );
        assert_eq!(state.viewport, camera);
        let pasted = state.doc.clone();

        // An exit transition may still paint but cannot paste twice.
        assert!(host.apply_a11y_action(PASTE_HERE, false));
        assert_eq!(host.editor_state().doc, pasted);
        frame(&mut host, size, 2500, "paste-here-dismissed");
        let tr = tree(&mut host, size);
        assert_eq!(tr.focus.0, CANVAS);
        assert!(bounds(&tr, LAYER_MENU_ID).is_none());
        assert!(host.apply_undo());
        let state = host.editor_state();
        assert_eq!(state.doc, before);
        assert_eq!(state.selection_count(), 0);
        assert!(!state.history.can_undo());
    }
}

#[test]
fn paste_here_does_not_claim_inspector_or_layers_and_declined_content_closes() {
    let (mut host, _) = host(WIDE, 1.0);
    host.editor_state_mut()
        .set_single_selection(NodeId::new("nested"));
    assert!(
        host.apply_copy(),
        "a nested node is valid ordinary Copy but not a resolved root payload"
    );
    host.editor_state_mut()
        .set_single_selection(NodeId::new("frame"));
    let before = host.editor_state().doc.clone();
    frame(&mut host, WIDE, 3000, "paste-here-selected-frame");
    let panel = property_panel_rect(host.editor_state(), WIDE.0, WIDE.1);
    let _ = host.apply_right_press(panel.origin.x + 20.0, panel.origin.y + 80.0, WIDE.0, WIDE.1);
    let tr = tree(&mut host, WIDE);
    assert!(bounds(&tr, LAYER_MENU_ID).is_none());
    assert_eq!(host.editor_state().selection_count(), 1);

    let (_, layer) = item(&tr, Role::TreeItem, |s| s == "Outside Frame");
    let (x, y) = center(layer);
    assert!(host.apply_right_press(x, y, WIDE.0, WIDE.1));
    frame(&mut host, WIDE, 3250, "paste-here-layers-control");
    let tr = tree(&mut host, WIDE);
    assert!(
        bounds(&tr, 71_259).is_some(),
        "Layers keeps its existing Paste"
    );
    assert!(bounds(&tr, PASTE_HERE).is_none());
    key(&mut host, "Escape");
    frame(&mut host, WIDE, 3500, "paste-here-layers-closed");

    assert!(host.apply_right_press(724.0, 408.0, WIDE.0, WIDE.1));
    frame(&mut host, WIDE, 3750, "paste-here-declined");
    let tr = tree(&mut host, WIDE);
    assert!(!member(&tr, PASTE_HERE).is_disabled());
    let row = bounds(&tr, PASTE_HERE).unwrap();
    click(&mut host, WIDE, row);
    frame(&mut host, WIDE, 4000, "paste-here-declined-closed");
    let tr = tree(&mut host, WIDE);
    assert_eq!(tr.focus.0, CANVAS);
    assert!(bounds(&tr, LAYER_MENU_ID).is_none());
    assert_eq!(host.editor_state().doc, before);
    assert_eq!(host.editor_state().selection_count(), 0);
    assert!(!host.editor_state().history.can_undo());
}

const R150: &str = r##"{
    "version":"1.1","children":[
        {"type":"text","id":"note","name":"R150 note","x":-40,"y":-222,
         "content":"R150 gj","fontSize":16,"fill":"#FFFFFF"},
        {"type":"frame","id":"board","name":"R150 board","x":-90,"y":-135,
         "width":100,"height":70,"layout":"none","children":[
           {"type":"rectangle","id":"kid","x":12,"y":10,"width":20,"height":10}
         ]},
        {"type":"rectangle","id":"turn","name":"R150 turn","x":-175,"y":-35,
         "width":58,"height":41,"rotation":30,"fill":"#CCCCCC"}
    ]
}"##;

#[test]
fn paste_here_uses_real_host_text_frame_and_rotated_copy_bounds() {
    for size in [WIDE, NARROW] {
        let (mut host, camera) = host_for(R150, size, 1.0);
        let before = host.editor_state().doc.clone();
        let mut now = 5000;
        frame(&mut host, size, now, "r150-source-scene");

        // Compute an independent centre-rotation envelope from the current
        // host layout, not the new clipboard resolver or the raster fringe.
        let (note_top, turn_left, turn_top) = {
            let page = host.layout_scene().active_page().unwrap();
            let note = page.find("note").unwrap().bounds;
            let turn = page.find("turn").unwrap();
            assert!(
                note.size.x > 10.0 && note.size.y > 0.0,
                "intrinsic text resolved"
            );
            let (s, c) = turn.rotation.sin_cos();
            let [w, h] = [turn.bounds.size.x, turn.bounds.size.y];
            (
                note.origin.y,
                turn.bounds.origin.x + (w - w * c.abs() - h * s.abs()) / 2.0,
                turn.bounds.origin.y + (h - w * s.abs() - h * c.abs()) / 2.0,
            )
        };
        assert!(turn_left < -175.0 && turn_top < -35.0);
        let blank = if size == WIDE {
            (724.0, 408.0)
        } else {
            (662.0, 585.0)
        };
        let doc_point = (blank.0 - camera.pan_x, blank.1 - camera.pan_y);
        let almost = |actual: f64, expected: f32| {
            assert!(
                (actual - f64::from(expected)).abs() < 0.002,
                "{actual} vs {expected}"
            );
        };

        // First Copy the real Layers Text row, then use the keyboard host
        // route to copy a mixed batch. Both should capture the same scene.
        for mixed in [false, true] {
            if mixed {
                host.editor_state_mut().select_all_top_level();
                assert!(host.apply_copy());
            } else {
                super::document_clipboard::open(&mut host, size, "R150 note", &mut now);
                let (_, row) = item(&tree(&mut host, size), Role::MenuItem, |s| s == "Copy");
                click(&mut host, size, row);
                now += 250;
                frame(&mut host, size, now, "r150-layer-copy");
            }
            assert!(host.apply_right_press(blank.0, blank.1, size.0, size.1));
            now += 250;
            frame(&mut host, size, now, "r150-paste-menu");
            let row = bounds(&tree(&mut host, size), PASTE_HERE).unwrap();
            click(&mut host, size, row);
            let added = if mixed { 3 } else { 1 };
            {
                let state = host.editor_state();
                let roots = state.active_children();
                assert_eq!(roots[added..], before.children);
                assert_eq!(state.selection_count(), added);
                let pasted_note = &roots[added - 1];
                assert_eq!(pasted_note.width_px(), None);
                almost(pasted_note.base().y.unwrap(), doc_point.1);
                if mixed {
                    let turn = &roots[0];
                    let board = &roots[1];
                    assert_eq!(turn.base().rotation, Some(30.0));
                    let dx = doc_point.0 - turn_left;
                    let dy = doc_point.1 - note_top;
                    almost(turn.base().x.unwrap(), -175.0 + dx);
                    almost(turn.base().y.unwrap(), -35.0 + dy);
                    almost(board.base().x.unwrap(), -90.0 + dx);
                    almost(board.base().y.unwrap(), -135.0 + dy);
                    let child = &board.children().unwrap()[0];
                    assert_ne!(child.id_str(), "kid");
                    assert_eq!((child.base().x, child.base().y), (Some(12.0), Some(10.0)));
                } else {
                    almost(pasted_note.base().x.unwrap(), doc_point.0);
                }
                assert_eq!(state.viewport, camera);
            }
            now += 250;
            frame(&mut host, size, now, "r150-paste");
            assert!(host.apply_undo());
            assert_eq!(host.editor_state().doc, before);
            assert!(!host.editor_state().history.can_undo());
        }
    }
}
