use accesskit::{Action as AccessAction, Node, NodeId as AccessId, Role, TreeUpdate};
use op_editor_core::{
    editor_ui_state::{
        AssetCenterFocus as Focus, AssetCenterTab as Tab, ShaderCatalogAction as Action,
    },
    inner_shadow as effect, pen_shader_catalog, EditorState, NodeId,
};

use super::{
    goodies_accessibility, goodies_catalog as catalog, goodies_keyboard, SceneTemplateHit,
    SceneTemplatePanel,
};
use crate::widgets::{
    host_overlay_geometry::scene_template_panel_rect,
    press_flow,
    property_panel_action::{PropertyPanelAction, ShaderEffectTarget},
    property_panel_inner_shadow::apply_shader_source_action,
    test_capture_backend::CaptureBackend,
    PaintCx, TopBarHit,
};
use crate::{Color, Point2D, Rect};

const WIDE: (f32, f32) = (1298.0, 900.0);
const COMPACT: (f32, f32) = (820.0, 760.0);

fn state() -> EditorState {
    let doc = serde_json::from_str(
        r##"{"version":"1.0","children":[{"id":"shape","type":"rectangle","width":232,"height":200,"fill":[{"type":"solid","color":"#CC3668"}]}]}"##,
    )
    .unwrap();
    let mut state = EditorState::from_document(doc);
    state.sync_inspector_viewport(WIDE.0);
    state
}

fn gallery(state: &mut EditorState, (w, h): (f32, f32)) -> Rect {
    press_flow::apply_shared_top_bar_hit(state, TopBarHit::OpenAssetCenter, 1000);
    scene_template_panel_rect(state, w, h).unwrap()
}

fn shaders(state: &mut EditorState, view: (f32, f32)) -> Rect {
    let panel = gallery(state, view);
    goodies_keyboard::activate(state, Focus::Tab(Tab::Shaders), view, 1150);
    panel
}

fn seed_row(state: &mut EditorState, (w, h): (f32, f32)) -> Rect {
    state.sync_inspector_viewport(w);
    state.set_single_selection(NodeId::new("shape"));
    assert!(effect::add_shader(state));
    let target = ShaderEffectTarget::capture(state).unwrap();
    assert_eq!(
        apply_shader_source_action(
            state,
            &PropertyPanelAction::OpenShaderEffectGallery(target),
            1000
        ),
        Some(true)
    );
    scene_template_panel_rect(state, w, h).unwrap()
}

fn tree(state: &EditorState, (w, h): (f32, f32)) -> TreeUpdate {
    let mut tree = TreeUpdate {
        nodes: vec![(AccessId(1), Node::new(Role::Window))],
        tree: None,
        tree_id: accesskit::TreeId::ROOT,
        focus: AccessId(1),
    };
    goodies_accessibility::extend(&mut tree, state, Rect::xywh(10.0, 10.0, 28.0, 28.0), w, h);
    tree
}

fn label<'a>(tree: &'a TreeUpdate, name: &str) -> Option<&'a (AccessId, Node)> {
    tree.nodes
        .iter()
        .find(|(_, node)| node.label() == Some(name))
}

fn midpoint(r: Rect) -> Point2D {
    r.origin + r.size * 0.5
}

fn key(state: &mut EditorState, key: &str, (w, h): (f32, f32)) -> Option<bool> {
    goodies_keyboard::route(state, key, (false, false, false), w, h, 1200)
}

const HERO: &str = "Use shader example: ASCII Echo — Real usage scene";
const EFFECT: &str = "Apply Shader Effect: ASCII Echo — Real usage scene";
const COPY: &str = "Copy Fill: ASCII Echo — Real usage scene";

#[test]
fn goodies_frame_entrance_and_modal_keyboard_ownership_are_preserved() {
    let mut state = state();
    let panel = gallery(&mut state, WIDE);
    assert_eq!(panel, Rect::xywh(16.0, 66.0, 1266.0, 768.0));
    for (now, alpha) in [(1000, 0.0), (1075, 0.8024), (1150, 1.0)] {
        let view = SceneTemplatePanel::for_editor_at(&state, now).unwrap();
        assert!((view.entrance_alpha() - alpha).abs() < 0.001);
    }
    assert_eq!(key(&mut state, "Escape", WIDE), Some(true));
    assert_eq!(
        state.editor_ui.scene_template_center.chrome_focus,
        Focus::Trigger
    );
    gallery(&mut state, WIDE);
    assert_eq!(key(&mut state, "Tab", WIDE), Some(true));
    assert_eq!(
        state.editor_ui.scene_template_center.chrome_focus,
        Focus::Tab(Tab::Templates)
    );
    assert_eq!(key(&mut state, "ArrowLeft", WIDE), Some(true));
    assert_eq!(state.editor_ui.scene_template_center.tab, Tab::Shaders);
    assert_eq!(key(&mut state, "Delete", WIDE), Some(true));
    assert_eq!(state.active_children().len(), 1);
}

