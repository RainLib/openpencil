use super::*;

const PNG: &[u8] = include_bytes!("../../op-editor-core/tests/fixtures/shader-texture-2x2.png");

#[test]
fn shader_sampler_selection_decodes_real_pixels_before_accepting() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("r206.png");
    std::fs::write(&path, PNG).unwrap();
    let image = read(&path).unwrap();
    assert_eq!(image.bytes(), PNG);
    assert_eq!(image.mime(), "image/png");
    std::fs::write(&path, &PNG[..24]).unwrap();
    assert!(matches!(read(&path), Err(ShaderImageError::DecodeFailed)));
    assert!(matches!(
        read(temp.path()),
        Err(ShaderImageError::ReadFailed)
    ));
}
