use super::*;
use base64::Engine as _;
use serde_json::Value;

const SOURCE: &str = include_str!("../../../tests/fixtures/project-shader-texture.op");
const LOCAL: &str = "./素材/纹理.png";
const PARENT: &str = "../共用/%E7%BA%B9%E7%90%86.png";
const DENIED: &str = "../../外部/诱饵.png";
const LOCAL_COLORS: [[u8; 4]; 2] = [[245, 40, 20, 255], [30, 180, 246, 255]];
const PARENT_COLORS: [[u8; 4]; 2] = [[32, 205, 96, 255], [247, 180, 28, 255]];
const FILL_FALLBACK: [u8; 4] = [84, 41, 104, 255];
const EFFECT_FALLBACK: [u8; 4] = [54, 88, 117, 255];

fn split_png(colors: [[u8; 4]; 2]) -> Vec<u8> {
    let mut surface = skia_safe::surfaces::raster_n32_premul((20, 12)).unwrap();
    let mut paint = skia_safe::Paint::default();
    for (x, [r, g, b, a]) in colors.into_iter().enumerate() {
        paint.set_color(Color::from_argb(a, r, g, b));
        surface.canvas().draw_rect(
            skia_safe::Rect::from_xywh((10 * x) as f32, 0.0, 10.0, 12.0),
            &paint,
        );
    }
    surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, 100)
        .unwrap()
        .as_bytes()
        .to_vec()
}

fn pixel(image: &Image, x: i32, y: i32) -> [u8; 4] {
    let info = ImageInfo::new(
        (1, 1),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Unpremul,
        None,
    );
    let mut rgba = [0; 4];
    assert!(image.read_pixels(
        &info,
        &mut rgba,
        4,
        (x, y),
        skia_safe::image::CachingHint::Allow,
    ));
    rgba
}

fn paint_board(state: &op_editor_core::EditorState, scale: i32) -> Image {
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(state);
    let png = crate::export::render_node_raster_bytes(
        &scene,
        "texture-board",
        RasterFormat::Png,
        scale as f32,
    )
    .unwrap();
    let image = Image::from_encoded(Data::new_copy(&png)).unwrap();
    assert_eq!((image.width(), image.height()), (224 * scale, 224 * scale));
    image
}

fn assert_row(image: &Image, scale: i32, y: i32, colors: [[u8; 4]; 4]) {
    for (x, expected) in [38, 88, 134, 184].into_iter().zip(colors) {
        let actual = pixel(image, x * scale, y * scale);
        assert_eq!(actual, expected, "doc ({x}, {y}), {scale}x");
    }
}

