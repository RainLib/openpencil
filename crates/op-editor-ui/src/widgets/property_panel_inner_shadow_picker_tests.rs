//! Exercise the shared widget entry points without a platform renderer.

use super::*;
use crate::layout_scene::LayoutScene;
use crate::widgets::property_panel_commit::commit_effect_param_focus;
use accesskit::{Action, Node, NodeId, Role, TreeId, TreeUpdate};

#[path = "property_panel_inner_shadow_blend_tests.rs"]
mod blend;
#[path = "property_panel_effect_shader_tests.rs"]
mod shader;

struct Host {
    state: EditorState,
    size: (f32, f32),
    shader_actions: Vec<A>,
}

impl Host {
    fn new(size: (f32, f32)) -> Self {
        Self {
            state: selected(size),
            size,
            shader_actions: Vec::new(),
        }
    }

    fn layout(&self) -> Layout {
        layout_at(&self.state, self.size).expect("visible Inspector card")
    }

    fn click(&mut self, point: Point2D) {
        self.down(point);
        finish_shader_gesture(self);
    }

    fn down(&mut self, point: Point2D) {
        let size = self.size;
        match press(self, size, point) {
            Some(PropertyOverlayPress::Action(action)) => self.navigation_property_action(action),
            Some(_) => {}
            None => {
                let rail = self.rail();
                let panel = PropertyPanel::for_selection(&self.state).unwrap();
                let action = panel
                    .hit_test_action(rail, point)
                    .expect("visible Effects row");
                self.navigation_property_action(action);
            }
        }
    }

    fn rail(&self) -> Rect {
        property_panel_rect(&self.state, self.size.0, self.size.1)
    }

    fn tree(&self) -> TreeUpdate {
        let mut tree = TreeUpdate {
            nodes: Vec::new(),
            tree: None,
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        let panel = PropertyPanel::for_selection(&self.state).unwrap();
        accessibility::extend(&mut tree, &self.state, &panel, self.rail(), self.size);
        tree
    }

    fn node<'a>(tree: &'a TreeUpdate, role: Role, label: &str) -> (NodeId, &'a Node) {
        tree.nodes
            .iter()
            .find_map(|(id, node)| {
                (node.role() == role && node.label() == Some(label)).then_some((*id, node))
            })
            .expect(label)
    }

    fn key(&mut self, key: &str, shift: bool) {
        assert_eq!(
            self.apply_editor_navigation_key(key, "", None, (false, shift, false), false),
            Some(true),
            "{key}"
        );
    }

    fn dispatch(
        &mut self,
        action: &A,
    ) -> crate::widgets::property_panel_dispatch::PropertyActionOutcome {
        use crate::widgets::property_panel_dispatch::{
            apply_property_action, PropertyActionContext,
        };
        apply_property_action(
            &mut self.state,
            action,
            PropertyActionContext {
                now_ms: 40,
                resolved_sizing_fallback: None,
                resolved_text_box: (None, None),
                image_adjustment_drag: &mut None,
                effect_radius_drag: &mut None,
            },
        )
    }
}

