use super::*;
use crate::layout_scene::{BlurEffect, Effect, MaskType, ScenePage};
use crate::svg_export::{serialize_active_page_svg, serialize_node_svg};

const SOURCE_PNG: &[u8] =
    include_bytes!("../../../op-render-export/tests/fixtures/r30-svg-file/素材/定位.png");

fn scene(children: Vec<SceneNode>) -> LayoutScene {
    LayoutScene {
        pages: vec![ScenePage {
            id: "page".into(),
            name: "Page".into(),
            children,
        }],
        active_page_index: 0,
    }
}

fn plain_vector() -> SceneNode {
    let mut node = SceneNode::leaf("vector", NodeKind::Path);
    node.bounds = Rect::xywh(0.0, 0.0, 40.0, 30.0);
    node.fill = Some(crate::Color::WHITE);
    node.svg_path = Some("M 0 0 L 40 30 L 0 30 Z".into());
    node
}

fn image(src: &str) -> SceneNode {
    let mut node = SceneNode::leaf("picture", NodeKind::Rect);
    node.bounds = Rect::xywh(60.0, 20.0, 64.0, 40.0);
    node.fill_type = SceneFillType::Image;
    node.fill_layers.push(SceneFillLayer::Image {
        src: src.into(),
        src_id: stable_image_source_id(src),
        fit: SceneImageFit::Fill,
        transform: None,
        original_size: None,
        tile_scale: 1.0,
        adjustments: Default::default(),
        opacity: 0.75,
        blend_mode: ImageBlendMode::Normal,
    });
    node
}

fn src() -> String {
    format!("{PNG_PREFIX}{}", STANDARD.encode(SOURCE_PNG))
}

