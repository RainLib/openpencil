//! Native Skia raster, the real host pointer ladder, and editor keyboard routing.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::{Rect, Role, Toggled, TreeUpdate};
use op_editor_core::{EditorState, Locale, Tool};
use op_editor_ui::widgets::editor_menus::{
    LAYER_MENU_ID, MAIN_SHAPE_ID, PRIMITIVES_MENU_ID, PRIMITIVES_TRIGGER_ID,
};
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};

#[path = "editor_menus/add_flex.rs"]
mod add_flex;
#[path = "editor_menus/container_clipboard.rs"]
mod container_clipboard;
#[path = "editor_menus/context_settings.rs"]
mod context_settings;
#[path = "editor_menus/copy_feedback.rs"]
mod copy_feedback;
#[path = "editor_menus/document_clipboard.rs"]
mod document_clipboard;
#[path = "editor_menus/frame_selection.rs"]
mod frame_selection;
#[path = "editor_menus/parent_layers.rs"]
mod parent_layers;
#[path = "editor_menus/paste_here.rs"]
mod paste_here;
#[path = "editor_menus/replace_clipboard.rs"]
mod replace_clipboard;
#[path = "editor_menus/stack_order.rs"]
mod stack_order;
#[path = "editor_menus/tailwind.rs"]
mod tailwind;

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

fn focus_menu_item(host: &mut WidgetHostNative, size: Size, action: u64) {
    for _ in 0..16 {
        if tree(host, size).focus.0 == action {
            return;
        }
        key(host, "ArrowDown");
    }
    assert_eq!(tree(host, size).focus.0, action);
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

        let (row_id, row) = item(&tree(&mut host, size), Role::TreeItem, |label| {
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
        assert_eq!((panel.x0, panel.y0), (201.0, f64::from(y - 5.0)));
        // Sample empty menu fill between the Copy label and its shortcut.
        assert_alpha(&prior, &half, &settled, (panel.x0 + 115.0, panel.y0 + 14.0));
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
        assert_eq!(returned.focus.0, row_id);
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
        assert_eq!(tree(&mut host, size).focus.0, row_id);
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
            Some(op_editor_core::FileAction::ImportImageOrSvg(
                op_editor_core::svg_import::SvgLinearPlacement::PenEndpoints
            ))
        ));
        assert!(bounds(&tree(&mut host, size), PRIMITIVES_MENU_ID).is_none());
    }
}