impl NavigationHost for Host {
    fn navigation_state(&mut self) -> &mut EditorState {
        &mut self.state
    }
    fn navigation_scene(&mut self) -> (&mut EditorState, &LayoutScene) {
        unreachable!()
    }
    fn navigation_cached_scene(&self) -> (&EditorState, &LayoutScene) {
        unreachable!()
    }
    fn navigation_metrics(&self) -> (f32, f32, u64) {
        (self.size.0, self.size.1, 40)
    }
    fn navigation_composer(&self, _: f32, _: f32) -> Option<Rect> {
        None
    }
    fn navigation_model_picker_bounds(&self, _: f32, _: f32) -> Option<Rect> {
        None
    }
    fn navigation_input_active(&self) -> bool {
        self.state.active_text_input().is_some()
    }
    fn navigation_blur(&mut self) {
        commit_effect_param_focus(&mut self.state);
        if matches!(
            self.state.ui.property_focus,
            Some(
                PropertyFocus::ShaderEffectSource(_)
                    | PropertyFocus::ShaderEffectParameter(..)
                    | PropertyFocus::ShaderEffectColor(..)
            )
        ) {
            assert!(
                crate::widgets::property_panel_commit::commit_property_focus(
                    &mut self.state,
                    |_| Ok(())
                )
            );
        }
        op_editor_core::host_escape_transitions::escape_property_focus(&mut self.state);
    }
    fn navigation_invalidate(&mut self) {}
    fn navigation_property_action(&mut self, action: A) {
        use crate::widgets::property_panel_dispatch::PropertyActionOutcome;
        match action {
            A::AddEffect(_) => {
                assert_eq!(self.dispatch(&action), PropertyActionOutcome::Handled);
                reveal(&mut self.state, self.size);
            }
            A::FocusShaderEffectSource(_) => {
                assert_eq!(self.dispatch(&action), PropertyActionOutcome::Handled);
                self.shader_actions.push(action);
            }
            A::FocusShaderEffectParameter { .. }
            | A::SetShaderEffectTextureMode { .. }
            | A::ImportShaderEffectImage { .. } => {
                assert_eq!(self.dispatch(&action), PropertyActionOutcome::Handled);
                self.shader_actions.push(action);
            }
            A::SetShaderEffectSource { .. }
            | A::ImportShaderEffectFile(_)
            | A::SelectShaderEffectSample { .. }
            | A::OpenShaderEffectGallery(_) => {
                assert_eq!(self.dispatch(&action), PropertyActionOutcome::Handled);
                self.shader_actions.push(action);
            }
            A::OpenInnerShadow(index) => assert!(model::open(&mut self.state, index)),
            A::FocusEffectParam {
                effect,
                field,
                value,
            } => super::super::super::property_panel_dispatch::focus_effect_param(
                &mut self.state,
                effect,
                field,
                value,
                40,
            ),
            _ => panic!("unexpected effect action {action:?}"),
        }
    }
    fn navigation_chat_hit(&mut self, _: super::super::super::AIChatHit) -> bool {
        unreachable!()
    }
    fn navigation_tool(&mut self, _: op_editor_core::Tool) {
        unreachable!()
    }
    fn navigation_toolbar(&mut self, _: op_editor_core::ToolbarAction) {
        unreachable!()
    }
    fn navigation_duplicate(&mut self) {
        unreachable!()
    }
    fn navigation_delete(&mut self) {
        unreachable!()
    }
    fn navigation_insert_component_ref(
        &mut self,
        _: &op_editor_core::editor_ui_state::left_assets::ComponentOrigin,
        _: Point2D,
    ) {
        unreachable!()
    }
    fn navigation_document_epoch(&self) -> u64 {
        1
    }
    fn navigation_component_drop_covered(&self, _: Point2D, _: f32, _: f32) -> bool {
        false
    }
    fn navigation_play(&mut self) -> bool {
        unreachable!()
    }
    fn navigation_menu_effect(&mut self, _: super::super::super::editor_menus::Effect) -> bool {
        unreachable!()
    }
    fn clear_editor_menu_focus_on_press(&mut self, _: Point2D, _: f32, _: f32) {}
    fn navigation_file_anchor(&self, _: f32) -> Rect {
        unreachable!()
    }
    fn navigation_file_choice(&mut self, _: super::super::super::file_menu::FileMenuChoice) {
        unreachable!()
    }
}

#[test]
fn reference_effect_type_menu_geometry_and_compact_clearance() {
    let mut state = selected((1298.0, 900.0));
    let rail = Rect::xywh(1069.0, 52.0, 221.0, 840.0);
    let row = Rect::xywh(1084.0, 685.0, 140.0, 28.0);
    let layout = Layout::new(rail, row, (1298.0, 900.0), None, Kind::InnerShadow, false).unwrap();
    assert!(type_picker::trigger(&mut state, layout));
    let menu = type_picker::open_menu(&state, layout).unwrap();
    for (kind, y) in type_picker::KINDS
        .into_iter()
        .zip([603.6, 630.2, 656.8, 683.4, 710.0])
    {
        let r = menu.row(kind);
        assert_eq!((r.origin.x, r.size.x, r.size.y), (841.0, 190.0, 26.6));
        assert!((r.origin.y - y).abs() < 0.01);
    }

    let composer = Rect::xywh(90.0, 704.0, 640.0, 44.0);
    let rail = Rect::xywh(591.0, 52.0, 221.0, 700.0);
    let row = Rect::xywh(606.0, 686.0, 140.0, 36.0);
    for kind in type_picker::KINDS {
        let layout = Layout::new(rail, row, (820.0, 760.0), Some(composer), kind, false).unwrap();
        let menu = type_picker::open_menu(&state, layout).unwrap();
        assert!(menu.bounds.origin.y + menu.bounds.size.y + GAP <= composer.origin.y);
        assert!(menu.bounds.origin.x + menu.bounds.size.x < rail.origin.x);
        assert_eq!(
            fields(kind).len(),
            if has_shadow_fields(kind) {
                5
            } else if kind == Kind::Shader {
                0
            } else {
                1
            }
        );
    }
}

