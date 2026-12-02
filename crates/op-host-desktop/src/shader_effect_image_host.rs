//! Native Shader sampler chooser. Only the user-picked path is read, on
//! a worker, and only the still-live Image sampler can accept the bytes.

use std::{fs::File, io::Read, path::Path, sync::mpsc};

use op_editor_core::inner_shadow::{
    self as model, ShaderImageError, ShaderImageFile, ShaderImageRequest, MAX_SHADER_IMAGE_BYTES,
};

use crate::DesktopApp;

type ImageResult = Result<ShaderImageFile, ShaderImageError>;

pub(crate) struct Job {
    request: ShaderImageRequest,
    epoch: u64,
    receive: mpsc::Receiver<ImageResult>,
}

pub(crate) fn drain(app: &mut DesktopApp) -> bool {
    let mut repaint = false;
    if let Some(job) = app.shader_image_job.take() {
        if job.epoch == app.host.document_epoch() && job.request.is_current(app.host.editor_state())
        {
            match job.receive.try_recv() {
                Ok(result) => repaint = finish(app, job.request, result.map(Some)),
                Err(mpsc::TryRecvError::Empty) => app.shader_image_job = Some(job),
                Err(mpsc::TryRecvError::Disconnected) => {
                    repaint = finish(app, job.request, Err(ShaderImageError::ReadFailed));
                }
            }
        }
    }
    let Some(request) = model::take_shader_image_request(app.host.editor_state_mut()) else {
        return repaint;
    };
    let title = op_i18n::translate(
        app.host.editor_state().editor_ui.locale,
        "dialog.pickerOpenTitle",
    );
    let epoch = app.host.document_epoch();
    let path = rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
        .pick_file();
    let Some(path) = path else {
        finish(app, request, Ok(None));
        return repaint;
    };
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(read(&path));
    });
    app.shader_image_job = Some(Job {
        request,
        epoch,
        receive,
    });
    true
}

fn read(path: &Path) -> ImageResult {
    let metadata = path.metadata().map_err(|_| ShaderImageError::ReadFailed)?;
    if !metadata.is_file() {
        return Err(ShaderImageError::ReadFailed);
    }
    if metadata.len() > MAX_SHADER_IMAGE_BYTES as u64 {
        return Err(ShaderImageError::TooLarge);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| ShaderImageError::ReadFailed)?
        .take(MAX_SHADER_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ShaderImageError::ReadFailed)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    let image = ShaderImageFile::prepare(name.as_ref(), bytes)?;
    op_host_native::decode_raster(image.bytes()).ok_or(ShaderImageError::DecodeFailed)?;
    Ok(image)
}

fn finish(
    app: &mut DesktopApp,
    request: ShaderImageRequest,
    result: Result<Option<ShaderImageFile>, ShaderImageError>,
) -> bool {
    if model::finish_shader_image(app.host.editor_state_mut(), request, result) {
        app.host.mark_editor_state_dirty();
        true
    } else {
        false
    }
}

#[cfg(test)]
#[path = "shader_effect_image_host_tests.rs"]
mod tests;
