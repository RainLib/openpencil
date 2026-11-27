use super::*;
use crate::layout_scene::{Effect, MaskType, ScenePage};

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
