//! Image-mode-only geometry, preview and chooser intent for the Shader card.

use op_editor_core::inner_shadow::ShaderImageError;

use super::shader_card::{self, copy};
use super::shader_geometry::{Body, Element, Part};
use super::{draw_icon, model, EditorState, Icon, PaintCx};
use crate::widgets::{
    canvas_viewport_image, property_panel_action::ShaderEffectTarget, property_panel_image_preview,
};
use crate::{ImageAdjustments, ImageDrawMode, Point2D, Rect, Theme};

const HEIGHT: f32 = 24.0;
const GAP: f32 = 4.0;
const RADIUS: f32 = 6.0;

#[derive(Clone, Copy)]
pub(super) struct Controls {
    choose: bool,
    locate: bool,
}

impl Controls {
    pub(super) fn new(state: &EditorState, i: usize) -> Self {
        Self {
            choose: model::can_choose_shader_image(state, i),
            locate: model::shader_image_reference(state, i).is_some_and(|r| !r.is_empty()),
        }
    }

    pub(super) fn add_elements(self, add: &mut impl FnMut(Part)) {
        add(Part::ImageReference);
        if self.locate {
            add(Part::ImageLocate);
        }
        if self.choose {
            add(Part::ImageChooseFile);
        }
    }

    pub(super) fn rect(self, body: Body, top: f32, part: Part) -> Option<Rect> {
        let r = body.row(top + 52.0, 92.0);
        let (x, width) = (r.origin.x + GAP, r.size.x - 2.0 * GAP);
        let y = r.origin.y + r.size.y + GAP;
        let button_pitch = HEIGHT + GAP;
        let after_locate = if self.choose { button_pitch } else { 0.0 };
        let after_path = after_locate + if self.locate { button_pitch } else { 0.0 };
        Some(match part {
            Part::Preview => Rect::xywh(x, r.origin.y, width, r.size.y),
            Part::ImageReference => Rect::xywh(x, y, width - after_path, HEIGHT),
            Part::ImageLocate => Rect::xywh(x + width - after_locate - HEIGHT, y, HEIGHT, HEIGHT),
            Part::ImageChooseFile => Rect::xywh(x + width - HEIGHT, y, HEIGHT, HEIGHT),
            _ => return None,
        })
    }
}

pub(super) fn choose_label(state: &EditorState) -> &str {
    copy(
        state,
        "effects.shaderTextureChooseImage",
        "Choose image file",
    )
}

pub(super) fn locate_label(state: &EditorState) -> &str {
    copy(state, "effects.shaderTextureLocate", "Show in folder")
}

pub(super) fn request(state: &mut EditorState, target: &ShaderEffectTarget, parameter: usize) {
    if target.is_current(state) {
        model::request_shader_image(state, parameter);
    }
}

fn preview_source(state: &EditorState, i: usize) -> Option<&str> {
    let reference = model::shader_image_reference(state, i)?;
    let source = state
        .project_images
        .get(reference)
        .map_or(reference, |asset| asset.as_str());
    let id = jian_ops_schema::node::image_src::paint_image_id(source);
    (!canvas_viewport_image::decode_failed(id)
        && canvas_viewport_image::image_source_bytes(source, id).is_some())
    .then_some(source)
}

fn failure(state: &EditorState, i: usize) -> Option<&str> {
    Some(match model::shader_image_error(state, i)? {
        ShaderImageError::ReadFailed => copy(
            state,
            "effects.shaderTextureReadFailed",
            "Couldn't read image",
        ),
        ShaderImageError::TooLarge => {
            copy(state, "effects.shaderTextureTooLarge", "Image is too large")
        }
        ShaderImageError::Unsupported => copy(
            state,
            "effects.shaderTextureUnsupported",
            "Unsupported image format",
        ),
        ShaderImageError::DecodeFailed => copy(
            state,
            "effects.shaderTextureDecodeFailed",
            "Couldn't decode image",
        ),
    })
}

fn placeholder(state: &EditorState, i: usize) -> &str {
    if model::shader_image_reference(state, i).is_none_or(str::is_empty) {
        copy(state, "effects.shaderTextureNoImage", "No image")
    } else {
        copy(
            state,
            "effects.shaderTextureImageMissing",
            "Couldn't load image",
        )
    }
}

pub(super) fn preview_label(state: &EditorState, i: usize) -> &str {
    failure(state, i).unwrap_or_else(|| {
        if preview_source(state, i).is_some() {
            copy(state, "effects.shaderTexturePreview", "Image preview")
        } else {
            placeholder(state, i)
        }
    })
}

pub(super) fn paint_preview(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    rect: Rect,
    i: usize,
) {
    let failure = failure(state, i);
    if let Some(source) = preview_source(state, i) {
        cx.backend.save();
        cx.backend.clip_round_rect(rect, RADIUS);
        property_panel_image_preview::paint_image_source(
            cx,
            rect,
            source,
            ImageDrawMode::Crop,
            ImageAdjustments::default(),
        );
        if let Some(message) = failure {
            let status = Rect::xywh(
                rect.origin.x,
                rect.origin.y + rect.size.y - HEIGHT,
                rect.size.x,
                HEIGHT,
            );
            cx.backend.fill_rect(status, theme.popover);
            shader_card::centered(cx, message, status, 11.0, theme.destructive);
        }
        cx.backend.restore();
    } else {
        cx.backend
            .stroke_round_rect(rect, RADIUS, theme.border, 1.0);
        shader_card::centered(
            cx,
            failure.unwrap_or_else(|| placeholder(state, i)),
            rect,
            11.0,
            if failure.is_some() {
                theme.destructive
            } else {
                theme.muted_foreground
            },
        );
    }
}

pub(super) fn paint_icon(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    rect: Rect,
    element: Element,
) {
    let choose = matches!(element, Element::Parameter(_, Part::ImageChooseFile));
    let hovered = choose
        && state
            .ui
            .inner_shadow_inspector
            .as_ref()
            .is_some_and(|o| o.shader_picker.hover == Some(element.key()));
    cx.backend.fill_round_rect(
        rect,
        RADIUS,
        if hovered {
            theme.button_hover
        } else {
            theme.muted
        },
    );
    draw_icon(
        cx.backend,
        if choose {
            Icon::Upload
        } else {
            Icon::FolderOpen
        },
        rect.origin + Point2D::splat(5.0),
        14.0,
        if choose {
            theme.foreground
        } else {
            theme.muted_foreground
        },
        1.4,
    );
}