#[test]
fn layers_copy_as_projects_the_child_and_delivers_selected_svg_without_history() {
    for size in [(1298.0, 1029.0), (820.0, 760.0), (520.0, 760.0)] {
        let (w, h) = size;
        let mut host = WidgetHostNative::new();
        let doc = jian_ops_schema::load_str(FIXTURE).unwrap().value;
        let mut editor = EditorState::from_document(doc.clone());
        editor.editor_ui.home.hide();
        editor.editor_ui.locale = Locale::EnUs;
        host.install_imported_state(editor);
        host.editor_state_mut()
            .editor_ui
            .set_host_locale_override(Some(Locale::EnUs));
        frame(&mut host, size, 1000, "copy-as-before");
        let start = tree(&mut host, size);
        let (row_id, layer) = item(&start, Role::TreeItem, |label| label == "Rectangle");
        let (_, y) = center(layer);
        assert_eq!(host.editor_state().selection_count(), 0);
        host.apply_cursor_move(199.0, y);
        assert!(host.apply_right_press(199.0, y, w, h));
        let prior = frame(&mut host, size, 1150, "copy-as-parent");
        let tr = tree(&mut host, size);
        let root = bounds(&tr, LAYER_MENU_ID).unwrap();
        let (opener, trigger) = item(&tr, Role::MenuItem, |label| label == "Copy as");
        let selection = host.editor_state().selection.clone();
        let camera = host.editor_state().viewport;
        assert_eq!(selection.set[0].as_str(), "square-card");
        let (x, y2) = center(trigger);
        host.apply_cursor_move(x, y2);
        frame(&mut host, size, 1249, "copy-as-hover-delay");
        assert!(!host.editor_state().editor_ui.editor_menus.copy_as.open);
        frame(&mut host, size, 1250, "copy-as-start");
        let mid = frame(&mut host, size, 1325, "copy-as-mid");
        let (_, mid_rect) = item(&tree(&mut host, size), Role::Menu, |label| {
            label == "Copy as"
        });
        let open = frame(&mut host, size, 1400, "copy-as-open");
        let tr = tree(&mut host, size);
        let (child, rect) = item(&tr, Role::Menu, |label| label == "Copy as");
        let (svg, svg_rect) = item(&tr, Role::MenuItem, |label| label == "Copy as SVG");
        assert_eq!(tr.focus.0, opener);
        assert_eq!(rect.y0, trigger.y0);
        assert!((rect.width() - 160.445).abs() < 0.001);
        assert!(mid_rect.width() < rect.width());
        if w > 520.0 {
            assert!((rect.x0 - root.x1 - 4.0).abs() < 0.001);
        } else {
            assert!(rect.x1 <= root.x0 - 3.99 && rect.x0 >= 8.0);
        }
        // The compact left-flipped menu uses the same fill as the sidebar.
        // At 520 px witness the fade over the painted tree disclosure glyph.
        let witness = if w == 520.0 {
            (rect.x0 + 8.0, rect.y0 + 2.0)
        } else {
            (rect.x0 + 142.0, rect.y0 + 18.0)
        };
        assert_alpha(&prior, &mid, &open, witness);
        let (sx, sy) = center(svg_rect);
        let gap_x = if rect.x0 > root.x0 {
            root.x1 + 2.0
        } else {
            root.x0 - 2.0
        };
        host.apply_cursor_move(gap_x as f32, sy);
        host.apply_cursor_move(sx, sy);
        assert_eq!(tree(&mut host, size).focus.0, svg);
        key(&mut host, "Escape");
        frame(&mut host, size, 1475, "copy-as-child-exit");
        assert_eq!(tree(&mut host, size).focus.0, opener);
        frame(&mut host, size, 1550, "copy-as-child-closed");
        assert!(bounds(&tree(&mut host, size), child).is_none());
        key(&mut host, "ArrowRight");
        key(&mut host, "End");
        assert_eq!(tree(&mut host, size).focus.0, svg);
        key(&mut host, "ArrowLeft");
        key(&mut host, "Escape");
        frame(&mut host, size, 1700, "copy-as-parent-closed");
        assert_eq!(tree(&mut host, size).focus.0, row_id);
        if w == 520.0 {
            continue; // The Inspector can cover the source row at this width.
        }

        // The parent mouse/keyboard semantics above use ordinary motion.
        // Reduced motion still opens immediately for intentional activation.
        host.editor_state_mut().editor_ui.reduced_motion = true;
        for source in ["pointer", "keyboard", "semantic"] {
            assert!(host.apply_right_press(199.0, y, w, h));
            if source == "pointer" {
                click(&mut host, size, trigger);
            } else if source == "keyboard" {
                focus_menu_item(&mut host, size, opener);
                key(&mut host, "ArrowRight");
                key(&mut host, "End");
            } else {
                assert!(host.apply_a11y_action(opener, false));
            }
            assert_eq!(bounds(&tree(&mut host, size), child), Some(rect));
            if source == "pointer" {
                click(&mut host, size, svg_rect);
            } else if source == "keyboard" {
                key(&mut host, "Enter");
            } else {
                host.editor_state_mut().editor_ui.export_dialog_open = true;
                assert!(!host.apply_a11y_action(svg, false));
                assert!(host.pending_layer_text_copy().is_none());
                host.editor_state_mut().editor_ui.export_dialog_open = false;
                assert!(host.apply_a11y_action(svg, false));
            }
            let payload = host.take_layer_text_copy().unwrap().1;
            assert!(payload.starts_with("<svg") || payload.starts_with("<?xml"));
            assert!(
                payload.contains("square-card") && payload.contains("viewBox=\"58 80 220 120\""),
                "{payload}"
            );
            assert!(!payload.contains("accent-card") && !payload.contains("board-2"));
            let state = host.editor_state();
            assert_eq!(state.doc, doc);
            assert_eq!(state.selection, selection);
            assert_eq!(state.viewport, camera);
            assert!(!state.is_dirty() && !state.history.can_undo());
            assert_eq!(tree(&mut host, size).focus.0, row_id);
            if let Some(dir) = std::env::var_os("OPENPENCIL_R8_SKIA_DIR") {
                let path = std::path::PathBuf::from(dir).join(format!("native-{w}-{source}.svg"));
                std::fs::write(path, payload).unwrap();
            }
        }
    }
}

