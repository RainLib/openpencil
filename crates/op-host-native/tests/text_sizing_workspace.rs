//! True Skia and WidgetHostNative presentation, pointer fields and history.
//! This intentionally does not drive a system window or a physical IME.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use accesskit::Role;
use op_editor_core::{EditorState, Locale, NodeId, PropertyFocus as F, ThemeMode};
use op_editor_ui::widgets::{host_canvas_geometry as geometry, PropertyPanel};
use op_editor_ui::{Point2D, Rect};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-text-sizing.op");
type Window = (f32, f32);

fn paint(host: &mut WidgetHostNative, size: Window, name: &str) {
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((size.0 * 2.0) as i32, (size.1 * 2.0) as i32))
            .unwrap();
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        size.0,
        size.1,
    );
    if let Some(dir) = std::env::var_os("OPENPENCIL_R21_SKIA_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = surface.image_snapshot();
        let png = image
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{}-{name}.png", size.0)), png.as_bytes()).unwrap();
    }
}

fn click(host: &mut WidgetHostNative, size: Window, at: Point2D) {
    host.apply_cursor_move(at.x, at.y);
    assert!(host.apply_press(at.x, at.y, size.0, size.1));
    host.apply_release_with_viewport(size.0, size.1);
}

fn focus_at(host: &mut WidgetHostNative, size: Window, rect: Rect, at: (f32, f32), f: Option<F>) {
    let at = rect.origin + Point2D::new(at.0, at.1);
    let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
    assert_eq!(panel.hit_test(rect, at), f);
    click(host, size, at);
    assert_eq!(host.editor_state().ui.property_focus, f);
}

fn replace(host: &mut WidgetHostNative, value: &str) {
    assert!(host.apply_select_all());
    if value.is_empty() {
        assert!(host.apply_backspace());
    }
    for c in value.chars() {
        assert!(host.apply_text(c), "trusted host input for {c:?}");
    }
}

fn text(host: &WidgetHostNative) -> Value {
    serde_json::to_value(
        op_editor_core::walkers::find_node(
            host.editor_state().active_children(),
            &NodeId::new("measure-text"),
        )
        .unwrap(),
    )
    .unwrap()
}

fn measured_height(host: &mut WidgetHostNative) -> f64 {
    f64::from(
        host.layout_scene()
            .active_page()
            .unwrap()
            .find("measure-text")
            .unwrap()
            .bounds
            .size
            .y,
    )
}

