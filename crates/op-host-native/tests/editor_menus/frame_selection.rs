//! Skia raster and authoritative Layers navigation for editable frame wrapping.

use super::document_clipboard::{member, open};
use super::*;
use op_editor_core::{walkers, NodeId, PenNodeExt, Viewport};

const FIXTURE: &str = include_str!("../../../../docs/testing/fixtures/layer-frame-selection.op");
const FRAME: u64 = 71_266;

fn scratch(camera: Viewport) -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    let doc = op_pen_loader::load_canonical(FIXTURE).unwrap().value;
    host.install_imported_state(EditorState::from_document(doc));
    let state = host.editor_state_mut();
    state.viewport = camera;
    state.editor_ui.home.hide();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    host
}

fn row(host: &mut WidgetHostNative, size: Size, name: &str) -> (u64, Rect) {
    item(&tree(host, size), Role::TreeItem, |label| label == name)
}

fn select_pair(host: &mut WidgetHostNative, size: Size, names: [&str; 2]) {
    let first = row(host, size, names[0]).1;
    let second = row(host, size, names[1]).1;
    click(host, size, first);
    host.set_modifier_shift(true);
    click(host, size, second);
    host.set_modifier_shift(false);
    assert_eq!(host.editor_state().selection_count(), 2);
}

fn doc_px(image: &skia_safe::Image, v: Viewport, (x, y): (f32, f32)) -> [u8; 3] {
    let rgba = image.peek_pixels().unwrap().get_color((
        ((v.pan_x + x * v.zoom) * 2.0) as i32,
        ((v.pan_y + y * v.zoom) * 2.0) as i32,
    ));
    [rgba.r(), rgba.g(), rgba.b()]
}

#[test]
fn layer_menu_frames_editable_siblings_with_pixels_focus_and_one_native_undo() {
    for size @ (w, _) in [(1298.0, 1029.0), (820.0, 760.0)] {
        for nested in [false, true] {
            let (source, target, ids, tag, origin, union, world, pixels) = if nested {
                (
                    "Nested Source",
                    "Nested Target",
                    ["nested-source", "nested-target"],
                    "frame-nested",
                    (38.5, 341.5),
                    [18.25, 31.5, 103.0, 126.0],
                    [(52.0, 353.0), (110.0, 433.0), (83.0, 391.0)],
                    [[23, 140, 87], [170, 61, 221]],
                )
            } else {
                (
                    "Root Source",
                    "Root Target",
                    ["root-source", "root-target"],
                    "frame-root",
                    (30.25, 60.5),
                    [30.25, 60.5, 110.0, 121.0],
                    [(45.0, 78.0), (106.0, 145.0), (75.0, 109.0)],
                    [[229, 73, 55], [48, 93, 217]],
                )
            };
            let zoom = if w > 1000.0 { 1.25 } else { 0.85 };
            let left = if w > 1000.0 { 595.0 } else { 452.0 };
            let camera = Viewport {
                zoom,
                pan_x: left - origin.0 * zoom,
                pan_y: 310.0 - origin.1 * zoom,
            };
            let mut host = scratch(camera);
            let mut now = 41_000;
            frame(&mut host, size, now, &format!("{tag}-boot"));
            let cohort = if w > 1000.0 {
                [source, target]
            } else {
                [target, source]
            };
            select_pair(&mut host, size, cohort);
            let previous_selection = host.editor_state().selection.clone();
            let previous_doc = host.editor_state().doc.clone();
            let before = frame(&mut host, size, now, &format!("{tag}-before"));
            let (_, scene) = host.editor_state_mut_and_layout_scene();
            let page = scene.active_page().unwrap();
            let before_bounds = ids.map(|id| page.find(id).unwrap().bounds);
            let paint = world.map(|point| doc_px(&before, camera, point));
            assert_eq!(paint[..2], pixels);
            let source_row = open(&mut host, size, cohort[1], &mut now);
            frame(&mut host, size, now, &format!("{tag}-menu"));
            let tr = tree(&mut host, size);
            let (id, rect) = item(&tr, Role::MenuItem, |s| s == "Frame selection");
            let (_, group) = item(&tr, Role::MenuItem, |s| s == "Group Selection");
            assert_eq!(id, FRAME);
            assert_eq!(group.y1, rect.y0);
            assert!(!member(&tr, id).is_disabled());
            assert_eq!(host.editor_state().selection, previous_selection);
            match (w > 1000.0, nested) {
                (true, false) => click(&mut host, size, rect),
                (false, true) => assert!(host.apply_a11y_action(id, false)),
                _ => {
                    focus_menu_item(&mut host, size, id);
                    key(&mut host, "Enter");
                }
            }
            let id = host.editor_state().selection.anchor.clone();
            let final_doc = host.editor_state().doc.clone();
            let new_frame = walkers::find_node(host.editor_state().active_children(), &id).unwrap();
            assert!(matches!(
                new_frame,
                jian_ops_schema::node::PenNode::Frame(_)
            ));
            assert_eq!(
                [
                    new_frame.base().x.unwrap(),
                    new_frame.base().y.unwrap(),
                    new_frame.width_px().unwrap(),
                    new_frame.height_px().unwrap()
                ],
                union
            );
            assert_eq!(
                new_frame
                    .children()
                    .unwrap()
                    .iter()
                    .map(|n| n.base().name.as_deref().unwrap())
                    .collect::<Vec<_>>(),
                [target, source]
            );
            assert_eq!(host.editor_state().viewport, camera);
            assert!(host.editor_state().clipboard.is_empty());
            assert!(
                host.pending_layer_text_copy().is_none() && host.take_layer_png_copy().is_none()
            );

            assert!(host.apply_a11y_action(FRAME, false));
            assert_eq!(host.editor_state().doc, final_doc);
            now += 151;
            let after = frame(&mut host, size, now, &format!("{tag}-selected"));
            assert_eq!(world.map(|point| doc_px(&after, camera, point)), paint);
            let (_, scene) = host.editor_state_mut_and_layout_scene();
            let page = scene.active_page().unwrap();
            assert_eq!(ids.map(|id| page.find(id).unwrap().bounds), before_bounds);
            let tr = tree(&mut host, size);
            let (new_row, row_rect) = item(&tr, Role::TreeItem, |n| n == "Frame 2");
            assert_ne!(new_row, source_row);
            assert_eq!(tr.focus.0, new_row);
            assert_eq!(member(&tr, new_row).is_selected(), Some(true));
            assert_eq!(member(&tr, new_row).is_expanded(), Some(false));
            assert_eq!(
                member(&tr, new_row).level(),
                Some(if nested { 2 } else { 1 })
            );
            assert!(tr.nodes.iter().all(|(n, _)| n.0 != source_row));
            let x = row_rect.x0 as f32 + if nested { 31.0 } else { 19.0 };
            let (_, y) = center(row_rect);
            host.apply_cursor_move(x, y);
            assert!(host.apply_press(x, y, w, size.1));
            host.apply_release();
            frame(&mut host, size, now + 1, &format!("{tag}-expanded"));
            assert_eq!(
                member(&tree(&mut host, size), new_row).is_expanded(),
                Some(true)
            );
            assert_eq!(row(&mut host, size, cohort[1]).0, source_row);
            assert_eq!(
                member(&tree(&mut host, size), source_row).level(),
                Some(if nested { 3 } else { 2 })
            );
            assert!(host.apply_undo());
            assert_eq!(host.editor_state().doc, previous_doc);
            assert_eq!(host.editor_state().selection, previous_selection);
            assert!(!host.editor_state().history.can_undo());
            assert!(host.apply_redo());
            assert_eq!(host.editor_state().doc, final_doc);
            assert_eq!(host.editor_state().selection.anchor, id);
            println!(
                "{w} {tag} {union:?}, original pixel locations {world:?}, Frame row {new_row}"
            );
        }
    }
}

