//! Replay the shared professional-editor interactions through the native
//! widget host and capture its Skia output at the public reference scale.
//! This does not claim winit/OS pointer delivery.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{
    scene_template_catalog::TemplateScene, toolbar_state::EditorNavigationView as View,
    EditorState, Locale, NodeId,
};
use op_editor_ui::widgets::{
    editor_navigation_host::NavigationHost, editor_panel_chrome, host_canvas_geometry as geometry,
    slides_panel_flow, LayerPanel, LayerPanelHit,
};
use op_editor_ui::Point2D;
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};

const W: f32 = 1298.0;
const H: f32 = 1029.0;
const DPR: f32 = 2.0;
const PROVIDED: &str = include_str!("../../../docs/testing/fixtures/editor-ux-pair.op");
const PLAIN: (bool, bool, bool) = (false, false, false);
const COMMAND: (bool, bool, bool) = (true, false, false);

fn shot(host: &mut WidgetHostNative, name: &str) {
    let mut native = NativeBackend::with_dpi(DPR);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((W * DPR) as i32, (H * DPR) as i32)).unwrap();
    surface.canvas().scale((DPR, DPR));
    host.paint(
        &mut NativeFrameBackend::new(&mut native, surface.canvas()),
        W,
        H,
    );
    let Some(dir) = std::env::var_os("OPENPENCIL_UX_EVIDENCE_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let png = surface
        .image_snapshot()
        .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
        .unwrap();
    std::fs::write(dir.join(format!("native-{name}.png")), png.as_bytes()).unwrap();
}

fn click(host: &mut WidgetHostNative, point: Point2D) {
    host.apply_cursor_move(point.x, point.y);
    host.apply_press(point.x, point.y, W, H);
    host.apply_release();
}

#[test]
fn editor_sample_preserves_selection_and_document_across_chrome_and_presentation() {
    let doc = jian_ops_schema::load_str(PROVIDED).unwrap().value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.locale = Locale::EnUs;
    state.editor_ui.scenario = Some(TemplateScene::Slides);
    state
        .viewport
        .pan(90.0, 230.0 - op_editor_ui::widgets::TOP_BAR_HEIGHT);
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.set_now_ms(1000);
    let doc_before = host.editor_state().doc.clone();
    shot(&mut host, "layers");

    let child = NodeId::new("square-card");
    host.set_modifier_direct_select(true);
    click(&mut host, Point2D::new(500.0, 360.0));
    host.set_modifier_direct_select(false);
    assert_eq!(host.editor_state().selection.anchor, child);
    assert!(host.editor_state().property_panel_visible());
    shot(&mut host, "selected");

    let toggle_center = |host: &WidgetHostNative| {
        let rect = editor_panel_chrome::inspector_button(host.editor_state(), W).unwrap();
        rect.origin + rect.size / 2.0
    };
    let close = toggle_center(&host);
    click(&mut host, close);
    assert!(!host.editor_state().property_panel_visible());
    assert_eq!(host.editor_state().selection.anchor, child);
    shot(&mut host, "inspector-collapsed");
    let reopen = toggle_center(&host);
    click(&mut host, reopen);
    assert!(host.editor_state().property_panel_visible());

    assert!(host.apply_right_press(500.0, 360.0, W, H));
    assert!(host.editor_state().editor_ui.layer_context_menu.is_some());
    shot(&mut host, "context");
    assert!(host.apply_escape());
    assert_eq!(host.editor_state().selection.anchor, child);

    assert_eq!(
        host.apply_editor_navigation_key("f", "", None, COMMAND, false),
        Some(true)
    );
    assert!(!host.editor_state().property_panel_visible());
    assert!(host.apply_input_paste("square-card"));
    shot(&mut host, "find");
    assert_eq!(
        host.apply_editor_navigation_key("Enter", "", None, PLAIN, false),
        Some(true)
    );
    assert_eq!(host.editor_state().selection.anchor, child);
    assert!(host.editor_state().property_panel_visible());
    assert!(!host.text_input_focus_active());

    let mut pan = host.editor_state().viewport;
    host.set_space_pan(true);
    host.apply_press(750.0, 575.0, W, H);
    host.apply_cursor_move(805.0, 595.0);
    host.apply_release();
    host.set_space_pan(false);
    pan.pan(55.0, 20.0);
    assert_eq!(host.editor_state().viewport, pan);

    let zoom = geometry::status_bar_rect(host.editor_state(), W, H).unwrap();
    click(
        &mut host,
        Point2D::new(zoom.origin.x + zoom.size.x - 54.0, zoom.origin.y + 14.0),
    );
    assert_eq!(
        host.editor_state().editor_ui.editor_navigation.view,
        Some(View::Zoom)
    );
    shot(&mut host, "zoom");
    host.apply_editor_navigation_key("ArrowDown", "", None, PLAIN, false);
    host.apply_editor_navigation_key("Enter", "", None, PLAIN, false);
    assert_eq!(host.editor_state().viewport.zoom, 0.5);

    let page_point = |host: &WidgetHostNative, index| {
        let rail = geometry::layer_panel_rect(host.editor_state(), H);
        let tree = slides_panel_flow::layers_content_rect(host.editor_state(), rail);
        let panel = LayerPanel::from_editor(host.editor_state());
        (tree.origin.y as u32..tree.origin.y as u32 + 180)
            .map(|y| Point2D::new(tree.origin.x + 70.0, y as f32 + 0.5))
            .find(|&point| panel.hit_test(tree, point) == Some(LayerPanelHit::Page(index)))
            .unwrap()
    };
    let empty = page_point(&host, 1);
    click(&mut host, empty);
    assert_eq!(host.editor_state().ui.active_page_index, 1);
    assert!(host.editor_state().active_children().is_empty());
    shot(&mut host, "empty");
    let sample = page_point(&host, 0);
    click(&mut host, sample);
    assert_eq!(host.editor_state().ui.active_page_index, 0);

    let (_, _, cw, ch) = geometry::canvas_region(host.editor_state(), W, H);
    assert!(host.enter_preview((cw, ch)));
    assert!(host.preview_slideshow_active());
    shot(&mut host, "presentation-1");
    assert!(host.preview_slideshow_step(1));
    assert_eq!(
        host.editor_state()
            .preview_slideshow()
            .unwrap()
            .current_board(),
        Some("board-2")
    );
    shot(&mut host, "presentation-2");
    assert!(host.apply_escape());
    assert!(!host.preview_slideshow_active());
    assert_eq!(host.editor_state().doc, doc_before);
}