fn urls(source: &str) -> Vec<String> {
    let document: Value = serde_json::from_str(source).unwrap();
    document["pages"][0]["children"][0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|node| [&node["fill"][0], &node["effects"][0]])
        .filter_map(|shader| shader["uniforms"]["tex"]["url"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn shader_image_textures_follow_the_native_project_grant_and_save_original_urls() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let path = fixture.write("project/board/shader-project.op", SOURCE.as_bytes());
    fixture.write("project/board/素材/纹理.png", &split_png(LOCAL_COLORS));
    fixture.write("project/共用/纹理.png", &split_png(PARENT_COLORS));
    fixture.png("外部/诱饵.png", Color::MAGENTA);

    let mut state = crate::doc_io::load_editor_state(&path, Locale::EnUs).unwrap();
    assert_eq!(
        relative_image_sources(&state.doc),
        [LOCAL, PARENT, DENIED]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    let fallback = [
        FILL_FALLBACK,
        FILL_FALLBACK,
        EFFECT_FALLBACK,
        EFFECT_FALLBACK,
    ];
    let local = [
        LOCAL_COLORS[0],
        LOCAL_COLORS[1],
        LOCAL_COLORS[0],
        LOCAL_COLORS[1],
    ];
    let parent = [
        PARENT_COLORS[0],
        PARENT_COLORS[1],
        PARENT_COLORS[0],
        PARENT_COLORS[1],
    ];
    let default_grant = load_project_images(&state.doc, &path, None).unwrap();
    assert_eq!(default_grant.images.len(), 1);
    state.project_images = default_grant.images;
    let image = paint_board(&state, 1);
    assert_row(&image, 1, 38, local);
    assert_row(&image, 1, 86, fallback);
    assert_row(&image, 1, 134, fallback);

    let granted = load_project_images(&state.doc, &path, Some(&root)).unwrap();
    assert_eq!(granted.images.len(), 2);
    assert!(granted.images.get(DENIED).is_none());
    state.project_images = granted.images;
    for scale in [1, 2] {
        let image = paint_board(&state, scale);
        assert_row(&image, scale, 38, local);
        assert_row(&image, scale, 86, parent);
        assert_row(&image, scale, 134, fallback);
    }
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    let capture = crate::export::screenshot::capture_scene(
        &scene,
        &crate::export::screenshot::CaptureSpec {
            node_id: None,
            padding: 0.0,
            scale: 1.0,
        },
    )
    .unwrap();
    let shot = base64::engine::general_purpose::STANDARD
        .decode(capture.png_base64)
        .unwrap();
    let shot = Image::from_encoded(Data::new_copy(&shot)).unwrap();
    assert_row(&shot, 1, 38, local);
    assert_row(&shot, 1, 86, parent);
    assert_row(&shot, 1, 134, fallback);
    assert!(crate::export::render_svg_bytes(&scene)
        .unwrap_err()
        .to_string()
        .contains("export as PNG"));

    let saved = path.with_file_name("reopened.op");
    crate::doc_io::save_to_path(&state, &saved).unwrap();
    let saved_source = fs::read_to_string(&saved).unwrap();
    assert_eq!(urls(&saved_source), urls(SOURCE));
    assert!(!saved_source.contains("projectImages"));
    assert!(!saved_source.contains("data:image/"));
    let mut reopened = crate::doc_io::load_editor_state(&saved, Locale::EnUs).unwrap();
    assert_row(&paint_board(&reopened, 1), 1, 38, fallback);
    reopened.project_images = load_project_images(&reopened.doc, &saved, Some(&root))
        .unwrap()
        .images;
    assert_row(&paint_board(&reopened, 1), 1, 38, local);
    assert_row(&paint_board(&reopened, 1), 1, 86, parent);

    // The authored path may be identical between two projects. An image id
    // must identify the granted data, not the name of a previously loaded file.
    let other = fixture.write("second/board/shader-project.op", SOURCE.as_bytes());
    fixture.write("second/board/素材/纹理.png", &split_png(PARENT_COLORS));
    reopened.project_images = load_project_images(&reopened.doc, &other, None)
        .unwrap()
        .images;
    assert_row(&paint_board(&reopened, 1), 1, 38, parent);
    assert_row(&paint_board(&reopened, 1), 1, 86, fallback);
}

#[cfg(unix)]
#[test]
fn a_shader_link_to_a_file_outside_the_granted_directory_stays_unbound() {
    let fixture = Fixture::new();
    let source = SOURCE.replace(LOCAL, "./alias.png");
    let path = fixture.write("project/board/shader-project.op", source.as_bytes());
    let outside = fixture.png("symbolic-target.png", Color::MAGENTA);
    std::os::unix::fs::symlink(outside, path.with_file_name("alias.png")).unwrap();
    let mut state = crate::doc_io::load_editor_state(&path, Locale::EnUs).unwrap();
    state.project_images = load_project_images(&state.doc, &path, Some(&fixture.0.join("project")))
        .unwrap()
        .images;
    assert!(state.project_images.is_empty());
    assert_row(
        &paint_board(&state, 1),
        1,
        38,
        [
            FILL_FALLBACK,
            FILL_FALLBACK,
            EFFECT_FALLBACK,
            EFFECT_FALLBACK,
        ],
    );
}