#[test]
fn effect_type_pointer_replaces_reopens_and_undoes_the_same_row_at_both_widths() {
    for size in [(1298.0, 900.0), (820.0, 760.0)] {
        for kind in [
            Kind::DropShadow,
            Kind::LayerBlur,
            Kind::BackgroundBlur,
            Kind::Shader,
        ] {
            let mut host = Host::new(size);
            let baseline = host.state.doc.clone();
            host.click(center(host.layout().trigger()));
            let menu = type_picker::open_menu(&host.state, host.layout()).unwrap();
            host.click(center(menu.row(kind)));
            assert_eq!(model::index(&host.state), Some(0));
            assert_eq!(model::kind(&host.state), Some(kind));
            assert_ne!(host.state.doc, baseline);
            assert!(type_picker::open_menu(&host.state, host.layout()).is_none());
            let layout = host.layout();
            let height = if has_shadow_fields(kind) {
                157.0
            } else if kind == Kind::Shader {
                shader_geometry::EMPTY_HEIGHT
            } else {
                97.0
            };
            assert_eq!(layout.bounds.size.y, height);
            assert_eq!(
                layout.trigger().size.x,
                if has_shadow_fields(kind) {
                    210.0
                } else {
                    238.0
                }
            );
            if kind == Kind::Shader {
                assert!(shader_card::empty(&host.state));
                let tree = host.tree();
                let (_, input) = Host::node(&tree, Role::TextInput, "Shader path or URL");
                assert_eq!(input.value(), Some(""));
                assert!(input.supports_action(Action::Focus));
            }

            host.click(center(layout.trigger()));
            let same = type_picker::open_menu(&host.state, host.layout()).unwrap();
            let revision = host.state.document_revision();
            host.click(center(same.row(kind)));
            assert_eq!(
                host.state.document_revision(),
                revision,
                "same kind is a no-op"
            );
            assert!(host.state.undo(), "the next undo is the conversion");
            assert_eq!(host.state.doc, baseline);
            assert_eq!(model::kind(&host.state), Some(Kind::InnerShadow));
            assert!(host.state.redo());
            assert_eq!(model::kind(&host.state), Some(kind));

            assert!(model::close(&mut host.state));
            let panel = PropertyPanel::for_selection(&host.state).unwrap();
            let row = row_rect(&panel, host.rail(), 0).unwrap();
            host.click(center(row));
            assert_eq!(
                model::kind(&host.state),
                Some(kind),
                "real row reopens the card"
            );
        }
    }
}

#[test]
fn effect_type_keyboard_and_ax_share_selected_options_and_blur_focus() {
    let mut host = Host::new((820.0, 760.0));
    let closed = host.tree();
    let (trigger, combo) = Host::node(&closed, Role::ComboBox, "Inner Shadow");
    let (old_field, _) = Host::node(&closed, Role::TextInput, "Blur");
    assert!(combo.supports_action(Action::Click));
    assert!(combo.supports_action(Action::Focus));
    assert_eq!(
        accessibility::host_action(&mut host, trigger.0, true),
        Some(true)
    );
    host.key(" ", false);
    let menu = host.tree();
    assert_eq!(
        menu.nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::ListBoxOption)
            .count(),
        5
    );
    let (selected, checked) = Host::node(&menu, Role::ListBoxOption, "Inner Shadow");
    assert_eq!(checked.is_selected(), Some(true));
    assert_eq!(menu.focus, selected);
    assert_eq!(
        accessibility::host_action(&mut host, old_field.0, false),
        Some(false)
    );
    host.key("ArrowDown", false);
    let moved = host.tree();
    let (layer_blur, option) = Host::node(&moved, Role::ListBoxOption, "Layer blur");
    assert_eq!(option.is_selected(), Some(false));
    assert_eq!(moved.focus, layer_blur);
    assert_eq!(
        accessibility::host_action(&mut host, layer_blur.0, false),
        Some(true)
    );
    assert_eq!(model::kind(&host.state), Some(Kind::LayerBlur));

    host.key("Tab", false);
    let blur = host.tree();
    assert_eq!(
        blur.nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::TextInput)
            .count(),
        1
    );
    let (radius, _) = Host::node(&blur, Role::TextInput, "Blur");
    assert_eq!(blur.focus, radius);
    assert_eq!(
        host.state.editor_ui.effect_param_focus.unwrap().field,
        EffectField::Radius
    );
    assert!(ime_rect(&host.state, host.size.0, host.size.1).is_some());
    host.state.ui.property_input.set_text("13.5");
    host.key("Tab", true);
    assert_eq!(model::param(&host.state, EffectField::Radius), Some(13.5));
    assert_eq!(model::param(&host.state, EffectField::Blur), None);

    host.key("Enter", false);
    host.key("End", false);
    let list = host.tree();
    let shader = Host::node(&list, Role::ListBoxOption, "Shader").0;
    assert_eq!(list.focus, shader);
    host.key("Enter", false);
    assert_eq!(model::kind(&host.state), Some(Kind::Shader));
    host.key("Enter", false);
    let shader = Host::node(&host.tree(), Role::ListBoxOption, "Shader").0;
    host.key("Escape", false);
    assert!(model::index(&host.state).is_none());
    assert_eq!(
        accessibility::host_action(&mut host, shader.0, false),
        Some(false)
    );
}

#[test]
fn effect_type_popup_swallows_a_covered_field_press() {
    let mut host = Host::new((1298.0, 900.0));
    let layout = host.layout();
    let baseline = host.state.doc.clone();
    host.click(center(layout.trigger()));
    let menu = type_picker::open_menu(&host.state, layout).unwrap();
    let blur = center(layout.field(BLUR));
    assert!(!menu.bounds.contains(blur));
    host.click(blur);
    assert!(type_picker::open_menu(&host.state, host.layout()).is_none());
    assert!(host.state.editor_ui.effect_param_focus.is_none());
    assert_eq!(host.state.doc, baseline);
    host.click(blur);
    assert_eq!(
        host.state.editor_ui.effect_param_focus.unwrap().field,
        EffectField::Blur
    );
}
