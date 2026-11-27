use super::press_flow::{press_fill_type_picker_in_rect, PropertyOverlayPress};
use super::property_panel_commit::{commit_property_focus, property_focus_initial};
use super::property_panel_dispatch::{self, PropertyActionContext};
use super::property_panel_fill_picker as fill_picker;
use super::property_panel_layout as layout;
use super::property_panel_shader_gallery as gallery;
use super::property_panel_shader_model::{ShaderEditError, ShaderSourceChoice};
use super::property_panel_test_support::{state_from, CountingBackend};
use super::{PaintCx, PropertyPanel, PropertyPanelAction, Widget};
use crate::{Point2D, Rect};
use jian_ops_schema::style::{PenFill, ShaderFillBody, ShaderTexture, ShaderUniformValue};
use op_editor_core::{EditorCommand, EditorState, NodeId, PropertyFocus};

const PANEL: Rect = Rect {
    origin: Point2D::new(20.0, 0.0),
    size: Point2D::new(280.0, 1200.0),
};
const FIXTURE: &str = r##"{"version":"1.0.0","children":[{
    "type":"rectangle","id":"shape","name":"Shader test","x":0,"y":0,"width":280,"height":240,
    "fill":[{"type":"solid","color":"#203040"},
            {"type":"solid","color":"#406080","opacity":0.75,"blendMode":"multiply"}]
}]}"##;

fn selected_state(src: &str) -> EditorState {
    let mut state = state_from(src);
    state.set_single_selection(NodeId::new("shape"));
    state
}

fn dispatch(state: &mut EditorState, action: PropertyPanelAction) {
    let before =
        property_panel_dispatch::updates_document(&action).then(|| state.snapshot_for_history());
    let scope = state.begin_instance_write_for_anchor();
    property_panel_dispatch::apply_property_action(
        state,
        &action,
        PropertyActionContext {
            now_ms: 10,
            resolved_sizing_fallback: None,
            resolved_text_box: (None, None),
            image_adjustment_drag: &mut None,
            effect_radius_drag: &mut None,
        },
    );
    if let Some(scope) = scope {
        state.finish_instance_write(scope);
    }
    if let Some(before) = before {
        if state.snapshot_for_history() != before {
            state.history_push_past(before);
        }
    }
}

