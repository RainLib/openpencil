use super::*;
use crate::export::{export_node_raster, RasterFormat};
use op_editor_core::{project_images::relative_image_sources, Locale};
use skia_safe::{Color, Data, EncodedImageFormat, Image, ImageInfo};
use std::fs;

#[path = "shader_texture_tests.rs"]
mod shader_texture_tests;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "op-project-images-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn png(&self, name: &str, color: Color) -> PathBuf {
        let mut surface = skia_safe::surfaces::raster_n32_premul((12, 12)).unwrap();
        surface.canvas().clear(color);
        let png = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        self.write(name, png.as_bytes())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn center_pixel(path: &Path) -> [u8; 4] {
    let image = Image::from_encoded(Data::new_copy(&fs::read(path).unwrap())).unwrap();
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
        (image.width() / 2, image.height() / 2),
        skia_safe::image::CachingHint::Allow,
    ));
    rgba
}

#[test]
fn project_images_render_all_pages_and_overrides_without_saving_bindings() {
    let fixture = Fixture::new();
    let path = fixture.write(
        "project/board/design.pen",
        include_bytes!("../../../../op-pen-loader/fixtures/pen-dev-2.26-pages.pen"),
    );
    fixture.png("project/board/assets/card.png", Color::RED);
    fixture.png("project/shared/café.png", Color::BLUE);
    fixture.png("project/shared/instance.png", Color::YELLOW);
    let mut state = crate::doc_io::load_editor_state(&path, Locale::EnUs).unwrap();
    let references = relative_image_sources(&state.doc);
    assert_eq!(
        references.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "../shared/café.png",
            "../shared/instance.png",
            "./assets/card.png"
        ],
    );
    let default_scope = load_project_images(&state.doc, &path, None).unwrap();
    assert!(default_scope.has_unresolved());
    assert_eq!(default_scope.images.len(), 1);
    assert!(default_scope.images.get("./assets/card.png").is_some());
    let root = fixture.0.join("project");
    let loaded = load_project_images(&state.doc, &path, Some(&root)).unwrap();
    assert!(!loaded.has_unresolved());
    state.project_images = loaded.images;

    let saved = fixture.0.join("project/board/saved.op");
    crate::doc_io::save_to_path(&state, &saved).unwrap();
    assert!(!fs::read_to_string(&saved).unwrap().contains("data:image/"));
    let mut reopened = crate::doc_io::load_editor_state(&saved, Locale::EnUs).unwrap();
    assert_eq!(relative_image_sources(&reopened.doc), references);
    assert!(reopened.project_images.is_empty());
    reopened.project_images = load_project_images(&reopened.doc, &saved, Some(&root))
        .unwrap()
        .images;

    for (page, node, expected) in [
        (0, "card-instance", [255, 255, 0, 255]),
        (1, "card-master", [255, 0, 0, 255]),
        (1, "image-node", [0, 0, 255, 255]),
    ] {
        reopened.ui.active_page_index = page;
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&reopened);
        assert_eq!(
            scene
                .pages
                .iter()
                .map(|page| page.name.as_str())
                .collect::<Vec<_>>(),
            ["Artwork", "组件", "Page 3"]
        );
        let output = fixture.0.join(format!("{node}.png"));
        export_node_raster(&scene, node, &output, RasterFormat::Png, 1.0).unwrap();
        assert_eq!(center_pixel(&output), expected, "{node}");
    }
}

#[test]
fn project_images_keep_missing_and_outside_assets_unbound() {
    let fixture = Fixture::new();
    let outside = fixture.png("private.png", Color::MAGENTA);
    fixture.png("project/board/assets/ok.png", Color::GREEN);
    let path = fixture.write("project/board/design.op", br#"{
        "version":"1.0.0","children":[
            {"type":"image","id":"ok","width":20,"height":20,"src":"assets/ok.png"},
            {"type":"image","id":"missing","width":20,"height":20,"src":"missing.png"},
            {"type":"image","id":"escape","width":20,"height":20,"src":"../../private.png"},
            {"type":"image","id":"encoded-escape","width":20,"height":20,"src":"%2e%2e/%2e%2e/private.png"},
            {"type":"image","id":"alias","width":20,"height":20,"src":"alias.png"},
            {"type":"image","id":"not-an-image","width":20,"height":20,"src":"fake.png"},
            {"type":"image","id":"absolute","width":20,"height":20,"src":"/tmp/private.png"}
        ]}"#);
    fixture.write("project/board/fake.png", b"not an image");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, path.parent().unwrap().join("alias.png")).unwrap();
    assert!(outside.is_file());
    let mut state = crate::doc_io::load_editor_state(&path, Locale::EnUs).unwrap();
    let root = fixture.0.join("project");
    assert!(load_project_images(&state.doc, &path, Some(&fixture.0.join("ungranted"))).is_err());
    let loaded = load_project_images(&state.doc, &path, Some(&root)).unwrap();
    assert!(loaded.has_unresolved());
    assert_eq!(loaded.images.len(), 1);
    state.project_images = loaded.images;
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
    let output = fixture.0.join("missing.png");
    export_node_raster(&scene, "missing", &output, RasterFormat::Png, 1.0).unwrap();
    assert_ne!(center_pixel(&output), [255, 0, 255, 255]);
    let other = Fixture::new();
    let other_doc = other.write("design.op", &fs::read(&path).unwrap());
    let after_switch = load_project_images(&state.doc, &other_doc, None).unwrap();
    assert!(
        after_switch.images.is_empty(),
        "same URL is not a cross-document grant"
    );
}