#[test]
fn goodies_catalog_paint_hit_and_active_roles_share_the_measured_rectangles() {
    let cases = [
        (
            WIDE,
            Rect::xywh(59.65625, 214.9375, 567.015625, 318.9375),
            2,
        ),
        (
            COMPACT,
            Rect::xywh(46.265625, 204.84375, 348.6875, 196.125),
            1,
        ),
    ];
    for (metrics, hero, menu_columns) in cases {
        let mut state = state();
        let panel = shaders(&mut state, metrics);
        let view = SceneTemplatePanel::for_editor(&state).unwrap();
        let layout = view.shader_layout(panel);
        assert_eq!(layout.family(0).unwrap().hero, hero);
        assert!(layout.family(74).is_some() && layout.family(75).is_none());
        let initial = tree(&state, metrics);
        assert!(label(&initial, EFFECT).is_none());
        assert_eq!(label(&initial, HERO).unwrap().1.role(), Role::Button);
        assert_eq!(label(&initial, "ASCII Echo").unwrap().1.role(), Role::Group);
        assert!(label(&initial, "Aurō Bevel").is_some());
        assert!(label(&initial, "Motion").is_none());

        let body = catalog::control(0, None);
        let example = catalog::control(0, Some(Action::Example));
        let example_rect = catalog::control_rect(layout, example).unwrap();
        let point = midpoint(example_rect);
        assert_eq!(
            view.hit_test(panel, point),
            Some(SceneTemplateHit::ShaderCatalog(body))
        );
        assert_eq!(
            press_flow::hover_scene_template_center(&mut state, panel, point),
            (true, true)
        );
        let view = SceneTemplatePanel::for_editor(&state).unwrap();
        assert_eq!(
            view.hit_test(panel, point),
            Some(SceneTemplateHit::ShaderCatalog(example))
        );
        let spacing = Point2D::new(example_rect.origin.x - 1.0, point.y);
        assert_eq!(
            view.hit_test(panel, spacing),
            Some(SceneTemplateHit::Inside)
        );
        let other =
            catalog::control_rect(layout, catalog::control(0, Some(Action::AddFill))).unwrap();
        assert_eq!(example_rect.origin.y == other.origin.y, menu_columns == 2);
        assert_eq!(example_rect.origin.x == other.origin.x, menu_columns == 1);
        let active = tree(&state, metrics);
        assert_eq!(label(&active, HERO).unwrap().1.is_expanded(), Some(true));
        let (_, command) = label(&active, EFFECT).unwrap();
        assert_eq!(command.role(), Role::Button);
        assert!(!command.is_disabled() && command.supports_action(AccessAction::Click));
        let command_rect =
            catalog::control_rect(layout, catalog::control(0, Some(Action::Effect))).unwrap();
        let bounds = command.bounds().unwrap();
        assert_eq!(bounds.x0 as f32, command_rect.origin.x);
        assert_eq!(bounds.y0 as f32, command_rect.origin.y);
        let mut backend = CaptureBackend::default();
        view.paint_shader_gallery(
            &mut PaintCx {
                backend: &mut backend,
            },
            panel,
        );
        assert!(backend
            .round_fills
            .iter()
            .any(|(r, _, color)| *r == hero && *color == Color::BLACK));
        assert!(backend.texts.iter().any(|(s, _)| s == "Aurō Bevel"));
        assert_eq!(
            backend
                .texts
                .iter()
                .filter(|(s, _)| s == "Copy Fill")
                .count(),
            1
        );
        assert!(!backend.texts.iter().any(|(s, _)| s == "Wireframe Measure"));

        let before = state.doc.clone();
        press_flow::press_scene_template_center(&mut state, panel, point, metrics, 1200);
        assert_eq!(state.doc, before);
        assert!(state.editor_ui.scene_template_center.open);
    }
}

