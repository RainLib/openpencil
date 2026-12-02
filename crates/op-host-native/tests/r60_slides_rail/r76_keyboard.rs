use super::*;
use serde_json::{json, Value};

const PORTRAIT: &str = include_str!("../../../../docs/testing/r69-slides-framing/portrait.op");
const LONG: &str = include_str!("../../../../docs/testing/r76-slides-keyboard/long.op");

fn observed(host: &mut WidgetHostNative, view: (f32, f32)) -> Value {
    let tree = tree(host, view);
    let editor = host.editor_state();
    let viewport = editor.viewport;
    let offsets = editor.editor_ui.slides_panel.scroll.offset;
    let visible = tree
        .nodes
        .iter()
        .filter_map(|(_, n)| (n.role() == Role::TreeItem).then(|| n.label()).flatten());
    json!({
        "focus": active(&tree), "selected": editor.selection.anchor.as_str(), "visible": visible.collect::<Vec<_>>(),
        "pan": [viewport.pan_x, viewport.pan_y], "zoom": viewport.zoom, "scroll": offsets,
        "revision": editor.document_revision(), "undo": editor.history.past.len(),
        "clickCamera": editor.editor_ui.slide_camera.is_some(),
    })
}

fn selected_and_focused(host: &mut WidgetHostNative, view: (f32, f32), label: &str, id: &str) {
    assert_eq!(active(&tree(host, view)), Some(label));
    let state = host.editor_state();
    assert_eq!(state.selection.set.as_slice(), &[DocId::new(id)]);
    assert!(state.editor_ui.slides_panel.focus_visible);
    assert!(
        state.editor_ui.slide_camera.is_none(),
        "only pointer selection owns R73's tween"
    );
}

fn assert_zoom(host: &WidgetHostNative, width: f32, height: f32, reserved: bool, size: (f32, f32)) {
    let right = width - if reserved { 229.0 } else { 0.0 };
    let expected = ((right - 438.0 - 80.0) / size.0).min((height - 196.0) / size.1);
    assert!(
        (host.editor_state().viewport.zoom - expected).abs() < 0.001,
        "pre-key work area"
    );
}

#[test]
fn plain_arrows_select_by_authored_order_with_editable_focus_and_no_history() {
    for view in VIEWS.into_iter().chain([(1044.0, 765.0)]) {
        let portrait = view.0 == 1044.0;
        let mut host = if portrait {
            host_from_sample(PORTRAIT)
        } else {
            new_host(false)
        };
        host.editor_state_mut().clear_selection();
        paint(&mut host, view, "");
        let doc = host.editor_state().doc.clone();
        let revision = host.editor_state().document_revision();

        // A genuine semantic focus transfer can come after the top trigger.
        // Even if that trigger was focused earlier, it does not take focus back.
        let at = tree(&mut host, view);
        assert!(host.apply_a11y_action(named(&at, "Goodies").0 .0, true));
        assert!(host.apply_a11y_action(named(&at, "R48 C").0 .0, true));
        assert_eq!(active(&tree(&mut host, view)), Some("R48 C"));
        assert!(host.editor_state().selection.is_empty());
        let before = observed(&mut host, view);
        assert!(host.apply_slides_key("ArrowDown", false));
        selected_and_focused(&mut host, view, "R48 A", "r48-a");
        assert_zoom(&host, view.0, view.1, false, (630.0, 420.0));
        let first_selection = observed(&mut host, view);
        assert!(host.apply_slides_key("ArrowLeft", false));
        selected_and_focused(&mut host, view, "R48 B", "r48-b");
        assert!(host.apply_slides_key("ArrowRight", false));
        selected_and_focused(&mut host, view, "R48 A", "r48-a");
        assert_zoom(&host, view.0, view.1, true, (630.0, 420.0));

        // Shift and the semantic focus cursor still have independent roles.
        assert!(host.apply_slides_key("End", false));
        assert_eq!(active(&tree(&mut host, view)), Some("R48 B"));
        assert!(host.apply_slides_key("Enter", false));
        assert_eq!(host.editor_state().selection.anchor.as_str(), "r48-a");
        assert!(host.apply_slides_key("ArrowDown", false));
        selected_and_focused(&mut host, view, "R48 C", "r48-c");
        let board_h = if portrait { 1400.0 } else { 260.0 };
        assert_zoom(&host, view.0, view.1, true, (500.0, board_h));
        let p = host.editor_state().viewport;
        let center = Point2D::new(
            p.pan_x + 320.0 * p.zoom,
            p.pan_y + (995.0 + board_h * 0.5) * p.zoom,
        );
        let mut frame = paint(&mut host, view, "r76-keys-c");
        assert_eq!(pixel(&mut frame, center.x, center.y), [112, 169, 248]);
        let related = observed(&mut host, view);
        assert!(host.apply_slides_key("ArrowUp", true));
        assert_eq!(host.editor_state().selection.anchor.as_str(), "r48-c");
        assert_eq!(host.editor_state().viewport, p);
        assert!(host.apply_slides_key("Tab", false));
        assert_eq!(active(&tree(&mut host, view)), Some("Present"));
        assert!(host.apply_slides_key("Tab", false));
        assert!(host.apply_slides_key("Enter", false));
        assert!(host.apply_slides_key("ArrowDown", false));
        assert_eq!(
            active(&tree(&mut host, view)),
            Some("Export selected slides (1)")
        );
        assert!(host.apply_slides_key("Escape", false));
        assert_eq!(host.editor_state().viewport, p);
        assert_eq!(host.editor_state().doc, doc);
        assert_eq!(host.editor_state().document_revision(), revision);
        assert!(host.editor_state().history.past.is_empty());
        eprintln!(
            "R76 Skia {view:?}: {}",
            json!({"relativeFocus":before,"firstSelection":first_selection,"selectedC":related})
        );
    }
}