fn shader(state: &EditorState) -> &ShaderFillBody {
    let fills = op_editor_core::fills::node_fills(state.selected_node().unwrap()).unwrap();
    assert!(
        matches!(fills[0], PenFill::Solid(_)),
        "the sibling fill remains intact"
    );
    let PenFill::Shader(shader) = &fills[1] else {
        panic!("expected second fill to be Shader");
    };
    shader
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

fn click_picker(state: &mut EditorState, point: Point2D, expected: PropertyPanelAction) {
    let panel = PropertyPanel::for_selection(state).unwrap();
    assert_eq!(panel.hit_test_action(PANEL, point), Some(expected.clone()));
    assert_eq!(
        press_fill_type_picker_in_rect(state, PANEL, point),
        PropertyOverlayPress::Action(expected.clone())
    );
    dispatch(state, expected);
}

fn edit(
    state: &mut EditorState,
    focus: PropertyFocus,
    text: &str,
    validate: impl FnOnce(&str) -> Result<(), ShaderEditError>,
) {
    let panel = PropertyPanel::for_selection(state).unwrap();
    let input = layout::editable_input_rects_with_interactions(
        PANEL,
        panel.visible_sections(),
        &panel.snapshot.fills,
        &panel.snapshot.effects,
        &panel.snapshot.interactions,
    )
    .into_iter()
    .find(|(candidate, _)| *candidate == focus)
    .unwrap()
    .1;
    assert_eq!(panel.hit_test(PANEL, center(input)), Some(focus));
    state.ui.property_focus = Some(focus);
    state.ui.property_input.set_text(text);
    assert!(commit_property_focus(state, validate));
}

#[test]
fn shader_gallery_applies_only_after_pick_and_uniform_edit_round_trips() {
    let mut state = selected_state(FIXTURE);
    let initial = state.doc.clone();
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let anchor = layout::fill_type_toggle_action_rect(
        PANEL,
        panel.visible_sections(),
        &panel.snapshot.effects,
        &panel.snapshot.fills,
        1,
        false,
    )
    .unwrap();
    let trigger = PropertyPanelAction::ToggleFillTypePicker(1);
    assert_eq!(
        panel.hit_test_action(PANEL, center(anchor)),
        Some(trigger.clone())
    );
    dispatch(&mut state, trigger);
    let viewport = fill_picker::fill_type_picker_viewport(PANEL);
    let rect = fill_picker::fill_type_picker_rect(anchor, viewport);
    let shader_choice = rect.origin + Point2D::new(15.0, fill_picker::FILL_TYPE_ROW_HEIGHT * 4.5);
    click_picker(
        &mut state,
        shader_choice,
        PropertyPanelAction::OpenShaderSourcePicker(1),
    );
    assert_eq!(state.doc, initial);
    assert!(state.history.past.is_empty());
    let gallery_rect = gallery::popup_rect(anchor, viewport);
    click_picker(
        &mut state,
        center(gallery::card_rect(gallery_rect, 0)),
        PropertyPanelAction::SetShaderSource {
            index: 1,
            source: ShaderSourceChoice::IridescentGlass,
        },
    );
    let original = shader(&state).clone();
    assert_eq!(original.preset.as_deref(), Some("iridescent_glass"));
    assert_eq!(original.opacity, Some(0.75));
    assert!(original.blend_mode.is_some());
    assert!(original.sksl.is_none());
    assert_eq!(state.history.past.len(), 1);
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let focus = PropertyFocus::ShaderUniform(1, 0);
    assert_eq!(property_focus_initial(focus, &panel), "0.5, 0.5, 0.4, 1");
    let before_bad = state.snapshot_for_history();
    for bad in ["0.5, 0.4", "0.5, 0.5, NaN, 1"] {
        edit(&mut state, focus, bad, |_| {
            panic!("vector edit must not compile SkSL")
        });
        assert_eq!(state.snapshot_for_history(), before_bad);
        assert_eq!(state.history.past.len(), 1);
        assert!(state
            .editor_ui
            .shader_fill_notice
            .as_ref()
            .unwrap()
            .message
            .contains("4 comma"));
    }
    edit(&mut state, focus, "0.25, 0.6, 0.36, 1.25", |_| {
        panic!("uniform edit does not compile")
    });
    let updated = shader(&state).clone();
    assert_eq!(
        updated.uniforms.as_ref().unwrap()["sphere"],
        ShaderUniformValue::Vec(vec![0.25, 0.6, 0.36, 1.25])
    );
    assert_eq!(state.history.past.len(), 2);
    assert!(state.apply(EditorCommand::Undo));
    assert_eq!(shader(&state), &original);
    assert!(state.apply(EditorCommand::Undo));
    assert_eq!(state.doc, initial);
    assert!(state.apply(EditorCommand::Redo));
    assert!(state.apply(EditorCommand::Redo));
    assert_eq!(shader(&state), &updated);
    let saved = serde_json::to_string(&state.doc).unwrap();
    let mut reopened = selected_state(&saved);
    assert_eq!(shader(&reopened), &updated);
    assert!(!reopened.is_dirty());
    edit(&mut reopened, focus, "0.25, 0.6, 0.2, 1.25", |_| {
        panic!("reopened uses same input")
    });
    assert!(reopened.is_dirty());
}

#[test]
fn source_rejection_keeps_original_and_success_exposes_typed_parameters() {
    let mut state = selected_state(FIXTURE);
    dispatch(
        &mut state,
        PropertyPanelAction::SetShaderSource {
            index: 1,
            source: ShaderSourceChoice::Custom,
        },
    );
    let source_focus = PropertyFocus::ShaderSource(1);
    let original = shader(&state).clone();
    edit(&mut state, source_focus, "broken", |_| {
        Err(ShaderEditError::Compile(
            "error: 1: expected a shader".into(),
        ))
    });
    assert_eq!(shader(&state), &original);
    assert_eq!(state.history.past.len(), 1);
    let panel = PropertyPanel::for_selection(&state).unwrap();
    assert_eq!(
        property_focus_initial(source_focus, &panel),
        "broken",
        "reopen retains rejected draft for correction"
    );
    let mut painted = CountingBackend::default();
    panel.paint(
        &mut PaintCx {
            backend: &mut painted,
        },
        PANEL,
    );
    assert!(painted
        .texts
        .iter()
        .any(|text| text == "Not applied · fill unchanged"));
    let code = "// uniform float fake;\nuniform float gain;\nuniform half4 tint;\nuniform float time;\nhalf4 main(float2 p) { return tint * half(gain + time * 0.01); }";
    edit(&mut state, source_focus, code, |draft| {
        assert_eq!(draft, code);
        Ok(())
    });
    let panel = PropertyPanel::for_selection(&state).unwrap();
    assert_eq!(
        panel.snapshot.fills[1]
            .shader
            .as_ref()
            .unwrap()
            .parameters
            .len(),
        2
    );
    assert_eq!(
        property_focus_initial(PropertyFocus::ShaderUniform(1, 0), &panel),
        "0"
    );
    assert_eq!(
        property_focus_initial(PropertyFocus::ShaderUniform(1, 1), &panel),
        "#406080"
    );
    edit(
        &mut state,
        PropertyFocus::ShaderUniform(1, 0),
        "0.85",
        |_| unreachable!(),
    );
    edit(
        &mut state,
        PropertyFocus::ShaderUniform(1, 1),
        "#f22882d0",
        |_| unreachable!(),
    );
    assert_eq!(
        shader(&state).uniforms.as_ref().unwrap()["tint"],
        ShaderUniformValue::Color("#f22882d0".into())
    );
    let authored = shader(&state).clone();
    dispatch(
        &mut state,
        PropertyPanelAction::SetShaderSource {
            index: 1,
            source: ShaderSourceChoice::Turbulence,
        },
    );
    assert!(shader(&state).sksl.is_none());
    assert!(state.apply(EditorCommand::Undo));
    assert_eq!(shader(&state), &authored);
}

#[test]
fn scalar_inspector_edit_preserves_authored_texture_binding() {
    let mut state = selected_state(
        r##"{"version":"1.0.0","children":[{
            "type":"rectangle","id":"shape","width":280,"height":240,
            "fill":[{"type":"solid","color":"#203040"},
                    {"type":"shader",
                     "sksl":"uniform shader under; uniform float gain; half4 main(float2 p) { return under.eval(p) * half(gain); }",
                     "uniforms":{"under":{"source":"previousFill"},"gain":0.75}}]
        }]}"##,
    );
    let before = shader(&state).clone();
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let focus = PropertyFocus::ShaderUniform(1, 0);
    assert_eq!(property_focus_initial(focus, &panel), "0.75");
    assert_eq!(
        panel.snapshot.fills[1]
            .shader
            .as_ref()
            .unwrap()
            .parameters
            .len(),
        2
    );
    edit(&mut state, focus, "0.5", |_| {
        panic!("scalar edits do not recompile SkSL")
    });
    let authored = shader(&state).clone();
    let uniforms = authored.uniforms.as_ref().unwrap();
    assert_eq!(uniforms["gain"], ShaderUniformValue::Float(0.5));
    assert_eq!(
        uniforms["under"],
        ShaderUniformValue::Texture(ShaderTexture::PreviousFill)
    );
    assert!(state.apply(EditorCommand::Undo));
    assert_eq!(shader(&state), &before);
    assert!(state.apply(EditorCommand::Redo));
    let reopened = selected_state(&serde_json::to_string(&state.doc).unwrap());
    assert_eq!(shader(&reopened), &authored);
}

