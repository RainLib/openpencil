//! Contextual sampler inputs for Pen-authored GLSL. Raw SkSL retains its
//! existing texture vocabulary; only Pen's object alias changes by stage.

use jian_ops_schema::style::{ShaderTexture, ShaderUniformValue as Value};

pub(super) const EXTENT_HEADER: &str = "// openpencil:pen-texture-extents-v1\n";

pub(super) fn extent_name(child: &str) -> String {
    format!("{child}_texelExtent")
}

/// The hosts measure a bound texture after capture or decode. The marker
/// limits automatic binding to the portable translator's internal names.
pub fn texture_extent_uniform(sksl: &str, child: &str) -> Option<String> {
    if !sksl.starts_with(EXTENT_HEADER) {
        return None;
    }
    let name = extent_name(child);
    let declaration = format!("uniform float2 {name};\n");
    sksl.contains(&declaration).then_some(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureDefault {
    Explicit,
    Backdrop,
    Content,
}

impl TextureDefault {
    /// A Pen sampler without a selected image binds a clear, 1×1 child.
    /// A nonempty authored reference is not equivalent to being unbound.
    pub fn uses_empty_texture(self, authored: Option<&Value>) -> bool {
        match authored {
            None => self == Self::Explicit,
            Some(Value::Color(value)) => value.is_empty(),
            Some(Value::Texture(ShaderTexture::Image { url })) => url.as_str().is_empty(),
            _ => false,
        }
    }

    pub fn resolve(self, authored: Option<&Value>, effect: bool) -> Option<ShaderTexture> {
        use ShaderTexture::{Backdrop, Image, Object, PreviousFill};
        let object = if effect { Object } else { PreviousFill };
        match authored {
            Some(Value::Texture(Object)) => Some(object),
            Some(Value::Texture(PreviousFill)) if effect => None,
            Some(Value::Texture(texture)) => Some(texture.clone()),
            Some(Value::Color(text)) => match text.as_str() {
                "pencil:object" => Some(object),
                "pencil:background" => Some(Backdrop),
                url if !url.is_empty() && !url.starts_with(['$', '#']) => {
                    Some(Image { url: url.into() })
                }
                _ => None,
            },
            None => match self {
                Self::Explicit => None,
                Self::Backdrop => Some(Backdrop),
                Self::Content => Some(object),
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_object_is_contextual_and_explicit_overrides_still_win() {
        use ShaderTexture::{Backdrop, Image, Object, PreviousFill};
        assert_eq!(
            TextureDefault::Content.resolve(None, false),
            Some(PreviousFill)
        );
        assert_eq!(TextureDefault::Content.resolve(None, true), Some(Object));
        assert_eq!(
            TextureDefault::Backdrop.resolve(Some(&Value::Color("pencil:object".into())), false),
            Some(PreviousFill)
        );
        assert_eq!(
            TextureDefault::Content.resolve(Some(&Value::Color("pencil:background".into())), true),
            Some(Backdrop)
        );
        assert_eq!(
            TextureDefault::Content.resolve(Some(&Value::Color("./image.png".into())), true),
            Some(Image {
                url: "./image.png".into()
            })
        );
        assert_eq!(
            TextureDefault::Content.resolve(Some(&Value::Color(String::new())), true),
            None
        );
        assert_eq!(TextureDefault::Explicit.resolve(None, true), None);
        assert!(TextureDefault::Explicit.uses_empty_texture(None));
        assert!(TextureDefault::Content.uses_empty_texture(Some(&Value::Color(String::new()))));
        assert!(!TextureDefault::Content.uses_empty_texture(None));
        assert!(
            !TextureDefault::Explicit.uses_empty_texture(Some(&Value::Color("./image.png".into())))
        );
    }
}
