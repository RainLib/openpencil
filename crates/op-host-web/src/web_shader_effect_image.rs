//! Web broker for the scoped Shader Effect Image file picker. No upload or
//! shader-source resolver is involved: the selected File stays in the tab.

use std::{cell::RefCell, rc::Rc};

use op_editor_core::inner_shadow::{
    self as model, ShaderImageError, ShaderImageFile, ShaderImageRequest, MAX_SHADER_IMAGE_BYTES,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

use crate::repaint_ctx::RepaintContext;

#[wasm_bindgen(module = "/src/shader_image_authoring.js")]
extern "C" {
    #[wasm_bindgen(js_name = decodeShaderImage)]
    fn decode_shader_image(bytes: &[u8], mime: &str) -> js_sys::Promise;
}

type Inner<C> = Rc<RefCell<C>>;
type ImageResult = Result<Option<ShaderImageFile>, ShaderImageError>;

pub(crate) fn drain<C: RepaintContext + 'static>(inner: &Inner<C>) {
    let request = inner.try_borrow_mut().ok().and_then(|mut shell| {
        model::take_shader_image_request(shell.host_mut().editor_state_mut())
    });
    let Some(request) = request else {
        return;
    };
    let callback = inner.clone();
    let ticket = request.clone();
    let opened = crate::dom_io::try_open_file_picker(
        "image/*",
        Box::new(move |file| {
            let Some(file) = file else {
                finish(&callback, ticket, Ok(None));
                return;
            };
            spawn_local(async move {
                if !current(&callback, &ticket) {
                    return;
                }
                let prepared = read(file).await;
                if !current(&callback, &ticket) {
                    return;
                }
                let result = match prepared {
                    Ok(image) => {
                        let decoded =
                            JsFuture::from(decode_shader_image(image.bytes(), image.mime()))
                                .await
                                .is_ok_and(|value| value.as_bool() == Some(true));
                        decoded
                            .then_some(Some(image))
                            .ok_or(ShaderImageError::DecodeFailed)
                    }
                    Err(error) => Err(error),
                };
                finish(&callback, ticket, result);
            });
        }),
    );
    if opened.is_err() {
        finish(inner, request, Err(ShaderImageError::ReadFailed));
    }
}

async fn read(file: web_sys::File) -> Result<ShaderImageFile, ShaderImageError> {
    if file.size() > MAX_SHADER_IMAGE_BYTES as f64 {
        return Err(ShaderImageError::TooLarge);
    }
    let value = JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| ShaderImageError::ReadFailed)?;
    let bytes = crate::dom_io::js_bytes(&value).ok_or(ShaderImageError::ReadFailed)?;
    ShaderImageFile::prepare(&file.name(), bytes)
}

fn current<C: RepaintContext>(inner: &Inner<C>, request: &ShaderImageRequest) -> bool {
    inner
        .try_borrow()
        .is_ok_and(|shell| request.is_current(shell.host().editor_state()))
}

fn finish<C: RepaintContext>(inner: &Inner<C>, request: ShaderImageRequest, result: ImageResult) {
    let Ok(mut shell) = inner.try_borrow_mut() else {
        return;
    };
    let state = shell.host_mut().editor_state_mut();
    let revision = state.document_revision();
    if model::finish_shader_image(state, request, result) {
        if state.document_revision() != revision {
            shell.host_mut().mark_editor_state_dirty();
        }
        let _ = shell.repaint();
    }
}
