//! Contextual sampler inputs for Pen-authored GLSL. Raw SkSL retains its
//! existing texture vocabulary; only Pen's object alias changes by stage.

use jian_ops_schema::style::{ShaderTexture, ShaderUniformValue as Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureDefault {
    Explicit,
    Backdrop,
    Content,
}

impl TextureDefault {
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
    }
}
