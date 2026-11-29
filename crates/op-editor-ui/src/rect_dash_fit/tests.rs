use super::*;
use crate::layout_scene::SceneStroke;

fn box_node(w: f32, h: f32, radius: f32) -> SceneNode {
    let mut node = SceneNode::leaf("box", NodeKind::Rect);
    node.bounds = Rect::xywh(370.0, 250.0, w, h);
    node.corner_radius = radius;
    node.stroke = Some(SceneStroke {
        color: Color::RED,
        width: 6.0,
        align: SceneStrokeAlign::Center,
        sides: None,
    });
    node.stroke_pattern = StrokePattern::new(
        &[17.0, 10.0],
        0.0,
        PathStrokeCap::Butt,
        PathStrokeJoin::Miter,
    )
    .map(opt_in);
    node
}

fn opt_in(style: StrokePattern) -> StrokePattern {
    style.with_placement(PathDashPlacement::BoxSideFit)
}

fn pair(s: &str) -> [f32; 2] {
    let mut s = s.split_whitespace();
    [
        s.next().unwrap().parse().unwrap(),
        s.next().unwrap().parse().unwrap(),
    ]
}

fn straight_runs(d: &str, axis: usize, cross: f32) -> Vec<[f32; 2]> {
    let mut runs: Vec<_> = d
        .split('M')
        .skip(1)
        .filter(|dash| !dash.contains('A') && dash.matches('L').count() == 1)
        .filter_map(|dash| {
            let (from, to) = dash.split_once('L')?;
            let [from, to] = [pair(from), pair(to)];
            (from[1 - axis] == cross && to[1 - axis] == cross)
                .then_some([from[axis].min(to[axis]), from[axis].max(to[axis])])
        })
        .collect();
    runs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    runs
}

fn assert_runs(actual: &[[f32; 2]], observed: &[[f32; 2]], origin: f32, pitch: f32) {
    assert_eq!(actual.len(), observed.len());
    for (actual, observed) in actual.iter().zip(observed) {
        for (a, b) in actual.iter().zip(observed) {
            // The capture reads fully colored device pixels at 2× DPR.
            assert!((origin + a - b).abs() <= 0.5, "{} vs {b}", origin + a);
        }
    }
    let first = actual.first().unwrap();
    let last = actual.last().unwrap();
    let mean_pitch = (last[0] + last[1] - first[0] - first[1]) / (2 * (actual.len() - 1)) as f32;
    assert!((mean_pitch - pitch).abs() <= 0.2, "{mean_pitch} vs {pitch}");
}

#[test]
fn measured_side_pitches_and_complete_runs_at_both_sizes_and_radius_13() {
    // Complete top and right runs from R262 rect/receipt.json. Partial runs
    // touching a corner or the straight-edge scan margin are excluded.
    for (w, h, radius, intervals, pitch, top, right) in [
        (
            137.0,
            91.0,
            0.0,
            [5, 3],
            [27.33, 30.50],
            &[
                [389.0, 406.0],
                [416.5, 433.0],
                [444.0, 460.5],
                [471.0, 488.0],
            ][..],
            &[[271.0, 289.5], [301.5, 320.0]][..],
        ),
        (
            154.0,
            103.0,
            0.0,
            [6, 4],
            [25.63, 25.75],
            &[
                [388.0, 403.5],
                [413.5, 429.0],
                [439.0, 455.0],
                [465.0, 480.5],
                [490.5, 506.0],
            ],
            &[[268.0, 283.5], [293.5, 309.5], [319.5, 335.0]],
        ),
        (
            154.0,
            103.0,
            13.0,
            [5, 4],
            [29.67, 24.50],
            &[
                [393.5, 411.5],
                [423.0, 441.5],
                [452.5, 471.0],
                [482.5, 500.5],
            ],
            &[[269.5, 284.5], [294.0, 309.0], [318.5, 333.5]],
        ),
    ] {
        let fit = FittedRectStroke::for_opted_in_box(&box_node(w, h, radius)).unwrap();
        let d = &fit.path.d;
        let horizontal = straight_runs(d, 0, 0.0);
        let vertical = straight_runs(d, 1, w);
        assert_eq!([horizontal.len() + 1, vertical.len() + 1], intervals);
        assert_eq!(d.matches('M').count(), 2 * (intervals[0] + intervals[1]));
        assert_runs(&horizontal, top, 370.0, pitch[0]);
        assert_runs(&vertical, right, 250.0, pitch[1]);
        assert_eq!(horizontal, straight_runs(d, 0, h));
        assert_eq!(vertical, straight_runs(d, 1, 0.0));
    }
}

