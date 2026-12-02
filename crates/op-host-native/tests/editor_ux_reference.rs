//! Replay the shared professional-editor interactions through the native
//! widget host and capture its Skia output at the public reference scale.
//! This does not claim winit/OS pointer delivery.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{
    scene_template_catalog::TemplateScene, toolbar_state::EditorNavigationView as View,
    EditorState, Locale, NodeId,
};
use op_editor_ui::widgets::{
    editor_navigation::ZOOM_MENU_ID, editor_navigation_host::NavigationHost, editor_panel_chrome,
    editor_workspace, host_canvas_geometry as geometry, slides_panel_flow, LayerPanel,
    LayerPanelHit, Toolbar,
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
    shot_at(host, W, H, name);
}

fn shot_at(host: &mut WidgetHostNative, w: f32, h: f32, name: &str) {
    let mut native = NativeBackend::with_dpi(DPR);
    let mut surface =
        skia_safe::surfaces::raster_n32_premul(((w * DPR) as i32, (h * DPR) as i32)).unwrap();
    surface.canvas().scale((DPR, DPR));
    host.paint(
        &mut NativeFrameBackend::new(&mut native, surface.canvas()),
        w,
        h,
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

#[test]
fn workspace_motion_locks_skia_rail_paint_to_pointer_and_accessibility_geometry() {
    for (w, h) in [(W, H), (820.0, 760.0)] {
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(PROVIDED).unwrap().value);
        state.editor_ui.home.hide();
        state.editor_ui.scenario = Some(TemplateScene::Slides);
        state.viewport.pan(330.0, 230.0);
        let child = NodeId::new("square-card");
        let mut host = WidgetHostNative::new();
        host.install_imported_state(state);
        host.set_now_ms(1000);
        shot_at(&mut host, w, h, &format!("{w}-open"));
        let state = host.editor_state();
        let side = geometry::layer_panel_rect_at(state, w, h);
        let tree = slides_panel_flow::layers_content_rect(state, side);
        let panel = LayerPanel::from_editor(state);
        let row = (tree.origin.y as u32..(tree.origin.y + 350.0) as u32)
            .map(|y| Point2D::new(tree.origin.x + 90.0, y as f32 + 0.5))
            .find(|&p| panel.hit_test(tree, p) == Some(LayerPanelHit::Layer(child.clone())))
            .unwrap();
        host.apply_cursor_move(row.x, row.y);
        host.apply_press(row.x, row.y, w, h);
        host.apply_release();
        assert_eq!(host.editor_state().selection.anchor, child);
        shot_at(&mut host, w, h, &format!("{w}-selected"));

        let viewport = host.editor_state().viewport;
        let mut prior_x = f32::INFINITY;
        assert!(host.apply_a11y_action(3010, true));
        assert!(host.apply_a11y_action(3010, false));
        for time in [1010, 1047, 1085, 1122, 1160] {
            host.set_now_ms(time);
            shot_at(&mut host, w, h, &format!("{w}-close-{time}"));
            let state = host.editor_state();
            let track = geometry::toolbar_rect_for(state, w, h);
            let control = Toolbar::for_editor(state).sidebar_button_rect(track);
            assert!(control.origin.x < prior_x);
            prior_x = control.origin.x;
            assert_eq!(state.viewport, viewport);
            assert_eq!(state.selection.anchor, child);
            let tree = host.accessibility_tree_update(w, h);
            let (_, node) = tree.nodes.iter().find(|(id, _)| id.0 == 3010).unwrap();
            assert_eq!(tree.focus.0, 3010);
            assert_eq!(node.bounds().unwrap().x0, f64::from(control.origin.x));
        }
        assert_eq!(prior_x, 12.0);
        assert_eq!(editor_workspace::sidebar_fraction(host.editor_state()), 0.0);

        let state = host.editor_state();
        let track = geometry::toolbar_rect_for(state, w, h);
        let control = Toolbar::for_editor(state).sidebar_button_rect(track);
        let p = control.origin + control.size / 2.0;
        host.apply_cursor_move(p.x, p.y);
        host.apply_press(p.x, p.y, w, h);
        host.apply_release();
        assert!(host.editor_state().editor_ui.sidebar_open);
        host.editor_state_mut().editor_ui.reduced_motion = true;
        host.set_now_ms(1161);
        shot_at(&mut host, w, h, &format!("{w}-reduced"));
        assert_eq!(editor_workspace::sidebar_fraction(host.editor_state()), 1.0);
        assert!(!host.text_input_focus_active());
        assert_eq!(host.editor_state().selection.anchor, child);
    }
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
    state.viewport.pan(330.0, 230.0);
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
        let rect = editor_panel_chrome::inspector_button_at(host.editor_state(), W, H).unwrap();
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
    host.set_now_ms(1160);
    shot(&mut host, "zoom-settled");
    let zoom_before = host.editor_state().viewport;
    // R10 puts Zoom In/Out, Fit and Selection before the presets.
    for _ in 0..5 {
        assert_eq!(
            host.apply_editor_navigation_key("ArrowDown", "", None, PLAIN, false),
            Some(true)
        );
    }
    let tree = host.accessibility_tree_update(W, H);
    let (_, menu) = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == ZOOM_MENU_ID)
        .unwrap();
    let active = menu
        .active_descendant()
        .expect("keyboard-highlighted Zoom row");
    let (_, preset) = tree.nodes.iter().find(|(id, _)| *id == active).unwrap();
    let locale = host.editor_state().editor_ui.effective_locale();
    assert_eq!(
        preset.label(),
        Some(op_i18n::translate(locale, "editorRail.zoom50"))
    );
    assert_eq!(host.editor_state().viewport, zoom_before);
    assert_eq!(
        host.apply_editor_navigation_key("Enter", "", None, PLAIN, false),
        Some(true)
    );
    assert_eq!(host.editor_state().viewport.zoom, 0.5);
    host.set_now_ms(1320);
    shot(&mut host, "zoom-committed");

    let page_point = |host: &WidgetHostNative, index| {
        let rail = geometry::layer_panel_rect_at(host.editor_state(), W, H);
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

const R5_FIXTURE: &str = include_str!("fixtures/r5-inspector.op");

fn r5_host(source: &str) -> WidgetHostNative {
    let doc = jian_ops_schema::load_str(source).unwrap().value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.locale = Locale::EnUs;
    state.editor_ui.theme_mode = op_editor_core::ThemeMode::Dark;
    state.viewport.pan(675.0, 514.0);
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.set_now_ms(1000);
    host
}

#[test]
fn workspace_inspector_replays_native_focus_scroll_and_history() {
    use op_editor_core::{PenNodeExt, PropertyFocus};
    use op_editor_ui::widgets::PropertyPanel;

    let mut host = r5_host(R5_FIXTURE);
    shot(&mut host, "r5-start");
    let child = NodeId::new("rectangle");
    host.set_modifier_direct_select(true);
    click(&mut host, Point2D::new(606.0, 385.0));
    host.set_modifier_direct_select(false);
    assert_eq!(host.editor_state().selection.anchor, child);
    let panel_rect = geometry::property_panel_rect(host.editor_state(), W, H);
    assert_eq!(
        (panel_rect.origin.x, panel_rect.origin.y, panel_rect.size.x),
        (1069.0, 52.0, 221.0)
    );
    let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
    assert_eq!(panel_rect.size.y, panel.content_height(panel_rect));
    shot(&mut host, "r5-rectangle-1298");

    let camera = host.editor_state().viewport;
    let zoom = geometry::status_bar_rect(host.editor_state(), W, H).unwrap();
    let close = editor_panel_chrome::inspector_button_at(host.editor_state(), W, H).unwrap();
    click(&mut host, close.origin + close.size * 0.5);
    assert!(!host.editor_state().property_panel_visible());
    let closed = geometry::status_bar_rect(host.editor_state(), W, H).unwrap();
    assert_eq!(closed.origin.x - zoom.origin.x, 229.0);
    shot(&mut host, "r5-hidden-1298");
    let open = editor_panel_chrome::inspector_button_at(host.editor_state(), W, H).unwrap();
    click(&mut host, open.origin + open.size * 0.5);
    assert_eq!(host.editor_state().selection.anchor, child);
    assert_eq!(host.editor_state().viewport, camera);

    click(&mut host, Point2D::new(1124.0, 289.0));
    assert_eq!(
        host.editor_state().ui.property_focus,
        Some(PropertyFocus::PositionX)
    );
    assert!(host.apply_select_all());
    assert!(host.apply_text('7'));
    assert!(host.apply_text('2'));
    shot(&mut host, "r5-position-input");
    assert!(host.apply_workspace_property_tab(false));
    assert_eq!(
        host.editor_state().ui.property_focus,
        Some(PropertyFocus::PositionY)
    );
    assert_eq!(
        host.editor_state().selected_node().unwrap().base().x,
        Some(72.0)
    );
    assert!(host.apply_escape());
    assert!(host.apply_undo());
    assert_eq!(
        host.editor_state().selected_node().unwrap().base().x,
        Some(58.0)
    );

    click(&mut host, Point2D::new(1263.0, 632.0));
    assert!(
        op_editor_core::fills::node_stroke_width(host.editor_state().selected_node().unwrap())
            .is_some()
    );
    assert!(host.apply_undo());
    assert!(
        op_editor_core::fills::node_stroke_width(host.editor_state().selected_node().unwrap())
            .is_none()
    );

    let (w, h) = (820.0, 700.0);
    shot_at(&mut host, w, h, "r5-rectangle-820");
    let panel = geometry::property_panel_rect(host.editor_state(), w, h);
    assert_eq!(panel.size.y, 640.0);
    let camera = host.editor_state().viewport;
    assert!(host.apply_wheel(727.0, 574.0, -640.0, w, h));
    assert!(host.editor_state().editor_ui.property_panel_scroll.offset > 0.0);
    assert_eq!(host.editor_state().viewport, camera);
    shot_at(&mut host, w, h, "r5-rectangle-820-scrolled");

    host.editor_state_mut()
        .set_single_selection(NodeId::new("frame"));
    host.editor_state_mut()
        .editor_ui
        .property_panel_scroll
        .offset = 0.0;
    shot(&mut host, "r5-frame-1298");
}

#[test]
fn native_shader_texture_edit_uses_skia_validation_and_host_keys() {
    use jian_ops_schema::style::{PenFill, ShaderTexture, ShaderUniformValue};
    use op_editor_core::PropertyFocus as F;
    use op_editor_ui::widgets::{PropertyPanel, PropertyPanelAction};

    let mut host = r5_host(R5_FIXTURE);
    host.editor_state_mut()
        .set_single_selection(NodeId::new("rectangle"));
    shot(&mut host, "r5-shader-start");
    click(&mut host, Point2D::new(1240.0, 584.0)); // Fill details
    let click_action = |host: &mut WidgetHostNative, wanted| {
        let r = geometry::property_panel_rect(host.editor_state(), W, H);
        let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
        let p = (0..r.size.y as u32)
            .step_by(4)
            .flat_map(|dy| {
                (0..r.size.x as u32)
                    .step_by(4)
                    .map(move |dx| r.origin + Point2D::new(dx as f32 + 0.5, dy as f32 + 0.5))
            })
            .find(|p| panel.hit_test_action(r, *p).as_ref() == Some(&wanted))
            .unwrap_or_else(|| panic!("action not visible: {wanted:?}"));
        click(host, p);
    };
    click_action(&mut host, PropertyPanelAction::ToggleFillTypePicker(0));
    click_action(&mut host, PropertyPanelAction::OpenShaderSourcePicker(0));
    click_action(
        &mut host,
        PropertyPanelAction::SetShaderSource {
            index: 0,
            source: op_editor_ui::widgets::property_panel_shader_model::ShaderSourceChoice::Custom,
        },
    );
    let select_field = |host: &mut WidgetHostNative, focus| {
        let r = geometry::property_panel_rect(host.editor_state(), W, H);
        let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
        let x = r.origin.x + 40.0;
        let p = (r.origin.y as i32..(r.origin.y + r.size.y) as i32)
            .map(|y| Point2D::new(x, y as f32 + 0.5))
            .find(|p| panel.hit_test(r, *p) == Some(focus))
            .unwrap_or_else(|| panic!("focus not visible: {focus:?}"));
        click(host, p + Point2D::new(0.0, 8.0));
        assert_eq!(host.editor_state().ui.property_focus, Some(focus));
        assert!(host.apply_select_all());
    };
    let get_shader = |host: &WidgetHostNative| {
        let node = host.editor_state().selected_node().unwrap();
        let PenFill::Shader(body) = &op_editor_core::fills::node_fills(node).unwrap()[0] else {
            panic!("missing Shader Fill");
        };
        body.clone()
    };
    select_field(&mut host, F::ShaderSource(0));
    let program = "uniform shader tex; half4 main(float2 p) { return tex.eval(p); }";
    assert!(host.apply_input_paste(program));
    assert!(host.apply_send());
    assert_eq!(get_shader(&host).sksl.as_deref(), Some(program));

    select_field(&mut host, F::ShaderUniform(0, 0));
    assert!(host.apply_input_paste("Image: ./素材/纹理.png"));
    assert!(host.apply_send());
    let accepted = get_shader(&host);
    assert_eq!(
        accepted.uniforms.as_ref().unwrap()["tex"],
        ShaderUniformValue::Texture(ShaderTexture::Image {
            url: "./素材/纹理.png".into()
        })
    );
    assert!(host.apply_undo());
    assert!(!get_shader(&host)
        .uniforms
        .as_ref()
        .is_some_and(|u| u.contains_key("tex")));
    assert!(host.apply_redo());
    assert_eq!(get_shader(&host), accepted);
    shot(&mut host, "r5-shader-texture");

    select_field(&mut host, F::ShaderSource(0));
    assert!(host.apply_input_paste("half4 main(float2 p) { return missing; }"));
    assert!(host.apply_send());
    assert_eq!(get_shader(&host), accepted);
    assert!(host
        .editor_state()
        .editor_ui
        .shader_fill_notice
        .as_ref()
        .unwrap()
        .message
        .contains("missing"));
    assert!(host.apply_wheel(1174.0, 690.0, -260.0, W, H));
    shot(&mut host, "r5-shader-diagnostic");

    let saved = serde_json::to_string_pretty(&host.editor_state().doc).unwrap();
    let mut reopened = r5_host(&saved);
    reopened
        .editor_state_mut()
        .set_single_selection(NodeId::new("rectangle"));
    assert_eq!(get_shader(&reopened), accepted);
    shot(&mut reopened, "r5-shader-reopened");
    if let Some(dir) = std::env::var_os("OPENPENCIL_UX_EVIDENCE_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("native-r5-reopened.op"),
            saved,
        )
        .unwrap();
    }
}