#[test]
fn goodies_catalog_wheel_is_fractional_and_reclamps_before_a_resize_round_trip() {
    let mut state = state();
    let panel = shaders(&mut state, WIDE);
    let point = Point2D::new(300.0, 300.0);
    let layout = SceneTemplatePanel::for_editor(&state)
        .unwrap()
        .shader_layout(panel);
    assert_eq!(layout.max_scroll, 32362.0);
    let origin = layout.family(0).unwrap().variants[0].origin.y;
    for delta in [-211.25, -171.75] {
        assert_eq!(
            press_flow::scroll_scene_template_center(&mut state, panel, point, delta),
            Some(true)
        );
    }
    let view = SceneTemplatePanel::for_editor(&state).unwrap();
    assert_eq!(
        view.shader_layout(panel).family(0).unwrap().variants[0]
            .origin
            .y,
        origin - 383.0
    );
    assert_eq!(
        press_flow::scroll_scene_template_center(
            &mut state,
            panel,
            Point2D::new(200.0, 96.0),
            -4.0
        ),
        Some(false)
    );
    press_flow::scroll_scene_template_center(&mut state, panel, point, -50_000.0);
    let late = tree(&state, WIDE);
    assert!(label(&late, "Wireframe Measure").is_some());
    assert!(label(&late, HERO).is_none());
    catalog::reconcile_shader_catalog_viewport(&mut state, COMPACT, true);
    assert_eq!(state.editor_ui.scene_template_center.scroll.offset, 25596.0);
    catalog::reconcile_shader_catalog_viewport(&mut state, WIDE, true);
    assert_eq!(state.editor_ui.scene_template_center.scroll.offset, 25596.0);
    assert_eq!(
        press_flow::scroll_scene_template_center(&mut state, panel, point, 0.5),
        Some(true)
    );
    assert_eq!(state.editor_ui.scene_template_center.scroll.offset, 25595.5);
}

#[test]
fn goodies_catalog_tab_reveals_all_actions_and_rejects_offscreen_role_clicks() {
    let mut state = state();
    let panel = seed_row(&mut state, COMPACT);
    let before = state.doc.clone();
    assert_eq!(key(&mut state, "Tab", COMPACT), Some(true));
    let update = tree(&state, COMPACT);
    assert_eq!(update.focus, label(&update, HERO).unwrap().0);
    let (effect_id, effect_button) = label(&update, EFFECT).unwrap();
    let (_, copy_button) = label(&update, COPY).unwrap();
    assert!(
        effect_button.supports_action(AccessAction::Focus)
            && effect_button.supports_action(AccessAction::Click)
    );
    assert!(!copy_button.is_disabled() && copy_button.supports_action(AccessAction::Focus));
    for _ in 0..3 {
        assert_eq!(key(&mut state, "Tab", COMPACT), Some(true));
    }
    assert_eq!(tree(&state, COMPACT).focus, *effect_id);
    assert_eq!(key(&mut state, "Enter", COMPACT), Some(true));
    let request =
        op_editor_core::pen_shader_catalog_actions::take_source_request(&mut state).unwrap();
    assert_eq!(
        request.plan().unwrap().glsl_url,
        pen_shader_catalog::tile(0).unwrap().1.source_url(),
    );
    assert!(request.is_current(&state));
    let late = Focus::ShaderCatalog(catalog::control(374, None));
    assert!(goodies_keyboard::set_focus(&mut state, late, panel));
    let late_tree = tree(&state, COMPACT);
    assert_eq!(
        late_tree
            .nodes
            .iter()
            .find(|(id, _)| *id == late_tree.focus)
            .unwrap()
            .1
            .role(),
        Role::Button
    );
    assert_eq!(
        goodies_accessibility::action(&mut state, effect_id.0, false, COMPACT, 1200),
        Some(false)
    );
    assert_eq!(key(&mut state, "Escape", COMPACT), Some(true));
    assert!(!request.is_current(&state));
    assert_eq!(effect::index(&state), Some(0));
    assert_eq!(state.doc, before);
    assert_eq!(state.selection.anchor.as_str(), "shape");
}