#[test]
fn layers_png_routes_only_the_open_copy_as_item_to_native_delivery() {
    use op_editor_core::NodeId;

    for size in [(1298.0, 1029.0), (820.0, 760.0), (520.0, 760.0)] {
        let (w, h) = size;
        let fixture = include_str!("../../../docs/testing/fixtures/layer-copy-png.op");
        let doc = jian_ops_schema::load_str(fixture).unwrap().value;
        let mut editor = EditorState::from_document(doc.clone());
        editor.editor_ui.home.hide();
        let mut host = WidgetHostNative::new();
        host.install_imported_state(editor);
        {
            let ui = &mut host.editor_state_mut().editor_ui;
            ui.set_host_locale_override(Some(Locale::EnUs));
            ui.reduced_motion = true;
            ui.editor_menus.layer_png_copy_available = true;
        }
        frame(&mut host, size, 3000, "png-before");
        let start = tree(&mut host, size);
        let (row_id, layer) = item(&start, Role::TreeItem, |label| label == "Copy target");
        let (_, y) = center(layer);
        let id = NodeId::new("png-ellipse");
        let camera = host.editor_state().viewport;
        assert!(host.take_layer_png_copy().is_none());
        assert!(!host.apply_a11y_action(71_272, false));
        assert!(host.apply_right_press(199.0, y, w, h));
        let (opener, trigger) = item(&tree(&mut host, size), Role::MenuItem, |label| {
            label == "Copy as"
        });
        // Closed child and higher-priority modal must never queue a copy.
        host.apply_a11y_action(71_272, false);
        assert!(host.take_layer_png_copy().is_none());
        assert!(host.apply_a11y_action(opener, false));
        let open = tree(&mut host, size);
        let (html, _) = item(&open, Role::MenuItem, |label| label == "Copy as HTML + CSS");
        let (tailwind, _) = item(&open, Role::MenuItem, |label| {
            label == "Copy as HTML + Tailwind"
        });
        let (json, _) = item(&open, Role::MenuItem, |label| label == "Copy as JSON");
        let (png, _) = item(&open, Role::MenuItem, |label| label == "Copy as PNG");
        let (svg, _) = item(&open, Role::MenuItem, |label| label == "Copy as SVG");
        let (_, submenu) = item(&open, Role::Menu, |label| label == "Copy as");
        assert_eq!(open.focus.0, html);
        assert_eq!(submenu.height(), 148.0);
        let parent = bounds(&open, LAYER_MENU_ID).unwrap();
        if w == 520.0 {
            assert!(submenu.x1 <= parent.x0 - 3.99 && submenu.x0 >= 8.0);
        } else {
            assert!((submenu.x0 - parent.x1 - 4.0).abs() < 0.001);
        }
        key(&mut host, "ArrowDown");
        assert_eq!(tree(&mut host, size).focus.0, tailwind);
        key(&mut host, "ArrowDown");
        assert_eq!(tree(&mut host, size).focus.0, json);
        key(&mut host, "ArrowDown");
        assert_eq!(tree(&mut host, size).focus.0, png);
        key(&mut host, "ArrowDown");
        assert_eq!(tree(&mut host, size).focus.0, svg);
        key(&mut host, "ArrowUp");
        assert_eq!(tree(&mut host, size).focus.0, png);
        host.editor_state_mut().editor_ui.export_dialog_open = true;
        assert!(!host.apply_a11y_action(png, false));
        assert!(host.take_layer_png_copy().is_none());
        host.editor_state_mut().editor_ui.export_dialog_open = false;
        frame(&mut host, size, 3000, "png-child");
        key(&mut host, "Escape");
        assert_eq!(tree(&mut host, size).focus.0, opener);
        key(&mut host, "Escape");
        assert_eq!(tree(&mut host, size).focus.0, row_id);
        if w == 520.0 {
            continue; // The Inspector can cover the source row after it is selected.
        }
        let selection = host.editor_state().selection.clone();

        for source in ["keyboard", "semantic", "pointer"] {
            assert!(host.apply_right_press(199.0, y, w, h));
            if source == "pointer" {
                click(&mut host, size, trigger);
                let (_, png) = item(&tree(&mut host, size), Role::MenuItem, |label| {
                    label == "Copy as PNG"
                });
                click(&mut host, size, png);
            } else {
                assert!(host.apply_a11y_action(opener, false));
                if source == "keyboard" {
                    key(&mut host, "End");
                    key(&mut host, "ArrowUp");
                    key(&mut host, "Enter");
                } else {
                    assert!(host.apply_a11y_action(png, false));
                }
            }
            let (request_id, scene) = host.take_layer_png_copy().expect("real host delivery");
            assert_eq!(request_id, id);
            assert!(scene.active_page().unwrap().find("png-ellipse").is_some());
            assert!(host.take_layer_png_copy().is_none());
            assert!(host.pending_layer_text_copy().is_none());
            assert_eq!(host.editor_state().doc, doc);
            assert_eq!(host.editor_state().viewport, camera);
            assert_eq!(host.editor_state().selection, selection);
            assert!(!host.editor_state().history.can_undo() && !host.editor_state().is_dirty());
            assert_eq!(tree(&mut host, size).focus.0, row_id);
        }

        assert!(host.apply_right_press(199.0, y, w, h));
        assert!(host.apply_a11y_action(opener, false));
        key(&mut host, "End");
        key(&mut host, "ArrowUp");
        key(&mut host, "Enter");
        host.editor_state_mut()
            .set_single_selection(NodeId::new("png-sentinel"));
        assert!(
            host.take_layer_png_copy().is_none(),
            "discard stale selection"
        );
    }
}

