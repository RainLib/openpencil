use super::*;
use op_editor_core::inner_shadow::ShaderColorFocus as Focus;
use op_editor_core::primary_gradient::{GradientField as Field, StopColorFormat as Format};

const PAPER: usize = 7;

fn authored_host(size: (f32, f32)) -> Host {
    let source = PROGRAM.replace(
        "uniform vec4 ink;",
        "uniform vec4 ink;\n/** @label Paper @default #004a25ff @color */\nuniform vec4 paper;",
    );
    let effect = |file: &str, ink: &str| {
        serde_json::json!({
            "type":"shader",
            "penShader":{"url":file,"glsl":&source},
            "uniforms":{"ink":ink,"paper":"#004a25ff","scene":"pencil:object","key_level":0.625}
        })
    };
    host_with_doc(
        size,
        serde_json::json!({"version":"1.0.0","children":[
            {"type":"rectangle","id":"r","width":100,"height":80,"effects":[
                effect("sibling.glsl","#dabfff"),effect("active.glsl","#57f7ffff")
            ]},
            {"type":"rectangle","id":"other","width":100,"height":80,"effects":[
                effect("other.glsl","#f9245f")
            ]}
        ]}),
        1,
    )
}

fn popup(host: &Host) -> shader_color::Popup {
    let layout = host.layout();
    shader_color::for_card(&host.state, layout, &shader_card::body(&host.state, layout)).unwrap()
}

fn component(host: &Host, control: Focus) -> Point2D {
    let picker = model::shader_color(&host.state).unwrap();
    center(popup(host).control(control, picker.format))
}

fn value(host: &Host, name: &str) -> String {
    Host::node(&host.tree(), Role::TextInput, name)
        .1
        .value()
        .unwrap()
        .to_owned()
}

fn ink(host: &Host) -> String {
    model::shader_parameter_draft(&host.state, INK).unwrap()
}

#[test]
fn shader_color_geometry_uses_measured_bounds_and_keeps_touch_actions_inside() {
    for (size, (x, y), (left, top)) in [
        ((1298.0, 900.0), (818.0, 741.0), (713.0, 439.0)),
        ((820.0, 760.0), (340.0, 603.0), (235.0, 301.0)),
    ] {
        let popup = shader_color::Popup::at(Rect::xywh(x, y, 16.0, 16.0), size).unwrap();
        assert_eq!(popup.frame, Rect::xywh(left, top, 226.0, 298.0));
        for (control, delta) in [
            (Focus::Plane, [13.0, 13.0, 200.0, 178.0]),
            (Focus::Hue, [13.0, 197.0, 200.0, 16.0]),
            (Focus::Pipette, [13.0, 225.0, 24.0, 24.0]),
            (Focus::Format, [43.0, 225.0, 60.0, 24.0]),
        ] {
            let [dx, dy, w, h] = delta;
            assert_eq!(
                popup.control(control, Format::Rgba),
                Rect::xywh(left + dx, top + dy, w, h)
            );
        }
        let last = popup.control(Focus::Input(2), Format::Rgba);
        assert!((last.origin.x - (left + 150.328)).abs() < 0.02);
        assert_eq!(last.origin.y, top + 261.0);
    }
    for height in [844.0, 300.0, 240.0] {
        let frame =
            shader_color::Popup::at(Rect::xywh(360.0, 10.0, 16.0, 16.0), (390.0, height)).unwrap();
        for r in [
            frame.frame,
            frame.menu(),
            frame.control(Focus::Input(2), Format::Rgba),
        ] {
            assert!(r.origin.x >= 8.0 && r.origin.y >= 8.0);
            assert!(r.origin.x + r.size.x <= 382.001 && r.origin.y + r.size.y <= height - 7.999);
        }
    }
}

#[test]
fn shader_color_swatch_formats_channels_enter_escape_and_scoped_undo_match_witness() {
    let mut host = authored_host((820.0, 760.0));
    let original = host.state.doc.clone();
    let swatch = at(&host, Element::Swatch(INK));
    let (swatch_id, _) = Host::node(&host.tree(), Role::Button, "Ink swatch");
    assert_eq!(
        accessibility::host_action(&mut host, swatch_id.0, true),
        Some(true)
    );
    assert!(
        model::shader_color(&host.state).is_none(),
        "focus is not activation"
    );
    host.key("Enter", false);
    let tree = host.tree();
    let (_, dlg) = Host::node(&tree, Role::Dialog, "RGBA");
    assert_eq!(dlg.bounds(), Some(ax_rect(popup(&host).frame)));
    assert_eq!(Host::node(&tree, Role::Button, "Eyedropper").0, tree.focus);
    for (channel, initial) in [("Red", "87"), ("Green", "247"), ("Blue", "255")] {
        assert_eq!(value(&host, channel), initial);
    }
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("Alpha")));
    host.key("Tab", false);
    assert_eq!(
        Host::node(&host.tree(), Role::ComboBox, "RGBA").0,
        host.tree().focus
    );
    host.key("Enter", false);
    let formats = host
        .tree()
        .nodes
        .into_iter()
        .filter_map(|(_, n)| {
            (n.role() == Role::ListBoxOption).then(|| n.label().unwrap().to_owned())
        })
        .collect::<Vec<_>>();
    assert_eq!(formats, ["RGBA", "HEX", "CSS", "HSL"]);
    host.key("Escape", false);
    assert_eq!(model::index(&host.state), Some(1));
    assert!(model::shader_color(&host.state).is_none());

    host.click(swatch);
    let (discarded, _) = Host::node(&host.tree(), Role::TextInput, "Red");
    let red = component(&host, Focus::Input(0));
    host.click(red);
    host.state.ui.property_input.set_text("30");
    assert_eq!(value(&host, "Red"), "30");
    assert_eq!(ink(&host), "#57f7ffff");
    host.key("Escape", false);
    assert_eq!(host.state.doc, original);
    assert!(host.state.history.past.is_empty());

    host.click(swatch);
    assert_eq!(
        accessibility::host_action(&mut host, discarded.0, true),
        Some(false),
        "closing and reopening retires the old AX field without a revision"
    );
    let (red, _) = Host::node(&host.tree(), Role::TextInput, "Red");
    assert_eq!(
        accessibility::host_action(&mut host, red.0, true),
        Some(true)
    );
    assert!(host.state.ui.property_input.is_select_all());
    host.state.ui.property_input.set_text("30");
    host.key("Enter", false);
    assert_eq!(ink(&host), "#1ff8ff");
    assert_eq!(
        [
            value(&host, "Red"),
            value(&host, "Green"),
            value(&host, "Blue")
        ],
        ["31", "248", "255"]
    );
    assert_eq!(host.state.history.past.len(), 1);
    assert_eq!(
        accessibility::host_action(&mut host, red.0, true),
        Some(false),
        "revision-scoped input retired"
    );
    assert_eq!(value(&host, "Red"), "31");
    let mut expected = serde_json::to_value(&original).unwrap();
    expected["children"][0]["effects"][1]["uniforms"]["ink"] = serde_json::json!("#1ff8ff");
    assert_eq!(serde_json::to_value(&host.state.doc).unwrap(), expected);
    host.key("Escape", false);
    assert!(host.state.undo());
    assert_eq!(host.state.doc, original);
    assert_eq!(model::index(&host.state), Some(1));

    let paper = at(&host, Element::Swatch(PAPER));
    host.click(paper);
    assert_eq!(value(&host, "Green"), "74");
    host.click(paper);
    assert!(model::shader_color(&host.state).is_none());
    assert_eq!(host.state.doc, original);
}