#[test]
fn goodies_catalog_body_has_the_same_intent_as_example_or_add_fill_not_effect() {
    let mut state = state();
    shaders(&mut state, WIDE);
    let body = catalog::control(1, None);
    let example = catalog::control(1, Some(Action::Example));
    let add_fill = catalog::control(1, Some(Action::AddFill));
    assert_eq!(
        catalog::resolved_action(&state, body),
        catalog::resolved_action(&state, example)
    );
    state.set_single_selection(NodeId::new("shape"));
    assert_eq!(
        catalog::resolved_action(&state, body),
        catalog::resolved_action(&state, add_fill)
    );
    let panel = seed_row(&mut state, WIDE);
    assert_eq!(
        catalog::resolved_action(&state, body),
        catalog::resolved_action(&state, add_fill)
    );
    let command = catalog::control(1, Some(Action::Effect));
    let view = SceneTemplatePanel::for_editor(&state).unwrap();
    let button = catalog::control_rect(view.shader_layout(panel), command).unwrap();
    press_flow::hover_scene_template_center(&mut state, panel, midpoint(button));
    let before = state.doc.clone();
    assert_eq!(
        press_flow::press_scene_template_center(&mut state, panel, midpoint(button), WIDE, 1200),
        Some(true)
    );
    let request =
        op_editor_core::pen_shader_catalog_actions::take_source_request(&mut state).unwrap();
    assert_eq!(
        request.plan().unwrap().glsl_url,
        pen_shader_catalog::tile(1).unwrap().1.source_url()
    );
    assert_eq!(state.doc, before);
    // Ordinary Goodies opened while a Shader row is active keeps its scope.
    let close = SceneTemplatePanel::for_editor(&state)
        .unwrap()
        .close_rect_for(panel);
    press_flow::press_scene_template_center(&mut state, panel, midpoint(close), WIDE, 1210);
    assert_eq!(effect::index(&state), Some(0));
    shaders(&mut state, WIDE);
    assert!(catalog::enabled(&state, command));
    state.clear_selection();
    assert!(!catalog::enabled(&state, command));
}

#[test]
fn goodies_catalog_only_offers_posters_for_intersecting_media() {
    let mut state = state();
    let panel = gallery(&mut state, WIDE);
    let iterator = |s: &EditorState| {
        SceneTemplatePanel::for_editor(s)
            .unwrap()
            .visible_shader_posters(panel)
            .collect::<Vec<_>>()
    };
    // Featured shows one poster for each visible family. The Shaders tab
    // below shows every variant stacked in its own family row.
    let featured = iterator(&state);
    assert_eq!(featured.len(), 5);
    for (family, (_, url)) in featured.iter().enumerate() {
        assert_eq!(
            *url,
            pen_shader_catalog::tile(family * 5).unwrap().1.still_url()
        );
    }
    let short_view = Rect::xywh(panel.origin.x, panel.origin.y, panel.size.x, 320.0);
    assert!(SceneTemplatePanel::for_editor(&state)
        .unwrap()
        .visible_shader_posters(short_view)
        .next()
        .is_none());
    goodies_keyboard::activate(&mut state, Focus::Tab(Tab::Shaders), WIDE, 1200);
    let first = iterator(&state);
    assert_eq!(first.len(), 10);
    assert!(first
        .iter()
        .all(|(_, path)| pen_shader_catalog::is_still_url(path)));
    assert_eq!(
        first[0].1,
        pen_shader_catalog::tile(0).unwrap().1.still_url()
    );
    state.editor_ui.scene_template_center.scroll.offset = 32362.0;
    let late = iterator(&state);
    assert!(!late.is_empty() && late.len() < 15);
    assert!(!late.iter().any(|entry| entry == &first[0]));
}

#[test]
fn featured_rows_scroll_independently_and_apply_the_same_editable_systems_as_the_detail_tab() {
    use super::goodies_featured::scroll_featured_row;
    let mut state = state();
    let panel = gallery(&mut state, WIDE);
    let style = Point2D::new(panel.origin.x + 32., panel.origin.y + 160.);
    let view = SceneTemplatePanel::for_editor(&state).unwrap();
    let first = view.hit_test(panel, style);
    assert!(matches!(
        first,
        Some(SceneTemplateHit::CopyFeaturedStyle(_))
    ));
    assert_eq!(
        scroll_featured_row(&mut state, panel, style, -250.),
        Some(true)
    );
    let view = SceneTemplatePanel::for_editor(&state).unwrap();
    assert_ne!(view.hit_test(panel, style), first);
    assert_eq!(
        state.editor_ui.scene_template_center.featured_scroll_x,
        [250., 0., 0.]
    );
    assert!(!view
        .visible_shader_posters(panel)
        .collect::<Vec<_>>()
        .is_empty());
    goodies_keyboard::activate(&mut state, Focus::Tab(Tab::DesignSystems), WIDE, 1300);
    let view = SceneTemplatePanel::for_editor(&state).unwrap();
    let card = Point2D::new(panel.origin.x + 40., panel.origin.y + 115.);
    assert_eq!(
        view.hit_test(panel, card),
        Some(SceneTemplateHit::ApplyDesignSystem(0))
    );
    let before = state.doc.variables.clone();
    assert_eq!(
        press_flow::press_scene_template_center(&mut state, panel, card, WIDE, 1300),
        Some(true)
    );
    assert!(state
        .doc
        .variables
        .as_ref()
        .is_some_and(|v| v.contains_key("--primary")));
    assert!(state.undo());
    assert_eq!(state.doc.variables, before);
}