#[test]
fn frame_action_revalidates_locks_and_stays_out_of_the_canvas_menu() {
    let size = (820.0, 760.0);
    let camera = Viewport {
        zoom: 1.0,
        pan_x: 429.0,
        pan_y: -50.0,
    };
    let mut host = scratch(camera);
    let mut now = 45_000;
    frame(&mut host, size, now, "frame-guard-before");
    assert!(host.apply_right_press(482.0, 302.0, size.0, size.1));
    now += 151;
    let image = frame(&mut host, size, now, "frame-guard-canvas-menu");
    assert!(!host.editor_rail_menu_active());
    assert!(host.editor_state().editor_ui.layer_context_menu.is_some());
    assert!(bounds(&tree(&mut host, size), FRAME).is_none());
    drop(image);
    assert!(host.apply_escape());
    assert!(host.editor_state().editor_ui.layer_context_menu.is_none());

    select_pair(&mut host, size, ["Nested Source", "Nested Target"]);
    let origin = open(&mut host, size, "Nested Target", &mut now);
    assert!(!member(&tree(&mut host, size), FRAME).is_disabled());
    let existing = NodeId::new("existing-frame");
    walkers::find_node_mut(&mut host.editor_state_mut().doc.children, &existing)
        .unwrap()
        .base_mut()
        .locked = Some(true);
    let old = host.editor_state().doc.clone();
    let selection = host.editor_state().selection.clone();
    assert!(host.apply_a11y_action(FRAME, false));
    assert!(member(&tree(&mut host, size), FRAME).is_disabled());
    assert_eq!(host.editor_state().doc, old);
    assert_eq!(host.editor_state().selection, selection);
    assert!(!host.editor_state().history.can_undo());
    frame(&mut host, size, now, "frame-guard-disabled");
    key(&mut host, "Escape");
    frame(&mut host, size, now + 151, "frame-guard-return");
    assert_eq!(tree(&mut host, size).focus.0, origin);
}
