//! Scoped local raster import for one reflected Image-mode Effect sampler.

use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};

use super::parameters::{parameter, write};
use super::{
    live_owner, shader_texture_mode, EditorState, ShaderTexture, ShaderTextureMode, Value,
};
use crate::{
    CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUnsupportedFeature,
    PropertyFocus,
};

pub const MAX_SHADER_IMAGE_BYTES: usize = crate::project_images::MAX_PROJECT_IMAGE_BYTES;
// A small compressed image can still expand into a huge raster. Bound the
// pixels before asking either host's actual decoder to validate the file.
const MAX_SHADER_IMAGE_PIXELS: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderImageError {
    ReadFailed,
    TooLarge,
    Unsupported,
    DecodeFailed,
}

/// Header-checked bytes. The host still needs to successfully decode them
/// before turning this into a completed chooser result.
#[derive(Debug)]
pub struct ShaderImageFile {
    bytes: Vec<u8>,
    mime: &'static str,
    name: String,
}

impl ShaderImageFile {
    pub fn prepare(name: &str, bytes: Vec<u8>) -> Result<Self, ShaderImageError> {
        if bytes.len() > MAX_SHADER_IMAGE_BYTES {
            return Err(ShaderImageError::TooLarge);
        }
        let mime = crate::project_images::image_mime(&bytes)
            .filter(|mime| {
                matches!(
                    *mime,
                    "image/png" | "image/jpeg" | "image/gif" | "image/webp"
                )
            })
            .ok_or(ShaderImageError::Unsupported)?;
        let (width, height) =
            op_util::encoded_image_dimensions(&bytes).ok_or(ShaderImageError::Unsupported)?;
        if u64::from(width) * u64::from(height) > MAX_SHADER_IMAGE_PIXELS {
            return Err(ShaderImageError::TooLarge);
        }
        let name = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
        let name = if valid_name(name) { name } else { "texture" };
        Ok(Self {
            bytes,
            mime,
            name: name.into(),
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn mime(&self) -> &'static str {
        self.mime
    }

    fn into_reference(self) -> String {
        // Keep the picked name in the data URL's media metadata. The actual
        // sampler and the save path both use this embedded ImageSrc, not an
        // ephemeral blob URL or a filename that assumes a project grant.
        let name: String = url::form_urlencoded::byte_serialize(self.name.as_bytes()).collect();
        format!(
            "data:{};name={name};base64,{}",
            self.mime,
            STANDARD.encode(self.bytes)
        )
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

pub(super) fn display_path(reference: &str) -> Option<String> {
    let (meta, _) = reference.strip_prefix("data:image/")?.split_once(',')?;
    let (_, encoded) = meta.strip_suffix(";base64")?.split_once(";name=")?;
    if encoded.len() > 255 * 3 || encoded.contains('&') {
        return None;
    }
    let name = url::form_urlencoded::parse(format!("name={encoded}").as_bytes())
        .next()?
        .1
        .into_owned();
    valid_name(&name).then(|| format!("images/{name}"))
}

#[derive(Debug, Default, Clone)]
pub(super) struct ImagePicker {
    pub(super) ticket: Option<Arc<()>>,
    pending: Option<ShaderImageRequest>,
    error: Option<(usize, ShaderImageError)>,
}

#[derive(Debug, Clone)]
pub struct ShaderImageRequest {
    identity: Arc<()>,
    ticket: Arc<()>,
    effect: usize,
    revision: u64,
    parameter: usize,
    name: String,
}

pub fn can_choose_shader_image(state: &EditorState, slot: usize) -> bool {
    state.editor_ui.shader_image_file_picker_supported
        && shader_texture_mode(state, slot) == Some(ShaderTextureMode::Image)
        && state
            .editor_ui
            .collab
            .gate(
                CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                    CollabUnsupportedFeature::ExternalAssets,
                )),
                CollabEditSource::Import,
            )
            .is_ok()
}

pub fn request_shader_image(state: &mut EditorState, slot: usize) -> bool {
    if !can_choose_shader_image(state, slot) {
        return false;
    }
    let Some(owner) = live_owner(state) else {
        return false;
    };
    let Some(identity) = owner.shader_picker.identity.clone() else {
        return false;
    };
    let Some(parameter) = parameter(state, slot) else {
        return false;
    };
    let request = ShaderImageRequest {
        identity,
        ticket: Arc::new(()),
        effect: owner.target.index,
        revision: owner.revision,
        parameter: slot,
        name: parameter.name.clone(),
    };
    let picker = &mut state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker
        .image;
    picker.ticket = Some(request.ticket.clone());
    picker.pending = Some(request);
    true
}

pub fn take_shader_image_request(state: &mut EditorState) -> Option<ShaderImageRequest> {
    let request = state
        .ui
        .inner_shadow_inspector
        .as_mut()?
        .shader_picker
        .image
        .pending
        .take()?;
    request.is_current(state).then_some(request)
}

impl ShaderImageRequest {
    pub fn is_current(&self, state: &EditorState) -> bool {
        let Some(owner) = live_owner(state) else {
            return false;
        };
        owner.target.index == self.effect
            && owner.revision == self.revision
            // A newer text draft on this card has not advanced the revision
            // yet. Applying a picker result would discard the draft.
            && !matches!(state.ui.property_focus,
                Some(PropertyFocus::ShaderEffectSource(effect)
                    | PropertyFocus::ShaderEffectParameter(effect, _)) if effect == self.effect)
            && owner
                .shader_picker
                .identity
                .as_ref()
                .is_some_and(|id| Arc::ptr_eq(id, &self.identity))
            && owner
                .shader_picker
                .image
                .ticket
                .as_ref()
                .is_some_and(|id| Arc::ptr_eq(id, &self.ticket))
            && can_choose_shader_image(state, self.parameter)
            && parameter(state, self.parameter).is_some_and(|p| p.name == self.name)
    }
}

pub fn shader_image_error(state: &EditorState, slot: usize) -> Option<ShaderImageError> {
    let (parameter, error) = live_owner(state)?.shader_picker.image.error?;
    (parameter == slot).then_some(error)
}

/// Each host passes `Ok(None)` on cancellation and `Ok(Some(..))` only after
/// decoding. Stale completions do not touch either the document or the card.
/// A changed texture is one write through the existing Effect history edge.
pub fn finish_shader_image(
    state: &mut EditorState,
    request: ShaderImageRequest,
    result: Result<Option<ShaderImageFile>, ShaderImageError>,
) -> bool {
    if !request.is_current(state) {
        return false;
    }
    let picker = &mut state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker
        .image;
    picker.ticket = None;
    match result {
        Ok(None) => false,
        Err(error) => {
            picker.error = Some((request.parameter, error));
            true
        }
        Ok(Some(image)) => {
            let cleared_error = picker.error.take().is_some();
            let value = Value::Texture(ShaderTexture::Image {
                url: image.into_reference().into(),
            });
            write(state, request.name, Some(value)) || cleared_error
        }
    }
}

#[cfg(test)]
#[path = "inner_shadow_shader_image_tests.rs"]
mod tests;