#[test]
fn plain_geometry_keeps_existing_file_bytes_and_never_calls_renderer() {
    let scene = scene(vec![plain_vector()]);
    let expected = serialize_active_page_svg(&scene).unwrap();
    let actual = serialize_file_svg(scene, None, |_| panic!("no raster candidate")).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn embeds_local_patch_and_retains_vector_paint_order() {
    let scene = scene(vec![image(&src()), plain_vector()]);
    let mut calls = 0;
    let svg = serialize_file_svg(scene.clone(), None, |patch| {
        assert_eq!(patch.node.id, "picture");
        assert_eq!(patch.bounds, Rect::xywh(60.0, 20.0, 64.0, 40.0));
        assert_eq!(patch.size, (64, 40));
        assert_eq!(patch.png, SOURCE_PNG);
        calls += 1;
        Ok(patch.png.to_vec())
    })
    .unwrap();
    assert_eq!(calls, 1);
    assert!(svg.contains("<image id=\"picture\" x=\"60\" y=\"20\" width=\"64\" height=\"40\""));
    assert_eq!(svg.matches(PNG_PREFIX).count(), 1);
    assert!(svg.find("<path").unwrap() < svg.find("<image").unwrap());
    assert!(!serialize_active_page_svg(&scene)
        .unwrap()
        .contains("<image"));
    let vector_only =
        serialize_file_svg(scene, Some("vector"), |_| panic!("outside selection")).unwrap();
    assert!(!vector_only.contains(PNG_PREFIX));
}

#[test]
fn refuses_missing_remote_corrupt_or_oversized_input() {
    for href in [
        "./素材/定位.png",
        "https://example.invalid/p.png",
        "data:image/png;base64,aGVsbG8=",
    ] {
        assert_eq!(
            serialize_file_svg(scene(vec![image(href)]), None, |_| panic!("bad input")),
            Err(SvgExportError::FileImageUnavailable("picture".into()))
        );
    }
    let mut large = image(&src());
    large.bounds.size.x = 4097.0;
    assert_eq!(
        serialize_file_svg(scene(vec![large]), None, |_| panic!("bad size")),
        Err(SvgExportError::FileBitmapLimit("picture".into()))
    );
}

#[test]
fn refuses_backdrop_and_sibling_mask_in_selected_scope() {
    let mut affected = plain_vector();
    affected
        .effects
        .push(Effect::BackgroundBlur { radius: 8.0 });
    assert!(matches!(
        serialize_file_svg(scene(vec![affected]), None, |_| panic!("backdrop")),
        Err(SvgExportError::FileLayerUnsupported {
            reason: "backdrop sampling",
            ..
        })
    ));
    let mut mask = plain_vector();
    mask.id = "mask".into();
    mask.mask_type = Some(MaskType::Alpha);
    let masked = scene(vec![image(&src()), mask, plain_vector()]);
    assert_eq!(
        serialize_file_svg(masked.clone(), Some("picture"), |_| panic!("masked")),
        Err(SvgExportError::SiblingMaskUnsupported("mask".into()))
    );
    assert!(serialize_file_svg(masked, Some("vector"), |_| panic!("unmasked vector")).is_ok());
}

#[test]
fn incomplete_patch_fails_instead_of_exporting_vector_fallback() {
    assert_eq!(
        serialize_file_svg(scene(vec![image(&src()), plain_vector()]), None, |_| Ok(
            vec![]
        )),
        Err(SvgExportError::FileRasterFailed("picture".into()))
    );
}

#[test]
fn invisible_tiled_images_cannot_leak_external_pattern_urls() {
    let mut hidden = SceneNode::leaf("hidden", NodeKind::Other("image".into()));
    hidden.hidden = true;
    hidden.image_fit = SceneImageFit::Tile;
    hidden.image_src = Some("https://example.invalid/unused.png".into());
    let svg = serialize_file_svg(scene(vec![plain_vector(), hidden]), None, |_| {
        panic!("hidden bitmap")
    })
    .unwrap();
    assert!(!svg.contains("example.invalid"));
}

fn blurred_rect(id: &str, bounds: Rect, radius: f32) -> SceneNode {
    let mut node = SceneNode::leaf(id, NodeKind::Rect);
    node.fill = Some(crate::Color::BLACK);
    node.bounds = bounds;
    node.effects.push(Effect::Blur(BlurEffect { radius }));
    node
}

#[test]
fn layer_blur_matches_measured_pen_sigma_and_uses_the_local_halo() {
    for (radius, sigma, region, view_box) in [
        (
            6.0,
            "3",
            "x=\"31\" y=\"41\" width=\"213\" height=\"138\"",
            "31 41 213 138",
        ),
        (
            15.5,
            "7.75",
            "x=\"16.75\" y=\"26.75\" width=\"241.5\" height=\"166.5\"",
            "16.75 26.75 241.5 166.5",
        ),
    ] {
        let scene = scene(vec![blurred_rect(
            "fog",
            Rect::xywh(40.0, 50.0, 195.0, 120.0),
            radius,
        )]);
        let svg =
            serialize_file_svg(scene.clone(), Some("fog"), |_| panic!("vector blur")).unwrap();
        assert!(svg.contains(&format!("<feGaussianBlur stdDeviation=\"{sigma}\"")));
        assert!(
            svg.contains(&format!(
                "primitiveUnits=\"userSpaceOnUse\" {region} color-interpolation-filters=\"sRGB\""
            )),
            "{svg}"
        );
        assert!(svg.contains(&format!("viewBox=\"{view_box}\"")));
        assert!(svg.contains("<rect id=\"fog\"") && !svg.contains("<image"));
        let legacy_svg = serialize_node_svg(&scene, "fog").unwrap();
        assert!(!legacy_svg.contains("<filter"));
        assert!(legacy_svg.contains("viewBox=\"40 50 195 120\""));
    }
    let zero = scene(vec![blurred_rect(
        "zero",
        Rect::xywh(40.0, 50.0, 195.0, 120.0),
        0.0,
    )]);
    let svg =
        serialize_file_svg(zero.clone(), Some("zero"), |_| panic!("zero is a no-op")).unwrap();
    assert_eq!(svg, serialize_node_svg(&zero, "zero").unwrap());
}

#[test]
fn transformed_filter_bounds_and_clips_preserve_the_object_and_its_halo() {
    let mut leaf = blurred_rect("turn", Rect::xywh(100.0, 90.0, 195.0, 120.0), 12.0);
    leaf.rotation = 27f32.to_radians();
    let svg =
        serialize_file_svg(scene(vec![leaf]), Some("turn"), |_| panic!("vector blur")).unwrap();
    let view_box: Vec<f32> = svg
        .split('"')
        .nth(3)
        .unwrap()
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    assert!(
        (view_box[2] - 276.645).abs() < 0.001 && (view_box[3] - 243.8688).abs() < 0.001,
        "{svg}"
    );
    assert!(svg.find("<g transform=\"matrix(").unwrap() < svg.find("<g filter=\"url(").unwrap());

    let mut frame = SceneNode::leaf("clip", NodeKind::Frame);
    frame.bounds = Rect::xywh(30.0, 40.0, 200.0, 150.0);
    frame.clip_content = true;
    frame.children.push(blurred_rect(
        "cropped",
        Rect::xywh(200.0, 80.0, 70.0, 50.0),
        6.0,
    ));
    let svg = serialize_file_svg(scene(vec![frame]), Some("cropped"), |_| {
        panic!("clipped vector")
    })
    .unwrap();
    assert!(svg.contains("viewBox=\"191 71 39 68\""), "{svg}");
    assert!(
        svg.find("<g clip-path=\"url(#ancestor-clip-").unwrap()
            < svg.find("<g filter=\"url(").unwrap()
    );
}

#[test]
fn plain_path_vector_blur_and_an_independent_png_keep_their_stack_positions() {
    let fog = blurred_rect("fog", Rect::xywh(60.0, 20.0, 50.0, 30.0), 6.0);
    let svg = serialize_file_svg(
        scene(vec![fog, image(&src()), plain_vector()]),
        None,
        |patch| {
            assert_eq!(patch.node.id, "picture");
            Ok(patch.png.to_vec())
        },
    )
    .unwrap();
    assert_eq!(svg.matches("<feGaussianBlur ").count(), 1);
    assert_eq!(svg.matches("<image ").count(), 1);
    assert!(svg.find("<path ").unwrap() < svg.find("<image ").unwrap());
    assert!(svg.find("<image ").unwrap() < svg.find("<g filter=").unwrap());
}

#[test]
fn unsupported_layer_blur_combinations_do_not_flatten_or_omit_the_effect() {
    let bounds = Rect::xywh(60.0, 20.0, 64.0, 40.0);
    let mut combined = blurred_rect("two-effects", bounds, 6.0);
    combined
        .effects
        .push(Effect::Blur(BlurEffect { radius: 12.0 }));
    let mut image_with_blur = image(&src());
    image_with_blur
        .effects
        .push(Effect::Blur(BlurEffect { radius: 6.0 }));
    let mut container = blurred_rect("container", bounds, 6.0);
    container.children.push(plain_vector());
    let mut blended = blurred_rect("blend", bounds, 6.0);
    blended.blend_mode = ImageBlendMode::Multiply;
    let invalid = blurred_rect("invalid", bounds, f32::INFINITY);
    for node in [combined, image_with_blur, container, blended, invalid] {
        let id = node.id.clone();
        assert!(matches!(
            serialize_file_svg(scene(vec![node]), None, |_| panic!("unsupported operation")),
            Err(SvgExportError::FileLayerUnsupported { id: failed, .. }) if failed == id
        ));
    }
}

#[test]
fn file_blur_filters_a_whole_ellipse_and_a_fitted_closed_polygon() {
    let mut polygon = blurred_rect("polygon", Rect::xywh(70.0, 100.0, 152.0, 114.0), 12.0);
    polygon.kind = NodeKind::Path;
    polygon.svg_path = Some("M0 16l148-16 44 99-139 46z".into());
    polygon.rotation = 17f32.to_radians();
    let mut ellipse = blurred_rect("ellipse", Rect::xywh(340.0, 138.0, 126.0, 96.0), 10.0);
    ellipse.kind = NodeKind::Ellipse;
    ellipse.arc_sweep_angle = Some(360.0);
    let scene = scene(vec![ellipse, polygon, plain_vector()]);

    let svg = serialize_file_svg(scene.clone(), None, |_| panic!("vector sources")).unwrap();
    assert_eq!(svg.matches("<feGaussianBlur ").count(), 2);
    assert!(svg.contains("x=\"52\" y=\"82\" width=\"188\" height=\"150\""));
    assert!(svg.contains("x=\"325\" y=\"123\" width=\"156\" height=\"126\""));
    assert!(
        svg.contains("<path id=\"polygon\" d=\"M0 16l148-16 44 99-139 46z\" transform=\"matrix(")
    );
    assert!(svg.contains("<ellipse id=\"ellipse\" cx=\"403\" cy=\"186\" rx=\"63\" ry=\"48\""));
    assert!(svg.find("<path id=\"vector\"").unwrap() < svg.find("<g filter=").unwrap());
    assert!(!svg.contains("<image"));
    let clipboard = serialize_node_svg(&scene, "polygon").unwrap();
    assert!(clipboard.contains("<path id=\"polygon\""));
    assert!(!clipboard.contains("<filter"));
}

#[test]
fn blurred_paths_need_a_closed_line_contour_and_blurred_ovals_need_a_whole_ellipse() {
    let bounds = Rect::xywh(4.0, 5.0, 80.0, 60.0);
    for d in [
        None,
        Some("M0 0L80 0L80 60"),
        Some("M0 0L80 0L80 60ZM3 3L6 3L6 6Z"),
        Some("M0 0C30 20 50 50 80 60Z"),
        Some("M0 0L80 0L80#60Z"),
        Some("M0 0L0.002 0L0.002 0.003Z"),
    ] {
        let mut path = blurred_rect("unsupported-path", bounds, 12.0);
        path.kind = NodeKind::Path;
        path.path_closed = true; // Metadata does not override the exported d.
        path.svg_path = d.map(str::to_owned);
        assert_eq!(
            serialize_file_svg(scene(vec![path]), None, |_| panic!("not a raster fallback")),
            Err(unsupported_reason("unsupported-path"))
        );
    }
    for (sweep, inner_radius) in [(240.0, 0.0), (360.0, 0.45)] {
        let mut oval = blurred_rect("unsupported-oval", bounds, 10.0);
        oval.kind = NodeKind::Ellipse;
        oval.arc_sweep_angle = Some(sweep);
        oval.arc_inner_radius = Some(inner_radius);
        assert_eq!(
            serialize_file_svg(scene(vec![oval]), None, |_| panic!("not a raster fallback")),
            Err(unsupported_reason("unsupported-oval"))
        );
    }
}

fn unsupported_reason(id: &str) -> SvgExportError {
    SvgExportError::FileLayerUnsupported {
        id: id.into(),
        reason: "this Layer Blur outline",
    }
}

fn clipping_frame(children: Vec<SceneNode>) -> SceneNode {
    let mut frame = SceneNode::leaf("frame", NodeKind::Frame);
    frame.bounds = Rect::xywh(0.0, 0.0, 105.0, 80.0);
    frame.clip_content = true;
    frame.children = children;
    frame
}

#[test]
fn file_isolates_a_direct_solid_rect_and_blurred_ellipse_but_keeps_frame_clips() {
    let mut rect = blurred_rect("plain", Rect::xywh(80.0, 12.0, 50.0, 25.0), 0.0);
    rect.corner_radius = 6.0;
    let mut oval = blurred_rect("oval", Rect::xywh(85.0, 45.0, 35.0, 20.0), 10.0);
    oval.kind = NodeKind::Ellipse;
    let scene = scene(vec![clipping_frame(vec![rect, oval])]);
    for (id, view) in [("plain", "80 12 50 25"), ("oval", "70 30 65 50")] {
        let svg = serialize_file_svg(scene.clone(), Some(id), |_| panic!("vector SVG")).unwrap();
        assert!(svg.contains(&format!("viewBox=\"{view}\"")), "{svg}");
        assert!(!svg.contains("ancestor-clip"), "{svg}");
        assert!(svg.contains(if id == "plain" {
            "rx=\"6\""
        } else {
            "<feGaussianBlur"
        }));
        assert!(serialize_node_svg(&scene, id)
            .unwrap()
            .contains("url(#ancestor-clip-"));
    }
    for selected in [None, Some("frame")] {
        let svg = serialize_file_svg(scene.clone(), selected, |_| panic!("vector SVG")).unwrap();
        assert!(svg.contains("clip-path=\"url(#clip-") && svg.contains("<feGaussianBlur"));
    }
}

#[test]
fn isolated_file_leaf_keeps_the_parent_rotation() {
    let leaf = blurred_rect("plain", Rect::xywh(80.0, 12.0, 50.0, 25.0), 0.0);
    let mut frame = clipping_frame(vec![leaf]);
    frame.rotation = -25f32.to_radians();
    let scene = scene(vec![frame]);
    let svg = serialize_file_svg(scene.clone(), Some("plain"), |_| panic!("vector SVG")).unwrap();
    let clipboard = serialize_node_svg(&scene, "plain").unwrap();
    let group = svg
        .split("<g transform=")
        .nth(1)
        .unwrap()
        .split('>')
        .next()
        .unwrap();
    assert!(
        clipboard.contains(&format!("<g transform={group}>")),
        "{svg}"
    );
    assert!(!svg.contains("clipPath"));
    let view = svg
        .split("viewBox=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let view: Vec<f32> = view
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    let (s, c) = 25f32.to_radians().sin_cos();
    assert!((view[2] - (50.0 * c + 25.0 * s)).abs() < 0.001);
    assert!((view[3] - (50.0 * s + 25.0 * c)).abs() < 0.001);
}

#[test]
fn file_keeps_unmeasured_selection_contexts_and_png_ancestor_clips() {
    let plain = blurred_rect("nested", Rect::xywh(80.0, 12.0, 50.0, 25.0), 0.0);
    let mut group = SceneNode::leaf("group", NodeKind::Group);
    group.children.push(plain.clone());
    let mut flipped = clipping_frame(vec![plain]);
    flipped.flip_x = true;
    for frame in [clipping_frame(vec![group]), flipped] {
        let svg = serialize_file_svg(scene(vec![frame]), Some("nested"), |_| panic!("vector SVG"))
            .unwrap();
        assert!(svg.contains("url(#ancestor-clip-"));
    }

    let with_image = scene(vec![clipping_frame(vec![image(&src())])]);
    let svg =
        serialize_file_svg(with_image, Some("picture"), |patch| Ok(patch.png.to_vec())).unwrap();
    assert!(svg.contains("viewBox=\"60 20 45 40\""), "{svg}");
    assert!(svg.contains("url(#ancestor-clip-") && svg.contains("<image id=\"picture\""));
}
