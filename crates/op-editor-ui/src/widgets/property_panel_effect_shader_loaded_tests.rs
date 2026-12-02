//! Reflect a small authored program through the real card owner and draft.

use super::*;
use accesskit::Toggled;
use op_editor_core::inner_shadow::ShaderTextureMode as Mode;
use shader_geometry::Part;

#[path = "property_panel_effect_shader_color_tests.rs"]
mod color;
#[path = "property_panel_effect_shader_image_tests.rs"]
mod image;
#[path = "property_panel_effect_shader_range_tests.rs"]
mod range;

// The typed R197 witness's sampler/boolean/integer model, with additional
// original declarations for the numeric, colour, vector and clock branches.
const PROGRAM: &str = r#"#version 100
precision highp float;
/** @resolution */
uniform vec2 dims;
/** @label Scene @backdrop */
uniform sampler2D scene;
/** @label Rows @default 68.08 @range 16, 140 */
uniform float rows;
/** @label Key @default 1 @range 0, 1 */
uniform float key_level;
/** @time */
uniform float clock;
/** @label Gate @default false */
uniform bool gate;
/** @label Steps @default 1 */
uniform int steps;
/** @label Offset @default 0.1, 0.2 */
uniform vec2 offset;
/** @label Ink @default #57f7ffff @color */
uniform vec4 ink;
void main() {
    vec2 uv = (gl_FragCoord.xy + offset) / dims;
    vec4 src = texture2D(scene, uv);
    float amount = gate ? float(steps) / rows : 0.0;
    gl_FragColor = vec4(src.r * key_level + amount, ink.g, fract(clock), ink.a);
}"#;

const SAMPLER: usize = 0;
const ROWS: usize = 1;
const KEY: usize = 2;
const GATE: usize = 3;
const STEPS: usize = 4;
const OFFSET: usize = 5;
const INK: usize = 6;

fn host(size: (f32, f32)) -> Host {
    let doc = serde_json::json!({
        "version": "1.0.0", "children": [{ "type": "rectangle", "id": "r",
            "width": 100, "height": 80, "effects": [{ "type": "shader", "penShader": {
                "url": "shaders/controls.glsl", "glsl": PROGRAM
            }}]
        }]
    });
    host_with_doc(size, doc, 0)
}

fn host_with_doc(size: (f32, f32), doc: serde_json::Value, effect: usize) -> Host {
    let mut host = Host::new(size);
    host.state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    host.state.editor_ui.home.hide();
    host.state.editor_ui.workspace.enter_professional();
    host.state.editor_ui.locale = op_i18n::Locale::EnUs;
    host.state
        .set_single_selection(op_editor_core::NodeId::new("r"));
    host.state.sync_inspector_viewport(size.0);
    assert!(model::open(&mut host.state, effect));
    reveal(&mut host.state, size);
    assert!(!host.layout().empty_shader);
    host
}

fn at(host: &Host, element: Element) -> Point2D {
    center(
        shader_card::body(&host.state, host.layout())
            .visible(element)
            .expect("control is visible"),
    )
}

fn click(host: &mut Host, element: Element) {
    let view = shader_card::body(&host.state, host.layout());
    let point = shader_range::number_rect(&view, element).map_or_else(|| at(host, element), center);
    host.click(point);
}

