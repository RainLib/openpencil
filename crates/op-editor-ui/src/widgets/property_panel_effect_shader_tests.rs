//! The shared surfaces emit scoped intents, not a simulated source resolver.

use super::*;
use crate::widgets::property_panel::EffectKind;
use crate::widgets::property_panel_action::ShaderEffectTarget;
use crate::widgets::test_capture_backend::CaptureBackend;
use shader_geometry::Element;

#[path = "property_panel_effect_shader_loaded_tests.rs"]
mod loaded;

fn add_shader(host: &mut Host) {
    model::close(&mut host.state);
    host.state.editor_ui.toggle_effect_add_picker();
    let panel = PropertyPanel::for_selection(&host.state).unwrap();
    let rail = host.rail();
    let logical = panel.logical_rect(rail);
    let menu = panel.effect_add_menu_rect_logical(logical).unwrap();
    let action = A::AddEffect(EffectKind::ShaderCustom);
    let rect = panel
        .effect_add_menu_rows(menu)
        .into_iter()
        .find(|(a, _)| a == &action)
        .unwrap()
        .1;
    let point = center(panel.physical_rect(logical, rect));
    match crate::widgets::press_flow::press_effect_add_menu_in_rect(&mut host.state, rail, point) {
        PropertyOverlayPress::Action(hit) => {
            assert_eq!(hit, action);
            host.navigation_property_action(hit);
        }
        _ => panic!("missing Shader add action"),
    }
    assert!(!host.state.editor_ui.effect_add_picker_open);
    assert_eq!(model::kind(&host.state), Some(Kind::Shader));
    assert_eq!(model::index(&host.state), Some(1));
    assert!(shader_card::empty(&host.state));
}

fn ax_rect(rect: Rect) -> accesskit::Rect {
    accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    )
}

#[test]
fn effect_shader_reference_geometry_and_palette() {
    for (width, height, x, y) in [(1298.0, 900.0, 801.0, 471.5), (820.0, 760.0, 323.0, 331.5)] {
        let rail = Rect::xywh(width - 229.0, 52.0, 221.0, height - 60.0);
        let row = Rect::xywh(rail.origin.x + 15.0, height - 215.0, 140.0, 28.0);
        let layout = Layout::new(rail, row, (width, height), None, Kind::Shader, true).unwrap();
        assert_eq!(layout.bounds, Rect::xywh(x, y, 264.0, 418.75));
        assert_eq!(
            layout.trigger(),
            Rect::xywh(x + 13.0, y + 13.0, 238.0, 24.0)
        );
    }
    let dark = shader_card::palette(&Theme::dark());
    let light = shader_card::palette(&Theme::light());
    assert_eq!(dark.popover.b, 42.0 / 255.0);
    assert_eq!(dark.muted.b, 58.0 / 255.0);
    assert_eq!(light.popover.r, Theme::light().popover.r);
    assert_eq!(light.muted.r, Theme::light().muted.r);
}

#[test]
fn effect_shader_add_paints_the_pointer_and_semantic_geometry() {
    for size in [(1298.0, 900.0), (820.0, 760.0)] {
        let mut host = Host::new(size);
        let before = host.state.doc.clone();
        add_shader(&mut host);
        let layout = host.layout();
        let body = shader_card::body(&host.state, layout);
        let panel = PropertyPanel::for_selection(&host.state).unwrap();
        let mut drawing = CaptureBackend::default();
        paint(
            &mut PaintCx {
                backend: &mut drawing,
            },
            &host.state,
            &panel,
            host.rail(),
            size,
        );
        let tree = host.tree();
        let (_, dialog) = Host::node(&tree, Role::Dialog, "Shader");
        assert_eq!(dialog.bounds(), Some(ax_rect(layout.bounds)));
        for &element in body.elements() {
            let rect = body.visible(element).unwrap();
            let role = match element {
                Element::Source => Role::TextInput,
                _ if element.interactive() => Role::Button,
                _ => Role::Label,
            };
            let (_, node) = Host::node(&tree, role, element.label(&host.state, &body));
            assert_eq!(node.bounds(), Some(ax_rect(rect)));
            assert_eq!(node.supports_action(Action::Click), element.interactive());
            assert_eq!(node.supports_action(Action::Focus), element.interactive());
            if element != Element::Tip {
                assert!(drawing
                    .round_fills
                    .iter()
                    .any(|(painted, _, _)| *painted == rect));
            }
        }
        assert_eq!(
            scroll_shader(&mut host.state, center(layout.bounds), -48.0, size, 40),
            Some(false)
        );
        assert!(host.state.undo());
        assert_eq!(host.state.doc, before);
    }
}