#[test]
fn layers_html_delivers_static_selected_markup_through_the_text_queue() {
    let fixture = include_str!("../../../docs/testing/fixtures/layer-copy-html.op");
    let doc = op_pen_loader::load_canonical(fixture).unwrap().value;
    for size @ (w, h) in [(1298.0, 1029.0), (820.0, 760.0)] {
        let mut host = WidgetHostNative::new();
        let mut editor = EditorState::from_document(doc.clone());
        editor.set_active_page(1);
        host.install_imported_state(editor);
        let ui = &mut host.editor_state_mut().editor_ui;
        ui.home.hide();
        ui.set_host_locale_override(Some(Locale::EnUs));
        ui.reduced_motion = true;
        ui.editor_menus.layer_png_copy_available = true;
        frame(&mut host, size, 4300, "html-before");
        let before = tree(&mut host, size);
        let (row_id, row) = item(&before, Role::TreeItem, |label| label == "Copy HTML frame");
        let (_, y) = center(row);
        let camera = host.editor_state().viewport;
        let mut previous = None;
        for source in ["pointer", "enter", "space", "semantic"] {
            host.apply_cursor_move(199.0, y);
            assert!(host.apply_right_press(199.0, y, w, h));
            assert!(host.pending_layer_text_copy().is_none());
            let (opener, opener_rect) = item(&tree(&mut host, size), Role::MenuItem, |label| {
                label == "Copy as"
            });
            if source == "pointer" {
                click(&mut host, size, opener_rect);
            } else {
                focus_menu_item(&mut host, size, opener);
                key(&mut host, "ArrowRight");
            }
            let choices = tree(&mut host, size);
            let (id, html) = item(&choices, Role::MenuItem, |label| {
                label == "Copy as HTML + CSS"
            });
            let (_, png) = item(&choices, Role::MenuItem, |label| label == "Copy as PNG");
            let (_, svg) = item(&choices, Role::MenuItem, |label| label == "Copy as SVG");
            assert!(html.y0 < png.y0 && png.y0 < svg.y0);
            if source == "pointer" {
                frame(&mut host, size, 4300, "html-open");
                click(&mut host, size, html);
            } else {
                assert_eq!(choices.focus.0, id);
                if source == "semantic" {
                    host.editor_state_mut().editor_ui.export_dialog_open = true;
                    assert!(!host.apply_a11y_action(id, false));
                    assert!(host.pending_layer_text_copy().is_none());
                    host.editor_state_mut().editor_ui.export_dialog_open = false;
                    assert!(host.apply_a11y_action(id, false));
                } else {
                    key(&mut host, if source == "enter" { "Enter" } else { " " });
                }
            }
            let html = host.take_layer_text_copy().unwrap().1;
            assert!(html.contains("data-op-layer=\"html-frame\""));
            assert!(html.contains("HTML &lt;R28&gt; &amp; local"));
            assert!(html.contains("overflow:hidden") && html.contains("font-weight:700"));
            assert!(
                !html.contains("off-page")
                    && !html.contains("html-vector")
                    && !html.contains("hidden-layer")
            );
            if let Some(last) = previous {
                assert_eq!(last, html);
            }
            if let Some(dir) = std::env::var_os("OPENPENCIL_R8_SKIA_DIR") {
                let file =
                    std::path::PathBuf::from(dir).join(format!("native-{w}-{source}-html.html"));
                std::fs::write(file, &html).unwrap();
            }
            previous = Some(html);
            let state = host.editor_state();
            assert_eq!(state.doc, doc);
            assert_eq!(state.selection.set[0].as_str(), "html-frame");
            assert_eq!(state.viewport, camera);
            assert!(!state.history.can_undo() && !state.is_dirty());
            assert_eq!(tree(&mut host, size).focus.0, row_id);
            assert!(bounds(&tree(&mut host, size), opener).is_none());
        }
    }
}

