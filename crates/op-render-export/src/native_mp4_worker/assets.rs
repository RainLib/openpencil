//! Reject unresolved media in the isolated motion root, after the normal
//! scene builder has resolved components, theme bindings, and image keys.

use std::collections::BTreeSet;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use jian_ops_schema::style::ShaderTexture;
use op_editor_ui::layout_scene::{SceneEffectStage, SceneFillLayer, SceneNode, SceneShader};
use skia_safe::{codec, AlphaType, Codec, ColorType, Data, ImageInfo};

pub(super) fn validate(root: &SceneNode) -> Result<(), String> {
    let mut sources = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.hidden {
            continue;
        }
        if node.video.is_some() {
            return Err("the isolated MP4 worker does not resolve video sources".into());
        }
        sources.extend(node.image_src.as_deref());
        for fill in &node.fill_layers {
            match fill {
                SceneFillLayer::Image { src, .. } => {
                    sources.insert(src);
                }
                SceneFillLayer::Shader { shader, .. } => add_textures(&mut sources, shader),
                _ => {}
            }
        }
        if let Some(shader) = &node.shader {
            add_textures(&mut sources, shader);
        }
        for stage in &node.effect_stack {
            if let SceneEffectStage::Shader(shader) = stage {
                add_textures(&mut sources, shader);
            }
        }
        pending.extend(&node.children);
    }

    for source in sources {
        if !source.starts_with("data:") {
            return Err(format!(
                "image missing from the authorized snapshot or not local: {:?}",
                source.chars().take(140).collect::<String>()
            ));
        }
        if !decodes(source) {
            return Err("invalid or unsupported bitmap in the MP4 snapshot".into());
        }
    }
    Ok(())
}

fn add_textures<'a>(sources: &mut BTreeSet<&'a str>, shader: &'a SceneShader) {
    for texture in &shader.textures {
        if let ShaderTexture::Image { url } = &texture.input {
            sources.insert(url.as_str());
        }
    }
}

fn decodes(source: &str) -> bool {
    let Some((mime, payload)) = source.split_once(";base64,") else {
        return false;
    };
    if !matches!(
        mime,
        "data:image/png" | "data:image/jpeg" | "data:image/webp" | "data:image/gif"
    ) {
        return false;
    }
    let Ok(bytes) = STANDARD.decode(payload) else {
        return false;
    };
    let Some(mut decoder) = Codec::from_data(Data::new_copy(&bytes)) else {
        return false;
    };
    let size = decoder.dimensions();
    if size.width <= 0
        || size.height <= 0
        || i64::from(size.width) * i64::from(size.height) > crate::MAX_RASTER_TOTAL_PX as i64
    {
        return false;
    }
    let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Premul, None);
    let stride = info.min_row_bytes();
    let mut pixels = vec![0; info.compute_byte_size(stride)];
    decoder.get_pixels_with_options(&info, &mut pixels, stride, None) == codec::Result::Success
}
