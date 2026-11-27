//! Native Skia raster, the real host pointer ladder, and editor keyboard routing.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::{Rect, Role, Toggled, TreeUpdate};
use op_editor_core::{EditorState, Locale, Tool};
use op_editor_ui::widgets::editor_menus::{
    LAYER_MENU_ID, MAIN_SHAPE_ID, PRIMITIVES_MENU_ID, PRIMITIVES_TRIGGER_ID,
};
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-ux-pair.op");
type Size = (f32, f32);

fn frame(host: &mut WidgetHostNative, (w, h): Size, t: u64, name: &str) -> skia_safe::Image {
    host.set_now_ms(t);
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
    let image = surface.image_snapshot();
    if let Some(dir) = std::env::var_os("OPENPENCIL_R8_SKIA_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = image
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("skia-{w}-{name}.png")), png.as_bytes()).unwrap();
    }
    image
}

fn tree(host: &mut WidgetHostNative, (w, h): Size) -> TreeUpdate {
    host.accessibility_tree_update(w, h)
}

fn bounds(tree: &TreeUpdate, id: u64) -> Option<Rect> {
    tree.nodes.iter().find(|(node, _)| node.0 == id)?.1.bounds()
}

fn item(tree: &TreeUpdate, role: Role, matches: impl Fn(&str) -> bool) -> (u64, Rect) {
    let (id, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == role && n.label().is_some_and(&matches))
        .unwrap();
    (id.0, node.bounds().unwrap())
}

fn center(r: Rect) -> (f32, f32) {
    (((r.x0 + r.x1) * 0.5) as f32, ((r.y0 + r.y1) * 0.5) as f32)
}

fn click(host: &mut WidgetHostNative, (w, h): Size, rect: Rect) {
    let (x, y) = center(rect);
    host.apply_cursor_move(x, y);
    assert!(host.apply_press(x, y, w, h));
    host.apply_release();
}

fn key(host: &mut WidgetHostNative, key: &str) {
    assert_eq!(
        host.apply_editor_navigation_key(key, key, None, (false, false, false), false),
        Some(true)
    );
}

fn assert_alpha(
    before: &skia_safe::Image,
    mid: &skia_safe::Image,
    end: &skia_safe::Image,
    at: (f64, f64),
) {
    let color = |im: &skia_safe::Image| {
        let c = im
            .peek_pixels()
            .unwrap()
            .get_color(((at.0 * 2.0) as i32, (at.1 * 2.0) as i32));
        [c.r(), c.g(), c.b()]
    };
    assert_ne!(color(before), color(end));
    assert_eq!(color(end), [39, 39, 42]);
    for ((b, m), e) in color(before).into_iter().zip(color(mid)).zip(color(end)) {
        let expected = f32::from(b) + (f32::from(e) - f32::from(b)) * 0.7756;
        assert!(
            (f32::from(m) - expected).abs() < 2.0,
            "real Skia fade at 75 ms: {m} ≠ {expected}"
        );
    }
}

