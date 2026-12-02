//! R17 through the native widget host and real raster Skia, not an OS window.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::Role;
use op_editor_core::{EditorState, Locale, NodeId, PenNodeExt, PropertyFocus as F, ThemeMode};
use op_editor_ui::widgets::{editor_panel_chrome, host_canvas_geometry as geometry, PropertyPanel};
use op_editor_ui::Point2D;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-text-inspector.op");
type Size = (f32, f32);

fn frame(host: &mut WidgetHostNative, (w, h): Size, now: u64) -> skia_safe::Image {
    host.set_now_ms(now);
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
    surface.image_snapshot()
}

fn capture(host: &mut WidgetHostNative, size: Size, now: u64, name: &str) {
    let image = frame(host, size, now);
    if let Some(dir) = std::env::var_os("OPENPENCIL_R17_SKIA_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = image
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{}-{name}.png", size.0)), png.as_bytes()).unwrap();
    }
}

fn click(host: &mut WidgetHostNative, size: Size, now: u64, at: Point2D) {
    host.set_now_ms(now);
    host.apply_cursor_move(at.x, at.y);
    assert!(host.apply_press(at.x, at.y, size.0, size.1));
    host.apply_release_with_viewport(size.0, size.1);
}

fn layer(host: &mut WidgetHostNative, size: Size, name: &str, now: u64) {
    let tree = host.accessibility_tree_update(size.0, size.1);
    let rect = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::TreeItem && n.label() == Some(name))
        .and_then(|(_, n)| n.bounds())
        .unwrap();
    click(
        host,
        size,
        now,
        Point2D::new(
            ((rect.x0 + rect.x1) / 2.0) as f32,
            ((rect.y0 + rect.y1) / 2.0) as f32,
        ),
    );
}

fn input(host: &mut WidgetHostNative, size: Size, now: u64, y: f32, x: f32, field: F, draft: &str) {
    let rect = geometry::property_panel_rect(host.editor_state(), size.0, size.1);
    let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
    let at = rect.origin + Point2D::new(x, y);
    assert_eq!(panel.hit_test(rect, at), Some(field));
    click(host, size, now, at);
    assert_eq!(host.editor_state().ui.property_focus, Some(field));
    assert!(host.apply_select_all());
    for ch in draft.chars() {
        assert!(host.apply_text(ch));
    }
}

fn node(host: &WidgetHostNative, id: &str) -> Value {
    let node =
        op_editor_core::walkers::find_node(host.editor_state().active_children(), &NodeId::new(id))
            .unwrap();
    serde_json::to_value(node).unwrap()
}

