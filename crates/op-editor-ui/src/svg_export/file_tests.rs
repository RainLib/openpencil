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
