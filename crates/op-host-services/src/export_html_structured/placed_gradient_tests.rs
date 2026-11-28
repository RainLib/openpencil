use super::*;

#[test]
fn placed_gradient_projects_to_css_direction_and_stop_positions() {
    use jian_ops_schema::style::LinearBoxGeometry;
    use op_editor_ui::layout_scene::LinearBoxGradient;

    let mut node = SceneNode::leaf("g", NodeKind::Rect);
    node.bounds = Rect::xywh(10.0, 20.0, 100.0, 50.0);
    node.fill_type = SceneFillType::LinearGradient;
    node.gradient = Some(SceneGradient::BoxLinear {
        ramp: LinearBoxGradient {
            angle_deg: 135.0,
            geometry: LinearBoxGeometry {
                center: [0.5, 0.5],
                length: 2.0_f64.sqrt(),
            },
        },
        opacity: 0.5,
        stops: vec![
            SceneGradientStop {
                offset: 0.375,
                color: Color::RED,
            },
            SceneGradientStop {
                offset: 1.0,
                color: Color::BLUE,
            },
        ],
    });
    let body = body_of(board(vec![node]));
    assert!(body.contains("background-image:linear-gradient(153.43494882deg in srgb,rgba(255,0,0,0.5) 37.50000000%,rgba(0,0,255,0.5) 100.00000000%)"), "{body}");
}