#[test]
fn auto_axes_resolve_real_skia_geometry_and_round_trip_through_host_history() {
    for size in [(1298.0, 1029.0), (820.0, 700.0)] {
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
        state.editor_ui.home.hide();
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        let ui = &mut host.editor_state_mut().editor_ui;
        ui.set_host_locale_override(Some(Locale::EnUs));
        ui.set_host_theme_override(Some(ThemeMode::Dark));
        host.set_now_ms(1000);
        paint(&mut host, size, "initial");
        host.apply_workspace_fit(size.0, size.1);
        let tree = host.accessibility_tree_update(size.0, size.1);
        let row = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::TreeItem && n.label() == Some("Text"))
            .unwrap()
            .1
            .bounds()
            .unwrap();
        click(
            &mut host,
            size,
            Point2D::new(
                ((row.x0 + row.x1) / 2.0) as f32,
                ((row.y0 + row.y1) / 2.0) as f32,
            ),
        );
        paint(&mut host, size, "auto");
        let rect = geometry::property_panel_rect(host.editor_state(), size.0, size.1);
        let mode = |i: f32| rect.origin + Point2D::new(16.0 + (i + 0.5) * 191.0 / 3.0, 394.0);
        let initial = text(&host);
        let initial_h = measured_height(&mut host);
        let depth = |host: &WidgetHostNative| host.editor_state().history.past.len();
        focus_at(&mut host, size, rect, (67.0, 326.0), None);
        focus_at(&mut host, size, rect, (160.0, 326.0), None);
        click(&mut host, size, mode(0.0));
        assert_eq!(depth(&host), 0);
        click(&mut host, size, mode(1.0));
        assert_eq!(depth(&host), 1);
        assert_eq!(text(&host)["textGrowth"], "fixed-width");
        assert!(!text(&host).as_object().unwrap().contains_key("height"));
        focus_at(&mut host, size, rect, (160.0, 326.0), None);
        focus_at(&mut host, size, rect, (67.0, 326.0), Some(F::SizeW));
        replace(&mut host, "72");
        assert!(host.apply_send());
        let before_fixed = text(&host);
        let wrap_h = measured_height(&mut host);
        assert!(
            wrap_h > initial_h,
            "newly automatic height follows actual wrapping"
        );
        paint(&mut host, size, "wrap");
        click(&mut host, size, mode(2.0));
        let frozen = text(&host);
        assert_eq!(frozen["textGrowth"], "fixed-width-height");
        assert_eq!(frozen["height"], wrap_h);
        focus_at(&mut host, size, rect, (160.0, 326.0), Some(F::SizeH));
        replace(&mut host, "64");
        assert!(host.apply_send());
        assert_eq!(text(&host)["height"], 64.0);
        paint(&mut host, size, "fixed-64");
        assert_eq!(depth(&host), 4);
        for expected in [frozen, before_fixed] {
            assert!(host.apply_undo());
            assert_eq!(text(&host), expected);
        }
        assert!(host.apply_undo());
        assert!(host.apply_undo());
        assert_eq!(text(&host), initial);
        assert_eq!(depth(&host), 0);

        let narrow_scroll = if size.0 < 1000.0 { 80.0 } else { 0.0 };
        let camera = host.editor_state().viewport;
        if narrow_scroll > 0.0 {
            assert!(host.apply_wheel(
                rect.origin.x + 110.0,
                rect.origin.y + 315.0,
                -narrow_scroll,
                size.0,
                size.1
            ));
        }
        assert_eq!(host.editor_state().viewport, camera);
        let line = (68.0, 699.0 - narrow_scroll);
        focus_at(&mut host, size, rect, line, Some(F::LineHeight));
        assert_eq!(host.editor_state().ui.property_input.text(), "Auto");
        assert!(host.apply_property_step(1.0));
        assert_eq!(host.editor_state().ui.property_input.text(), "Auto");
        replace(&mut host, "32px");
        assert!(host.apply_send());
        assert_eq!(text(&host)["lineHeight"], 2.0);
        assert_eq!(depth(&host), 1);
        let percent_state = text(&host);
        focus_at(&mut host, size, rect, line, Some(F::LineHeight));
        assert!(host.apply_property_step(1.0));
        assert_eq!(host.editor_state().ui.property_input.text(), "201%");
        assert_eq!(text(&host), percent_state);
        assert!(host.apply_send());
        assert_eq!(text(&host)["lineHeight"], 2.01);
        assert!(host.apply_undo());
        assert_eq!(text(&host), percent_state);
        focus_at(
            &mut host,
            size,
            rect,
            (157.0, 653.0 - narrow_scroll),
            Some(F::FontSize),
        );
        replace(&mut host, "24");
        assert!(host.apply_workspace_property_tab(false));
        assert_eq!(host.editor_state().ui.property_focus, Some(F::LineHeight));
        assert_eq!(host.editor_state().ui.property_input.text(), "200%");
        let anchor = host.ime_anchor_rect(size.0, size.1).unwrap();
        assert_eq!(anchor.origin.x, rect.origin.x + 40.0);
        assert_eq!(text(&host)["fontSize"], 24.0);
        paint(&mut host, size, "font-tab");
        replace(&mut host, "Auto");
        assert!(host.apply_escape());
        assert_eq!(host.editor_state().ui.property_focus, None);
        assert_eq!(text(&host)["lineHeight"], 2.0);
        assert!(host.apply_undo());
        assert_eq!(text(&host), percent_state);
        focus_at(&mut host, size, rect, line, Some(F::LineHeight));
        replace(&mut host, "");
        assert!(host.apply_send());
        assert!(!text(&host).as_object().unwrap().contains_key("lineHeight"));
        assert_eq!(depth(&host), 2);
        assert!(host.apply_undo());
        assert_eq!(text(&host), percent_state);
        assert!(host.apply_undo());
        assert_eq!(text(&host), initial);
        assert_eq!(depth(&host), 0);
        println!(
            "{}",
            json!({"size": [size.0,size.1], "dpr": 2,
            "resolvedHeight": [initial_h,wrap_h,64.0], "sizingUndo": [0,1,2,3,4,3,2,1,0],
            "lineHeight": [null,2,null,2,null], "typed": ["32px", "", "Auto (Esc)"],
            "lineArrow": {"before":2.0,"draft":"201%","onEnter":2.01,"afterOneUndo":2.0},
            "tab": ["FontSize", "LineHeight"], "anchor": [anchor.origin.x,anchor.origin.y], "scroll": narrow_scroll})
        );
    }
}