#[test]
fn shader_color_overlap_drags_are_provisional_and_never_retarget_another_uniform() {
    let mut host = authored_host((1298.0, 900.0));
    let initial = host.state.doc.clone();
    let swatch = at(&host, Element::Swatch(INK));
    host.click(swatch);
    let plane = popup(&host).control(Focus::Plane, Format::Rgba);
    let point = Point2D::new(plane.origin.x + plane.size.x - 30.0, plane.origin.y + 80.0);
    assert!(host.layout().bounds.contains(point));
    assert!(shader_covers_chrome(&host.state, host.size, point, 40));
    host.down(point);
    assert_eq!(
        model::shader_color_dragging(&host.state),
        Some(op_editor_core::ui_draft::ColorPickerDrag::SvBox)
    );
    assert!(model::shader_control_preview(&host.state).is_some());
    assert_eq!(host.state.doc, initial);
    assert_eq!(host.state.ui.property_focus, None);
    assert_eq!(
        move_shader_gesture(&mut host, point + Point2D::splat(12.0)),
        Some(true)
    );
    assert!(finish_shader_gesture(&mut host));
    let changed = ink(&host);
    assert_ne!(changed, "#57f7ffff");
    assert_eq!(host.state.history.past.len(), 1);
    let hue = component(&host, Focus::Hue);
    host.click(hue + Point2D::new(45.0, 0.0));
    assert_eq!(host.state.history.past.len(), 2);
    assert!(!model::set_shader_color_field(
        &mut host.state,
        0,
        Field::Red(INK),
        "11"
    ));
    assert!(!model::set_shader_color_field(
        &mut host.state,
        1,
        Field::Red(PAPER),
        "11"
    ));

    let p = component(&host, Focus::Plane);
    host.down(p);
    let after = host.state.doc.clone();
    host.state
        .set_single_selection(op_editor_core::NodeId::new("other"));
    assert!(model::open(&mut host.state, 0));
    assert!(!finish_shader_gesture(&mut host));
    assert!(!model::set_shader_color_field(
        &mut host.state,
        1,
        Field::Red(INK),
        "11"
    ));
    assert_eq!(host.state.doc, after);
    let mut expected = serde_json::to_value(&initial).unwrap();
    let actual = serde_json::to_value(&after).unwrap();
    expected["children"][0]["effects"][1]["uniforms"]["ink"] =
        actual["children"][0]["effects"][1]["uniforms"]["ink"].clone();
    assert_eq!(actual, expected);
}

#[test]
fn shader_color_alternate_formats_share_one_draft_path_and_keep_typed_alpha() {
    let mut host = authored_host((1298.0, 900.0));
    let swatch = at(&host, Element::Swatch(INK));
    host.click(swatch);
    for (option, field, text, after) in [
        ("HEX", "HEX color", "10306080", Some("#10306080")),
        (
            "CSS",
            "CSS color",
            "rgba(44, 55, 66, 0.5)",
            Some("#2c374280"),
        ),
        ("HSL", "Hue channel", "127", None),
    ] {
        let format = component(&host, Focus::Format);
        host.click(format);
        let (id, _) = Host::node(&host.tree(), Role::ListBoxOption, option);
        assert_eq!(
            accessibility::host_action(&mut host, id.0, false),
            Some(true)
        );
        let (input, _) = Host::node(&host.tree(), Role::TextInput, field);
        assert_eq!(
            accessibility::host_action(&mut host, input.0, true),
            Some(true)
        );
        let before = ink(&host);
        host.state.ui.property_input.set_text(text);
        assert_eq!(ink(&host), before);
        host.key("Enter", false);
        if let Some(after) = after {
            assert_eq!(ink(&host), after);
        } else {
            assert_ne!(ink(&host), before);
            assert!(ink(&host).ends_with("80"));
        }
    }
    assert_eq!(host.state.history.past.len(), 3);
}