#[test]
fn both_texture_stages_roundtrip_without_authorizing_an_image_or_reordering_effects() {
    use jian_ops_schema::style::PenEffect;

    let mut state = selected_state(
        r##"{"version":"1.1","children":[{
            "type":"rectangle","id":"shape","width":200,"height":120,
            "fill":[{"type":"shader","sksl":"uniform shader tex; half4 main(float2 p){return tex.eval(p);}",
            "uniforms":{"tex":{"source":"image","url":"./素材/原图.png"}}}],
            "effects":[{"type":"shader","preset":"ascii"},
            {"type":"shader","sksl":"uniform shader src; half4 main(float2 p){return src.eval(p);}",
            "uniforms":{"src":{"source":"object"}}},{"type":"blur","radius":3}]
        }]}"##,
    );
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let param = PropertyFocus::ShaderUniform(0, 0);
    let effect = PropertyFocus::ShaderEffectTexture(1, 0);
    assert_eq!(
        property_focus_initial(param, &panel),
        "Image: ./素材/原图.png"
    );
    assert_eq!(property_focus_initial(effect, &panel), "Object");
    let no_compile = |_: &str| panic!("texture edits do not compile SkSL");
    edit(&mut state, param, "Previous fill", no_compile);
    edit(&mut state, effect, "Previous fill", no_compile);
    assert!(state.editor_ui.shader_effect_notice.is_some());
    edit(&mut state, effect, "Backdrop", no_compile);
    assert!(state.editor_ui.shader_effect_notice.is_none());
    edit(
        &mut state,
        effect,
        "Image: ./素材/%E5%9B%BE.png",
        no_compile,
    );
    assert_eq!(state.project_images.len(), 0);
    let snapshot = state.doc.clone();
    assert!(state.apply(EditorCommand::Undo));
    let panel = PropertyPanel::for_selection(&state).unwrap();
    assert_eq!(property_focus_initial(effect, &panel), "Backdrop");
    assert!(state.apply(EditorCommand::Redo));
    let reopened = selected_state(&serde_json::to_string(&state.doc).unwrap());
    assert_eq!(reopened.doc, snapshot);
    let node = reopened.selected_node().unwrap();
    let [PenEffect::Shader(first), PenEffect::Shader(second), PenEffect::Blur(_)] =
        op_editor_core::fills::node_effects(node)
    else {
        panic!("effect order changed");
    };
    assert_eq!(first.preset.as_deref(), Some("ascii"));
    assert_eq!(
        second.uniforms.as_ref().unwrap()["src"],
        ShaderUniformValue::Texture(ShaderTexture::Image {
            url: "./素材/%E5%9B%BE.png".into()
        },)
    );
}