#[test]
fn a_sharp_corner_keeps_both_legs_in_one_subpath_even_at_the_wrap() {
    let fit = FittedRectStroke::for_opted_in_box(&box_node(154.0, 103.0, 0.0)).unwrap();
    let d = &fit.path.d;
    assert_eq!(fit.path.bounds, [0.0, 0.0, 154.0, 103.0]);
    for (index, vertex) in ["0 0", "154 0", "154 103", "0 103"].into_iter().enumerate() {
        let corner = d.split('M').nth(1 + [0, 6, 10, 16][index]).unwrap();
        let (start, legs) = corner.split_once('L').unwrap();
        let (mid, end) = legs.split_once('L').unwrap();
        assert_eq!(mid, vertex);
        assert!(!end.contains('L'));
        assert_ne!(pair(start), pair(mid));
        assert_ne!(pair(mid), pair(end));
    }
    assert!(!d.contains('Z'));
}

#[test]
fn rounded_corner_is_one_sub_arc_or_a_tangent_line_arc_line() {
    let fitted =
        |radius| FittedRectStroke::for_opted_in_box(&box_node(154.0, 103.0, radius)).unwrap();
    let rounded = fitted(13.0);
    let d = &rounded.path.d;
    for corner in d.split('M').skip(1).filter(|part| part.contains('A')) {
        assert_eq!(corner.matches('A').count(), 1);
        assert!(!corner.contains('L'));
    }
    assert_eq!(d.matches('A').count(), 4);
    let top_right = d.split('M').nth(6).unwrap();
    let (start, end) = top_right.split_once("A13 13 0 0 1 ").unwrap();
    let [start, end] = [pair(start), pair(end)];
    for [x, y] in [start, end] {
        assert!(((x - 141.0).hypot(y - 13.0) - 13.0).abs() < 0.0001);
    }
    assert!(start[1] < 13.0 - 13.0 * std::f32::consts::FRAC_1_SQRT_2);
    assert!(end[1] > 13.0 - 13.0 * std::f32::consts::FRAC_1_SQRT_2);

    let tighter = fitted(8.0);
    assert_eq!(tighter.path.d.matches('A').count(), 4);
    for dash in tighter
        .path
        .d
        .split('M')
        .skip(1)
        .filter(|part| part.contains('A'))
    {
        let (incoming, outgoing) = dash.split_once('A').unwrap();
        assert_eq!(incoming.matches('L').count(), 1);
        assert_eq!(outgoing.matches('L').count(), 1);
    }
}

