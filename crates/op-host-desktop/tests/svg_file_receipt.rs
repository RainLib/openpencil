//! Exercise the desktop file path without an operating system save dialog.

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use std::{fs, path::PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use op_editor_core::{project_images::ProjectImages, ExportFormat, Locale, NodeId};
use op_host_services::doc_io::{load_editor_state, project_images::load_project_images};
use op_host_services::export::{export_editor_state, EditorExportScope, ExportError};
use skia_safe::{image::CachingHint, AlphaType, ColorType, ImageInfo};

const SCOPES: [(&str, Option<&str>); 3] = [
    ("desktop-page.svg", None),
    ("desktop-selection.svg", Some("hybrid-board")),
    ("desktop-leaf.svg", Some("png-leaf")),
];

#[test]
fn configured_svg_embeds_authorized_png_with_genuine_skia_alpha() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../op-render-export/tests/fixtures/r30-svg-file/r30-局部合成.op");
    let mut state = load_editor_state(&path, Locale::EnUs).unwrap();
    let assets = load_project_images(&state.doc, &path, None).unwrap();
    assert_eq!(assets.requested, 1);
    let images = assets.images.as_map().unwrap();
    assert_eq!(images.len(), 1);
    let encoded = images["./素材/定位.png"]
        .strip_prefix("data:image/png;base64,")
        .unwrap();
    let source = STANDARD.decode(encoded).unwrap();
    assert_eq!(
        source,
        fs::read(path.parent().unwrap().join("素材/定位.png")).unwrap()
    );
    state.project_images = assets.images;
    state.editor_ui.export_format = ExportFormat::Svg;
    let scope = EditorExportScope::Configured;

    for (name, selected) in SCOPES {
        if let Some(id) = selected {
            state.set_single_selection(NodeId::new(id));
        }
        let artifact = export_editor_state(&state, &scope).unwrap();
        if let Some(output) = std::env::var_os("OP_R30_SVG_RECEIPTS") {
            fs::write(PathBuf::from(output).join(name), &artifact.bytes).unwrap();
        }
        assert_eq!(artifact.mime_type, "image/svg+xml");
        let svg = std::str::from_utf8(&artifact.bytes).unwrap();
        assert_eq!(svg.matches("<image ").count(), 1);
        assert!(
            svg.contains("<image id=\"png-leaf\" x=\"232\" y=\"82\" width=\"128\" height=\"80\"")
        );
        assert!(!svg.contains("./素材/定位.png"));
        let has_vectors = selected != Some("png-leaf");
        assert_eq!(
            svg.contains("<path ") && svg.contains("<text "),
            has_vectors
        );
        assert_eq!(svg.contains("page-only"), selected.is_none());
        if has_vectors {
            assert!(svg.find("under-picture").unwrap() < svg.find("<image ").unwrap());
        }
        let png = svg
            .split_once("data:image/png;base64,")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        let png = STANDARD.decode(png).unwrap();
        let image = op_host_native::decode_raster(&png).unwrap();
        assert_eq!((image.width(), image.height()), (128, 80));
        let info = ImageInfo::new((128, 80), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut rgba = vec![0u8; 128 * 80 * 4];
        assert!(image.read_pixels(&info, &mut rgba, 128 * 4, (0, 0), CachingHint::Disallow));
        let pixel = |x: usize, y: usize| &rgba[(y * 128 + x) * 4..][..4];
        let left = pixel(32, 40);
        let right = pixel(96, 40);
        assert!(
            left[0] > 210 && left[2] < 70 && (118..=122).contains(&left[3]),
            "left {left:?}"
        );
        assert!(
            right[0] < 55 && right[2] > 210 && (190..=192).contains(&right[3]),
            "right {right:?}"
        );
        assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
        assert!(
            pixel(12, 10)[3] < 25,
            "rounded AA clip attenuates a source pixel"
        );
    }

    state.project_images = ProjectImages::default();
    let failure = export_editor_state(&state, &scope).unwrap_err();
    assert!(
        matches!(failure, ExportError::SvgSerialize(ref message) if message.contains("SVG needs a valid PNG for png-leaf"))
    );
    assert_eq!(
        fs::read(&path).unwrap(),
        include_bytes!("../../op-render-export/tests/fixtures/r30-svg-file/r30-局部合成.op")
    );
}