#[test]
fn rail_menus_run_real_skia_hit_and_key_paths_at_both_widths() {
    for size in [(1298.0, 1029.0), (820.0, 760.0)] {
        let (w, h) = size;
        let doc = jian_ops_schema::load_str(FIXTURE).unwrap().value;
        let mut editor = EditorState::from_document(doc);
        editor.editor_ui.home.hide();
        editor.editor_ui.locale = Locale::EnUs;
        let mut host = WidgetHostNative::new();
        host.install_imported_state(editor);
        host.editor_state_mut()
            .editor_ui
            .set_host_locale_override(Some(Locale::EnUs));
        frame(&mut host, size, 950, "boot");
        let view = host.editor_state().viewport;
        let start = tree(&mut host, size);
        let trigger = bounds(&start, PRIMITIVES_TRIGGER_ID).unwrap();
        let main = bounds(&start, MAIN_SHAPE_ID).unwrap();
        assert!(main.y1 <= trigger.y0);
        let toolbar = op_editor_ui::widgets::Toolbar::for_editor(host.editor_state());
        let rail = op_editor_ui::widgets::host_canvas_geometry::toolbar_rect_for(
            host.editor_state(),
            w,
            h,
        );
        assert_eq!(
            toolbar.hit_test(
                rail,
                op_editor_ui::Point2D::new(center(trigger).0, trigger.y0 as f32)
            ),
            Some(op_editor_ui::widgets::ToolbarHit::ToggleShapePicker)
        );
        click(&mut host, size, main);
        assert_eq!(host.editor_state().tool, Tool::Rect);
        assert!(!host.editor_rail_menu_active());
        host.apply_set_tool(Tool::Select);
        let before = frame(&mut host, size, 1000, "primitives-before");
        click(&mut host, size, trigger);
        assert_eq!(tree(&mut host, size).focus.0, PRIMITIVES_MENU_ID);
        let mid = frame(&mut host, size, 1075, "primitives-mid");
        let intermediate = bounds(&tree(&mut host, size), PRIMITIVES_MENU_ID).unwrap();
        let open = frame(&mut host, size, 1150, "primitives-open");
        let rect = bounds(&tree(&mut host, size), PRIMITIVES_MENU_ID).unwrap();
        assert!(
            (rect.x1 - rect.x0 - 185.875).abs() < 0.01 && (rect.y1 - rect.y0 - 206.0).abs() < 0.01
        );
        assert!(intermediate.x1 - intermediate.x0 < 185.875 && intermediate.y0 == trigger.y0);
        if w == 1298.0 {
            assert_eq!((rect.x0, rect.y0), (436.0, 432.5));
        }
        assert_alpha(&before, &mid, &open, (rect.x0 + 136.0, rect.y0 + 14.0));
        key(&mut host, "Escape");
        frame(&mut host, size, 1225, "primitives-exit");
        assert_eq!(tree(&mut host, size).focus.0, PRIMITIVES_MENU_ID);
        frame(&mut host, size, 1300, "primitives-escaped");
        assert_eq!(tree(&mut host, size).focus.0, PRIMITIVES_TRIGGER_ID);

        let (_, row) = item(&tree(&mut host, size), Role::TreeItem, |label| {
            label == "Rectangle"
        });
        click(&mut host, size, row);
        assert_eq!(host.editor_state().selection.set[0].as_str(), "square-card");
        let selected = host.editor_state().selection.set.clone();
        let (eye, _) = item(&tree(&mut host, size), Role::Button, |label| {
            label.starts_with("Rectangle · ")
        });
        let prior = frame(&mut host, size, 2000, "layer-before");
        let (_, y) = center(row);
        host.apply_cursor_move(199.0, y);
        assert!(host.apply_right_press(199.0, y, w, h));
        assert_eq!(tree(&mut host, size).focus.0, LAYER_MENU_ID);
        let half = frame(&mut host, size, 2075, "layer-mid");
        let settled = frame(&mut host, size, 2150, "layer-open");
        let active = tree(&mut host, size);
        let panel = bounds(&active, LAYER_MENU_ID).unwrap();
        assert_eq!((panel.x0, panel.y0), (199.0, f64::from(y)));
        assert_alpha(&prior, &half, &settled, (panel.x0 + 145.0, panel.y0 + 14.0));
        let (group, group_rect) = item(&active, Role::MenuItem, |label| {
            label.eq_ignore_ascii_case("group selection")
        });
        assert!(active
            .nodes
            .iter()
            .find(|(id, _)| id.0 == group)
            .unwrap()
            .1
            .is_disabled());
        click(&mut host, size, group_rect);
        assert_eq!(host.editor_state().selection.set, selected);
        key(&mut host, "Escape");
        frame(&mut host, size, 2225, "layer-exit");
        assert_eq!(tree(&mut host, size).focus.0, LAYER_MENU_ID);
        frame(&mut host, size, 2300, "layer-escaped");
        let returned = tree(&mut host, size);
        assert_eq!(returned.focus.0, eye);
        assert_eq!(
            returned
                .nodes
                .iter()
                .find(|(id, _)| id.0 == eye)
                .unwrap()
                .1
                .toggled(),
            Some(Toggled::True)
        );
        assert_eq!(host.editor_state().selection.set, selected);
        assert_eq!(host.editor_state().viewport, view);
        assert!(!host.editor_state().is_dirty());

        host.editor_state_mut().editor_ui.reduced_motion = true;
        click(&mut host, size, trigger);
        assert_eq!(
            bounds(&tree(&mut host, size), PRIMITIVES_MENU_ID),
            Some(rect)
        );
        key(&mut host, "Escape");
        assert_eq!(tree(&mut host, size).focus.0, PRIMITIVES_TRIGGER_ID);
        assert!(host.apply_right_press(199.0, y, w, h));
        assert_eq!(bounds(&tree(&mut host, size), LAYER_MENU_ID), Some(panel));
        key(&mut host, "Escape");
        assert_eq!(tree(&mut host, size).focus.0, eye);
        assert!(host
            .editor_state()
            .editor_ui
            .editor_menus
            .deadline(2300)
            .is_none());

        host.editor_state_mut().chat.focused = true;
        click(&mut host, size, trigger);
        assert!(!host.editor_state().chat.focused);
        let (import, _) = item(&tree(&mut host, size), Role::MenuItem, |label| {
            label.contains("SVG")
        });
        assert!(host.apply_a11y_action(import, false));
        assert!(matches!(
            host.editor_state().editor_ui.pending_file_action,
            Some(op_editor_core::FileAction::ImportImageOrSvg)
        ));
        assert!(bounds(&tree(&mut host, size), PRIMITIVES_MENU_ID).is_none());
    }
}