#[test]
fn loaded_shader_parameters_follow_reflection_and_share_ax_geometry() {
    for size in [(1298.0, 900.0), (820.0, 760.0)] {
        let host = host(size);
        let view = shader_card::body(&host.state, host.layout());
        let labels: Vec<_> = view
            .elements()
            .iter()
            .filter_map(|&el| {
                matches!(el, Element::Parameter(_, Part::Value))
                    .then(|| el.label(&host.state, &view))
            })
            .collect();
        assert_eq!(labels, ["Rows", "Key", "Gate", "Steps", "Offset", "Ink"]);
        assert!(!view
            .elements()
            .iter()
            .any(|el| matches!(el, Element::Suggestion(_) | Element::Gallery)));
        let tree = host.tree();
        let (_, source) = Host::node(&tree, Role::TextInput, "Shader path or URL");
        assert_eq!(source.value(), Some("shaders/controls.glsl"));
        let (_, used) = Host::node(&tree, Role::Label, "controls.glsl");
        assert!(!used.supports_action(Action::Click));
        let all = [
            (ROWS, "Rows", Role::TextInput),
            (KEY, "Key", Role::TextInput),
            (GATE, "Gate", Role::Switch),
            (STEPS, "Steps", Role::TextInput),
            (OFFSET, "Offset", Role::TextInput),
            (INK, "Ink", Role::TextInput),
        ];
        for (i, label, role) in all {
            let (_, node) = Host::node(&tree, role, label);
            let element = Element::Parameter(i, Part::Value);
            let bounds = if let Some(number) = shader_range::number_rect(&view, element) {
                view.visible_box(number)
            } else {
                view.visible(element)
            };
            assert_eq!(node.bounds(), bounds.map(ax_rect));
            assert!(node.supports_action(Action::Focus));
            assert!(node.supports_action(Action::Click));
        }
        assert!(!tree
            .nodes
            .iter()
            .any(|(_, n)| matches!(n.label(), Some("dims" | "clock"))));
        let panel = PropertyPanel::for_selection(&host.state).unwrap();
        let mut capture = CaptureBackend::default();
        paint(
            &mut PaintCx {
                backend: &mut capture,
            },
            &host.state,
            &panel,
            host.rail(),
            size,
        );
        assert!(capture.texts.iter().any(|(v, _)| v == "57F7FF"));
    }
}

#[test]
fn loaded_shader_parameter_rows_select_exact_draft_and_commit_on_enter_or_tab() {
    let mut host = host((1298.0, 900.0));
    let untouched = host.state.doc.clone();
    click(&mut host, Element::Parameter(ROWS, Part::Value));
    assert_eq!(host.state.ui.property_input.text(), "68.08");
    host.key("Enter", false);
    assert_eq!(
        host.state.doc, untouched,
        "unchanged blur must not quantize the reflected value"
    );
    click(&mut host, Element::Parameter(ROWS, Part::Value));
    assert_eq!(
        host.state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectParameter(0, ROWS))
    );
    assert!(host.state.ui.property_input.is_select_all());
    assert_eq!(host.state.ui.property_input.text(), "68.08");
    host.state.ui.property_input.set_text("34");
    assert_eq!(
        model::shader_parameter_draft(&host.state, ROWS).as_deref(),
        Some("68.08")
    );
    host.key("Tab", false);
    assert_eq!(
        model::shader_parameter_draft(&host.state, ROWS).as_deref(),
        Some("34")
    );
    assert_eq!(
        host.state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectParameter(0, KEY))
    );
    assert!(host.state.ui.property_input.is_select_all());
    host.state.ui.property_input.set_text("0.35");
    host.key("Enter", false);
    assert_eq!(
        model::shader_parameter_draft(&host.state, KEY).as_deref(),
        Some("0.35")
    );
    assert_eq!(host.state.ui.property_focus, None);

    click(&mut host, Element::Parameter(INK, Part::Value));
    assert_eq!(host.state.ui.property_input.text(), "#57f7ffff");
    host.state.ui.property_input.set_text("6bd3e480");
    host.key("Enter", false);
    assert_eq!(
        model::shader_parameter_draft(&host.state, INK).as_deref(),
        Some("#6bd3e480")
    );
    click(&mut host, Element::Parameter(OFFSET, Part::Value));
    host.state.ui.property_input.set_text("0.3, 0.7");
    host.key("Escape", false);
    assert_eq!(
        model::shader_parameter_draft(&host.state, OFFSET).as_deref(),
        Some("0.1, 0.2")
    );
    assert_eq!(model::index(&host.state), Some(0));
}