#[test]
fn text_and_batch_use_painted_siblings_focus_scroll_and_one_undo_per_edit() {
    for size in [(1298.0, 1029.0), (820.0, 700.0)] {
        let doc = jian_ops_schema::load_str(FIXTURE).unwrap().value;
        let mut state = EditorState::from_document(doc);
        state.editor_ui.home.hide();
        state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
        state
            .editor_ui
            .set_host_theme_override(Some(ThemeMode::Dark));
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        frame(&mut host, size, 1000);
        host.apply_workspace_fit(size.0, size.1);
        layer(&mut host, size, "Text", 1500);
        capture(&mut host, size, 1520, "text");
        let camera = host.editor_state().viewport;
        let open_zoom = geometry::status_bar_rect(host.editor_state(), size.0, size.1).unwrap();
        for now in [1900, 2350] {
            let button =
                editor_panel_chrome::inspector_button_at(host.editor_state(), size.0, size.1)
                    .unwrap();
            click(&mut host, size, now, button.origin + button.size * 0.5);
            assert_eq!(host.editor_state().selection.anchor.as_str(), "studio-text");
            assert_eq!(host.editor_state().viewport, camera);
            if now == 1900 {
                let closed =
                    geometry::status_bar_rect(host.editor_state(), size.0, size.1).unwrap();
                assert_eq!(closed.origin.x - open_zoom.origin.x, 229.0);
            }
            frame(&mut host, size, now + 20);
        }

        host.set_modifier_shift(true);
        layer(&mut host, size, "Rectangle", 2800);
        host.set_modifier_shift(false);
        capture(&mut host, size, 2820, "mixed");
        let counts = |h: &WidgetHostNative| h.editor_state().history.past.len();
        assert_eq!(counts(&host), 0);
        let other = node(&host, "studio-third");
        input(&mut host, size, 3350, 164.0, 68.0, F::PositionX, "111");
        assert!(host.apply_send());
        assert_eq!(node(&host, "studio-text")["x"], 111.0);
        assert_eq!(node(&host, "studio-rect")["x"], 111.0);
        assert_eq!(counts(&host), 1);
        assert!(host.apply_undo());
        assert_eq!(node(&host, "studio-text")["x"], 68.0);
        assert_eq!(node(&host, "studio-rect")["x"], 287.0);
        assert_eq!(node(&host, "studio-third"), other);
        assert_eq!(counts(&host), 0);

        layer(&mut host, size, "Text", 3800);
        host.set_modifier_shift(true);
        layer(&mut host, size, "Third layer", 4100);
        host.set_modifier_shift(false);
        capture(&mut host, size, 4150, "range");
        let selection: Vec<_> = host
            .editor_state()
            .selection
            .set
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect();
        assert_eq!(selection, ["studio-text", "studio-rect", "studio-third"]);
        assert!(host
            .accessibility_tree_update(size.0, size.1)
            .nodes
            .iter()
            .any(|(id, n)| id.0 == 2000 && n.label() == Some("3 items")));

        layer(&mut host, size, "Text", 4520);
        let rect = geometry::property_panel_rect(host.editor_state(), size.0, size.1);
        let scroll = if size.0 < 1000.0 { 80.0 } else { 0.0 };
        if scroll > 0.0 {
            assert!(host.apply_wheel(
                rect.origin.x + 110.0,
                rect.origin.y + 315.0,
                -scroll,
                size.0,
                size.1
            ));
        }
        assert_eq!(host.editor_state().viewport, camera);
        input(
            &mut host,
            size,
            4910,
            653.0 - scroll,
            159.0,
            F::FontSize,
            "24",
        );
        let font_anchor = host.ime_anchor_rect(size.0, size.1).unwrap();
        assert!(host.apply_workspace_property_tab(false));
        assert_eq!(host.editor_state().ui.property_focus, Some(F::LineHeight));
        let line_anchor = host.ime_anchor_rect(size.0, size.1).unwrap();
        assert_eq!(font_anchor.origin.x - line_anchor.origin.x, 98.5);
        assert_eq!(line_anchor.origin.y - font_anchor.origin.y, 46.0);
        assert_eq!(node(&host, "studio-text")["fontSize"], 24.0);
        capture(&mut host, size, 4930, "typography-tab");
        assert!(host.apply_escape());
        assert_eq!(host.editor_state().ui.property_focus, None);
        assert_eq!(counts(&host), 1);
        assert!(host.apply_undo());
        assert_eq!(node(&host, "studio-text")["fontSize"], 16.0);
        assert_eq!(counts(&host), 0);
        assert_eq!(
            host.editor_state().selected_node().unwrap().id_str(),
            "studio-text"
        );
        println!(
            "{}",
            json!({"viewport": [size.0, size.1], "dpr": 2,
            "range": selection, "batchX": [[68, 287], [111, 111], [68, 287]],
            "paneScroll": scroll, "zoomAfterDisclosureAndScroll": camera.zoom, "zoomDisplacement": 229,
            "hostFocus": ["FontSize", "LineHeight", null], "fontSize": [16, 24, 16],
            "hostAnchors": [[font_anchor.origin.x, font_anchor.origin.y], [line_anchor.origin.x, line_anchor.origin.y]],
            "undoDepthPerEdit": [0, 1, 0], "unselectedId": "studio-third"})
        );
    }
}