#[test]
fn effect_shader_pointer_keyboard_ax_share_scoped_intents() {
    let mut host = Host::new((1298.0, 900.0));
    add_shader(&mut host);
    let target = ShaderEffectTarget::capture(&host.state).unwrap();
    let before = host.state.doc.clone();
    let body = shader_card::body(&host.state, host.layout());
    host.click(center(body.control(Element::Suggestion(1))));
    assert!(host.shader_actions.is_empty());
    host.click(center(body.control(Element::Suggestion(0))));
    assert_eq!(
        host.shader_actions.pop(),
        Some(A::SelectShaderEffectSample {
            target: target.clone(),
            id: "ascii_echo_alternate"
        })
    );
    assert!(matches!(
        model::take_shader_source_request(&mut host.state)
            .unwrap()
            .kind,
        model::ShaderSourceKind::Sample(model::ShaderSample::AsciiEchoAlternate)
    ));
    host.key("Tab", false);
    host.key("Enter", false);
    assert_eq!(
        host.shader_actions.pop(),
        Some(A::SelectShaderEffectSample {
            target: target.clone(),
            id: "ascii_echo_shader_only"
        })
    );
    host.key("Tab", false);
    host.key("Enter", false);
    assert_eq!(
        host.shader_actions.pop(),
        Some(A::OpenShaderEffectGallery(target.clone()))
    );
    assert!(host
        .state
        .editor_ui
        .scene_template_center
        .shader_effect_scope
        .as_ref()
        .is_some_and(|scope| scope.is_current(&host.state)));
    host.state.editor_ui.close_scene_template_center();

    let (id, _) = Host::node(&host.tree(), Role::Button, "Choose shader file");
    assert_eq!(
        accessibility::host_action(&mut host, id.0, true),
        Some(true)
    );
    assert_eq!(host.tree().focus, id);
    assert!(host.shader_actions.is_empty());
    host.key("Enter", false);
    assert_eq!(
        host.shader_actions.pop(),
        Some(A::ImportShaderEffectFile(target.clone()))
    );
    assert!(matches!(
        model::take_shader_source_request(&mut host.state)
            .unwrap()
            .kind,
        model::ShaderSourceKind::File
    ));
    assert_eq!(host.state.doc, before);
}

#[test]
fn effect_shader_source_uses_real_draft_and_retired_target_does_not_dispatch() {
    let mut host = Host::new((1298.0, 900.0));
    add_shader(&mut host);
    let before = host.state.doc.clone();
    let target = ShaderEffectTarget::capture(&host.state).unwrap();
    let point = center(shader_card::body(&host.state, host.layout()).control(Element::Source));
    host.click(point);
    assert_eq!(
        host.shader_actions.pop(),
        Some(A::FocusShaderEffectSource(target.clone()))
    );
    assert_eq!(
        host.state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectSource(1))
    );
    assert!(ime_rect(&host.state, host.size.0, host.size.1).is_some());
    host.state
        .ui
        .property_input
        .set_text("  shaders/example.glsl  ");
    host.click(point);
    assert_eq!(
        host.state.ui.property_input.text(),
        "  shaders/example.glsl  "
    );
    assert!(host.shader_actions.is_empty());
    host.key("Enter", false);
    assert!(host.shader_actions.is_empty());
    assert!(
        matches!(model::take_shader_source_request(&mut host.state).unwrap().kind,
        model::ShaderSourceKind::Reference(path) if path == "shaders/example.glsl")
    );
    assert!(host.state.ui.property_focus.is_none());

    host.click(point);
    host.shader_actions.clear();
    host.state.ui.property_input.set_text("discard me");
    host.key("Escape", false);
    assert!(host.state.ui.property_focus.is_none());
    assert!(host.shader_actions.is_empty());
    assert!(model::take_shader_source_request(&mut host.state).is_none());
    assert_eq!(host.state.doc, before);
    assert_eq!(model::index(&host.state), Some(1));

    assert!(model::set_kind(&mut host.state, Kind::LayerBlur));
    assert!(!target.is_current(&host.state));
    assert_eq!(
        host.dispatch(&A::ImportShaderEffectFile(target.clone())),
        crate::widgets::property_panel_dispatch::PropertyActionOutcome::Handled
    );
    assert!(!shader_card::focus_source(&mut host.state, &target, 40));
    assert!(!show_targeted_shader_gallery(
        &mut host.state,
        &target,
        40,
        |_, _| panic!("stale target")
    ));
}

#[test]
fn effect_shader_short_body_scroll_is_not_a_document_edit() {
    let mut host = Host::new((1298.0, 900.0));
    add_shader(&mut host);
    let before = host.state.doc.clone();
    let rail = Rect::xywh(591.0, 52.0, 221.0, 240.0);
    let row = Rect::xywh(605.0, 250.0, 140.0, 24.0);
    let short = Layout::new(rail, row, (820.0, 300.0), None, Kind::Shader, true).unwrap();
    let top = shader_card::body(&host.state, short);
    assert_eq!(top.visible(Element::Gallery), None);
    assert!(shader_card::scroll(&mut host.state, short, -50.0));
    let moved = shader_card::body(&host.state, short);
    assert_eq!(moved.offset(), 50.0);
    assert_ne!(moved.visible(Element::Source), top.visible(Element::Source));
    assert_eq!(host.state.doc, before);
}

#[test]
fn effect_shader_gallery_navigation_requires_scope_and_preserves_the_selection() {
    use op_editor_core::AssetCenterTab;
    let mut host = Host::new((1298.0, 900.0));
    add_shader(&mut host);
    let target = ShaderEffectTarget::capture(&host.state).unwrap();
    let before = host.state.doc.clone();
    assert!(!show_targeted_shader_gallery(
        &mut host.state,
        &target,
        40,
        |_, _| false
    ));
    assert!(!host.state.editor_ui.scene_template_center.open);
    let mut registered = None;
    assert!(show_targeted_shader_gallery(
        &mut host.state,
        &target,
        40,
        |_, scope| {
            registered = Some(scope.clone());
            true
        }
    ));
    assert_eq!(registered.as_ref(), Some(&target));
    assert!(host.state.editor_ui.scene_template_center.open);
    assert_eq!(
        host.state.editor_ui.scene_template_center.tab,
        AssetCenterTab::Shaders
    );
    assert!(target.is_current(&host.state));
    assert_eq!(host.state.doc, before);
}