#[test]
fn native_arrows_reveal_the_next_row_across_a_long_rail_and_wrap() {
    let view = VIEWS[1];
    let mut host = host_from_sample(LONG);
    paint(&mut host, view, "");
    let a = center(named(&tree(&mut host, view), "R48 A").1);
    pointer(&mut host, view, a);
    let doc = host.editor_state().doc.clone();
    for _ in 0..10 {
        assert!(host.apply_slides_key("ArrowDown", false));
    }
    selected_and_focused(&mut host, view, "R48 K", "r76-k");
    let bottom = observed(&mut host, view);
    assert!(bottom["scroll"].as_f64().unwrap() > 500.0);
    paint(&mut host, view, "r76-last-row");
    assert!(host.apply_slides_key("ArrowDown", false));
    selected_and_focused(&mut host, view, "R48 A", "r48-a");
    let top = observed(&mut host, view);
    let first = named(&tree(&mut host, view), "R48 A").1;
    assert_eq!(first.y1 - first.y0, 160.0, "first card is fully revealed");
    assert!(top["scroll"].as_f64().unwrap() < bottom["scroll"].as_f64().unwrap());
    assert!(host.apply_slides_key("ArrowUp", false));
    selected_and_focused(&mut host, view, "R48 K", "r76-k");
    assert_eq!(host.editor_state().doc, doc);
    assert!(host.editor_state().history.past.is_empty());
    eprintln!(
        "R76 Skia long rail: {}",
        json!({"bottom":bottom,"wrap":top})
    );
}

#[test]
fn a_row_arrow_can_take_over_its_click_camera_but_not_the_name_or_layers() {
    let view = VIEWS[0];
    let mut host = new_host(false);
    host.editor_state_mut().editor_ui.reduced_motion = false;
    paint(&mut host, view, "");
    let doc = host.editor_state().doc.clone();
    let c = center(named(&tree(&mut host, view), "R48 C").1);
    pointer(&mut host, view, c);
    assert!(host.editor_state().editor_ui.slide_camera.is_some());
    let prior = host.editor_state().viewport;
    let mut surface =
        surfaces::raster_n32_premul(((view.0 * 2.0) as i32, (view.1 * 2.0) as i32)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    let mut backend = NativeBackend::with_dpi(2.0);
    for now in [7010, 7090] {
        host.set_now_ms(now);
        host.paint(
            &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
            view.0,
            view.1,
        );
    }
    assert_ne!(host.editor_state().viewport, prior);
    assert!(host.editor_state().editor_ui.slide_camera.is_some());
    assert!(host.apply_slides_key("ArrowUp", false));
    selected_and_focused(&mut host, view, "R48 A", "r48-a");
    let a = host.editor_state().viewport;
    paint(&mut host, view, "");
    assert_eq!(host.editor_state().viewport, a);

    let panel = tree(&mut host, view);
    let inspector = panel
        .nodes
        .iter()
        .find(|(id, _)| id.0 == 2000)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    let at = Point2D::new(inspector.x0 as f32 + 74.0, inspector.y0 as f32 + 20.0);
    assert!(host.apply_press(at.x, at.y, view.0, view.1));
    host.apply_release_with_viewport(view.0, view.1);
    assert!(host.input_active_pub());
    assert!(!host.apply_slides_key("ArrowDown", false));
    assert!(host.apply_escape());
    let layers = center(named(&tree(&mut host, view), "Layers").1);
    pointer(&mut host, view, layers);
    assert!(!host.apply_slides_key("ArrowDown", false));
    assert_eq!(host.editor_state().selection.anchor.as_str(), "r48-a");

    host.editor_state_mut().editor_ui.scenario =
        Some(op_editor_core::scene_template_catalog::TemplateScene::Card);
    paint(&mut host, view, "");
    let cards = center(named(&tree(&mut host, view), "Cards").1);
    pointer(&mut host, view, cards);
    let c = center(named(&tree(&mut host, view), "R48 C").1);
    pointer(&mut host, view, c);
    assert!(host.apply_slides_key("ArrowUp", false));
    assert_eq!(host.editor_state().selection.anchor.as_str(), "r48-c");
    assert_eq!(active(&tree(&mut host, view)), Some("R48 A"));
    assert_eq!(host.editor_state().doc, doc);
    assert!(host.editor_state().history.past.is_empty());
}