#[test]
fn loaded_shader_texture_and_boolean_use_guarded_real_edits() {
    let mut host = host((1298.0, 900.0));
    let (object, _) = Host::node(&host.tree(), Role::Button, "Object");
    assert_eq!(
        accessibility::host_action(&mut host, object.0, false),
        Some(true)
    );
    assert_eq!(
        model::shader_texture_mode(&host.state, SAMPLER),
        Some(Mode::Object)
    );
    let tree = host.tree();
    let (_, active) = Host::node(&tree, Role::Button, "Object");
    assert_eq!(active.toggled(), Some(Toggled::True));
    assert_eq!(
        accessibility::host_action(&mut host, object.0, false),
        Some(false),
        "revision-scoped AX id retired"
    );

    click(
        &mut host,
        Element::Parameter(SAMPLER, Part::Mode(Mode::Image)),
    );
    let (path, _) = Host::node(&host.tree(), Role::TextInput, "Image path or URL");
    assert_eq!(
        accessibility::host_action(&mut host, path.0, true),
        Some(true)
    );
    host.state
        .ui
        .property_input
        .set_text("images/reference.png");
    host.key("Enter", false);
    assert_eq!(
        model::shader_texture_mode(&host.state, SAMPLER),
        Some(Mode::Image)
    );
    assert_eq!(
        model::shader_parameter_draft(&host.state, SAMPLER).as_deref(),
        Some("images/reference.png")
    );

    let (gate, _) = Host::node(&host.tree(), Role::Switch, "Gate");
    assert_eq!(
        accessibility::host_action(&mut host, gate.0, true),
        Some(true)
    );
    assert_eq!(
        model::shader_parameter_draft(&host.state, GATE).as_deref(),
        Some("false")
    );
    host.key(" ", false);
    assert_eq!(
        model::shader_parameter_draft(&host.state, GATE).as_deref(),
        Some("true")
    );
    assert_eq!(
        model::shader_parameter_draft(&host.state, STEPS).as_deref(),
        Some("1")
    );
}

#[test]
fn loaded_shader_claims_covered_chrome_before_the_base_rail() {
    let mut host = host((820.0, 510.0));
    host.state.editor_ui.sidebar_open = false;
    let layout = host.layout();
    let title = center(layout.trigger());
    assert!(title.y < crate::widgets::TOP_BAR_HEIGHT);
    assert!(shader_covers_chrome(&host.state, host.size, title, 40));
    assert!(!host.press_editor_rail(None, title, host.size, false));
    assert!(host.press_editor_rail(None, title, host.size, true));
    assert!(type_picker::open_menu(&host.state, layout).is_some());
    type_picker::set(&mut host.state, Picker::Idle);

    let bottom = Point2D::new(
        center(layout.bounds).x,
        layout.bounds.origin.y + layout.bounds.size.y - 10.0,
    );
    let composer = crate::widgets::editor_workspace::canvas_composer_rect(
        &host.state,
        host.size.0,
        host.size.1,
    )
    .unwrap();
    assert!(composer.contains(bottom));
    assert!(host.press_editor_rail(None, bottom, host.size, true));
    assert_eq!(model::kind(&host.state), Some(Kind::Shader));
    assert!(!host.state.chat.focused);
}

#[test]
fn loaded_shader_scroll_and_shift_tab_reveal_only_real_controls() {
    let mut host = host((820.0, 760.0));
    let rail = Rect::xywh(591.0, 52.0, 221.0, 330.0);
    let row = Rect::xywh(605.0, 310.0, 140.0, 24.0);
    let short = Layout::new(rail, row, (820.0, 390.0), None, Kind::Shader, false).unwrap();
    let short = shader_loaded::fit(&host.state, short, row);
    let ink = Element::Parameter(INK, Part::Value);
    let first = shader_card::body(&host.state, short);
    assert!(first.max_scroll() > 0.0 && first.visible(ink).is_none());
    let start = host.state.doc.clone();
    assert!(shader_card::tab(&mut host, short, true));
    let last = shader_card::body(&host.state, short);
    assert_eq!(last.visible(ink), Some(last.control(ink)));
    assert_eq!(
        host.state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectParameter(0, INK))
    );
    assert_eq!(host.state.doc, start);
}
