//! Canonical document modes and paint modes share the same set.

use jian_ops_schema::style::BlendMode;
use op_editor_core::render_backend::ImageBlendMode;

macro_rules! blend_mappings {
    ($($mode:ident),+ $(,)?) => {
        /// Project the authored mode without changing inherited source-over.
        pub fn blend_mode_to_scene(value: Option<&BlendMode>) -> ImageBlendMode {
            match value {
                None | Some(BlendMode::Normal) => ImageBlendMode::Normal,
                $(Some(BlendMode::$mode) => ImageBlendMode::$mode,)+
            }
        }

        pub(crate) fn blend_mode_from_scene(value: ImageBlendMode) -> Option<BlendMode> {
            match value {
                ImageBlendMode::Normal => None,
                $(ImageBlendMode::$mode => Some(BlendMode::$mode),)+
            }
        }
    };
}

blend_mappings!(
    Darken,
    Multiply,
    Screen,
    Overlay,
    Lighten,
    Difference,
    Hue,
    Saturation,
    Color,
    Luminosity,
    SoftLight,
    ColorDodge,
    ColorBurn,
    HardLight,
    Exclusion,
    LinearBurn,
    LinearDodge,
);