#[test]
fn layers_json_keeps_selection_and_delivers_only_canonical_safe_data() {
    let fixture = include_str!("../../../docs/testing/fixtures/layer-copy-json.op");
    let doc = op_pen_loader::load_canonical(fixture).unwrap().value;
    for size @ (w, h) in [(1298.0, 1029.0), (820.0, 760.0)] {
        let mut editor = EditorState::from_document(doc.clone());
        assert!(editor.set_active_page(1));
        let mut host = WidgetHostNative::new();
        host.install_imported_state(editor);
        let ui = &mut host.editor_state_mut().editor_ui;
        ui.home.hide();
        ui.set_host_locale_override(Some(Locale::EnUs));
        ui.reduced_motion = true;
        ui.editor_menus.layer_png_copy_available = true;
        frame(&mut host, size, 4800, "json-before");
        assert!(!host.editor_state().editor_ui.missing_fonts_modal_open);
        let camera = host.editor_state().viewport;
        let caption = "Copy JSON frame";
        for (label, mode, id) in [
            ("Copy JSON rectangle", "pointer", "json-rect"),
            (caption, "enter", "json-frame"),
            (caption, "space", "json-frame"),
            (caption, "semantic", "json-frame"),
        ] {
            let start = tree(&mut host, size);
            let (row_id, row) = item(&start, Role::TreeItem, |name| name == label);
            let (_, y) = center(row);
            host.apply_cursor_move(199.0, y);
            assert!(host.apply_right_press(199.0, y, w, h));
            let selection = host.editor_state().selection.clone();
            assert_eq!(selection.set[0].as_str(), id);
            let (opener, target) = item(&tree(&mut host, size), Role::MenuItem, |name| {
                name == "Copy as"
            });
            if mode == "pointer" {
                click(&mut host, size, target);
            } else {
                assert!(host.apply_a11y_action(opener, false));
                key(&mut host, "ArrowDown");
                key(&mut host, "ArrowDown");
            }
            let choices = tree(&mut host, size);
            let (json_target, rect) = item(&choices, Role::MenuItem, |name| name == "Copy as JSON");
            let (_, html) = item(&choices, Role::MenuItem, |name| {
                name == "Copy as HTML + CSS"
            });
            let (_, png) = item(&choices, Role::MenuItem, |name| name == "Copy as PNG");
            let (_, svg) = item(&choices, Role::MenuItem, |name| name == "Copy as SVG");
            assert!(html.y0 < rect.y0 && rect.y0 < png.y0 && png.y0 < svg.y0);
            if mode == "pointer" {
                let (x, y) = center(rect);
                host.apply_cursor_move(x, y);
                frame(&mut host, size, 4800, "json-open");
                click(&mut host, size, rect);
            } else {
                assert_eq!(choices.focus.0, json_target);
                if mode == "semantic" {
                    host.editor_state_mut().editor_ui.export_dialog_open = true;
                    assert!(!host.apply_a11y_action(json_target, false));
                    assert!(host.pending_layer_text_copy().is_none());
                    host.editor_state_mut().editor_ui.export_dialog_open = false;
                    assert!(host.apply_a11y_action(json_target, false));
                } else {
                    key(&mut host, if mode == "enter" { "Enter" } else { " " });
                }
            }
            let payload = host.take_layer_text_copy().unwrap().1;
            let copy: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(copy["id"], id);
            if id == "json-rect" {
                assert_eq!(copy["x"], 38.0);
                assert_eq!(copy["y"], 52.0);
                assert!(copy.get("children").is_none());
            } else {
                assert_eq!(copy["x"], 69.0);
                assert_eq!(copy["y"], 87.0);
                assert_eq!(copy["clipContent"], true);
                assert_eq!(copy["children"].as_array().unwrap().len(), 2);
                assert_eq!(
                    copy["children"][0]["content"][0]["text"],
                    "Selected JSON R31"
                );
            }
            assert!(!payload.contains("RUNTIME_BOUND") && !payload.contains("R31_PASSWORD"));
            assert!(!payload.contains("OTHER_LAYER") && !payload.contains("PAGE_ONLY"));
            assert_eq!(host.editor_state().doc, doc);
            assert_eq!(host.editor_state().viewport, camera);
            assert_eq!(host.editor_state().selection, selection);
            assert!(!host.editor_state().history.can_undo() && !host.editor_state().is_dirty());
            assert_eq!(tree(&mut host, size).focus.0, row_id);
            if let Some(folder) = std::env::var_os("OPENPENCIL_R8_SKIA_DIR") {
                let file =
                    std::path::PathBuf::from(folder).join(format!("native-{w}-json-{mode}.json"));
                std::fs::write(file, payload).unwrap();
            }
        }
    }
}