#[test]
fn svg_and_painter_share_exact_dashes_and_keep_inset_tight_bounds_in_place() {
    // A small box with a short dash paints only near its four corners. The
    // backend must not expand their mid-arc positions to the full box.
    let mut node = box_node(40.0, 40.0, 20.0);
    node.kind = NodeKind::Frame;
    node.stroke_pattern = StrokePattern::new(
        &[1.0, 30.0],
        0.0,
        PathStrokeCap::Butt,
        PathStrokeJoin::Miter,
    )
    .map(opt_in);
    let fit = FittedRectStroke::for_opted_in_box(&node).unwrap();
    let [l, t, r, b] = fit.path.bounds;
    assert!(l > 0.0 && t > 0.0 && r < 40.0 && b < 40.0);
    let mut color = Color::RED;
    color.a = 0.5;
    let origin = node.bounds.origin;
    let req = fit.painter_path(origin, 2.5, color).unwrap();
    assert_eq!(
        req.rect,
        Rect::xywh(
            origin.x + l * 2.5,
            origin.y + t * 2.5,
            (r - l) * 2.5,
            (b - t) * 2.5
        )
    );
    assert_eq!(req.width, 15.0);
    assert_eq!(req.color, color);
    assert!(req.pattern.intervals().is_empty());
    assert_eq!(req.pattern.cap, PathStrokeCap::Butt);
    assert_eq!(req.pattern.join, PathStrokeJoin::Miter);
    let mut svg = String::new();
    fit.append_svg_stroke(&mut svg, origin, color);
    assert!(svg.starts_with(&format!(r#"<path d="{}" "#, req.d)));
    assert!(svg.contains(r#"transform="translate(370 250)" fill="none""#));
    assert!(svg.contains(
        r#"stroke-width="6" stroke-opacity="0.5" stroke-linecap="butt" stroke-linejoin="miter""#
    ));
    assert!(!svg.contains("stroke-dash"));
}

#[test]
fn unsupported_stroke_styles_and_degenerate_geometry_do_not_prepare() {
    let fit = FittedRectStroke::for_opted_in_box;
    let mut node = box_node(154.0, 103.0, 13.0);
    for (intervals, phase, cap, join) in [
        (
            &[17.0, 10.0][..],
            3.0,
            PathStrokeCap::Butt,
            PathStrokeJoin::Miter,
        ),
        (
            &[17.0, 10.0],
            0.0,
            PathStrokeCap::Round,
            PathStrokeJoin::Miter,
        ),
        (
            &[17.0, 10.0],
            0.0,
            PathStrokeCap::Butt,
            PathStrokeJoin::Bevel,
        ),
        (
            &[17.0, 10.0, 3.0, 2.0],
            0.0,
            PathStrokeCap::Butt,
            PathStrokeJoin::Miter,
        ),
        (
            &[17.0, 0.0],
            0.0,
            PathStrokeCap::Butt,
            PathStrokeJoin::Miter,
        ),
    ] {
        node.stroke_pattern = StrokePattern::new(intervals, phase, cap, join).map(opt_in);
        assert!(fit(&node).is_none());
    }
    let mut node = box_node(154.0, 103.0, 13.0);
    node.stroke.as_mut().unwrap().sides = Some([4.0, 5.0, 6.0, 6.0]);
    assert!(fit(&node).is_none());
    node.stroke.as_mut().unwrap().sides = None;
    node.stroke.as_mut().unwrap().align = SceneStrokeAlign::Inside;
    assert!(fit(&node).is_none());
    node.stroke.as_mut().unwrap().align = SceneStrokeAlign::Center;
    node.corner_radii = Some([13.0, 10.0, 13.0, 13.0]);
    assert!(fit(&node).is_none());
    assert!(fit(&box_node(0.0, 103.0, 0.0)).is_none());
    assert!(fit(&box_node(154.0, f32::NAN, 0.0)).is_none());
    assert!(fit(&box_node(154.0, 103.0, f32::NAN)).is_none());
    assert!(fit(&box_node(2_000_000.0, 103.0, 0.0)).is_none());
    assert_eq!(
        fit(&box_node(80.0, 40.0, 20.0)).unwrap().path.d,
        fit(&box_node(80.0, 40.0, 500.0)).unwrap().path.d
    );
}

#[test]
fn svg_appearance_import_keeps_the_editable_rect_and_continuous_phase() {
    use crate::svg_export::serialize_editor_file_svg;
    use jian_ops_schema::node::PenNode;
    use op_editor_core::{EditorState, NodeId, PenNodeExt};

    for (offset, phase) in [
        ("", None),
        (r#" stroke-dashoffset="0""#, Some(0.0)),
        (r#" stroke-dashoffset="3""#, Some(3.0)),
    ] {
        let input = format!(
            r##"<svg width="200" height="200" xmlns="http://www.w3.org/2000/svg">
            <rect width="154" height="103" rx="13" fill="none" stroke="#f24919"
                stroke-width="6" stroke-dasharray="17 10"{offset}/></svg>"##
        );
        let mut state = EditorState::new();
        state.editor_ui.workspace.visible = false;
        assert_eq!(
            state.import_svg_named(&mut 1, &input, (0.0, 0.0), Some("external.svg")),
            1
        );
        let node = &state.active_children()[0].children().unwrap()[0];
        let PenNode::Rectangle(rect) = node else {
            panic!("external rectangle should stay editable");
        };
        assert_eq!(
            (node.width_px(), node.height_px()),
            (Some(154.0), Some(103.0))
        );
        let stroke = rect.container.stroke.as_ref().unwrap();
        assert_eq!(stroke.dash_offset, phase);
        assert!(stroke.dash_placement.is_none());
        let id = NodeId::new(node.id_str());
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
        let projected = scene.active_page().unwrap().find(id.as_str()).unwrap();
        assert!(FittedRectStroke::for_opted_in_box(projected).is_none());
        state.set_single_selection(id);
        let svg =
            serialize_editor_file_svg(&state, scene, |_| panic!("vector stroke was rasterized"))
                .unwrap();
        assert!(svg.contains("<rect"), "{svg}");
        assert!(svg.contains(r#"width="154" height="103" rx="13""#), "{svg}");
        assert!(svg.contains(r#"stroke-dasharray="17 10""#), "{svg}");
        if phase.is_some_and(|offset| offset != 0.0) {
            assert!(svg.contains(r#"stroke-dashoffset="3""#), "{svg}");
        } else {
            assert!(!svg.contains("stroke-dashoffset"), "{svg}");
        }
        assert!(!svg.contains("<path") && !svg.contains("<image"), "{svg}");
    }
}
