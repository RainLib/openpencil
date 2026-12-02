//! Native chooser and source IO for the shared scoped Shader card.

use std::{fs::File, io::Read, sync::mpsc, time::Duration};

use op_editor_core::{
    inner_shadow::{
        self as model, ShaderSample, ShaderSourceFile, ShaderSourceKind, ShaderSourceRequest,
    },
    pen_glsl::MAX_SOURCE_BYTES,
};

use crate::DesktopApp;

type ResultFile = Result<ShaderSourceFile, String>;

pub(crate) struct Job {
    request: ShaderSourceRequest,
    receive: mpsc::Receiver<ResultFile>,
}

pub(crate) fn drain(app: &mut DesktopApp) -> bool {
    let changed = if let Some(job) = app.shader_source_job.take() {
        if job.request.is_current(app.host.editor_state()) {
            match job.receive.try_recv() {
                Ok(result) => finish(app, job.request, result),
                Err(mpsc::TryRecvError::Empty) => {
                    app.shader_source_job = Some(job);
                    false
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    finish(app, job.request, Err("Shader fetch stopped.".into()))
                }
            }
        } else {
            false
        }
    } else {
        false
    };
    let Some(request) = model::take_shader_source_request(app.host.editor_state_mut()) else {
        return changed;
    };
    match &request.kind {
        ShaderSourceKind::File => {
            use op_editor_ui::widgets::property_panel_action::SHADER_EFFECT_FILE_EXTENSIONS;
            let locale = app.host.editor_state().editor_ui.locale;
            let title = op_i18n::translate(locale, "effects.shaderChooseFile");
            let file = rfd::FileDialog::new()
                .set_title(title)
                .add_filter("GLSL", SHADER_EFFECT_FILE_EXTENSIONS)
                .pick_file();
            if let Some(path) = file {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "shader.glsl".into());
                let result = File::open(path)
                    .map_err(|error| error.to_string())
                    .and_then(|file| read(file, name));
                finish(app, request, result);
            }
        }
        ShaderSourceKind::Sample(sample) => {
            let url = sample.source_url().to_owned();
            start_download(app, request, url);
        }
        ShaderSourceKind::Catalog(index) => {
            if let Some((_, tile)) = op_editor_core::pen_shader_catalog::tile(*index) {
                start_download(app, request, tile.source_url());
            }
        }
        ShaderSourceKind::Reference(source) => {
            if let Some(url) = ShaderSample::verified_source_url(source) {
                start_download(app, request, url.into());
                return true;
            }
            let result = app
                .current_path
                .as_deref()
                .and_then(|path| op_host_services::doc_io::read_project_shader_source(path, source))
                .map(|glsl| ShaderSourceFile {
                    name: String::new(),
                    glsl,
                })
                .ok_or_else(|| "Shader source was not found in the document folder.".into());
            finish(app, request, result);
        }
    }
    true
}

fn start_download(app: &mut DesktopApp, request: ShaderSourceRequest, url: String) {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(download(&url));
    });
    app.shader_source_job = Some(Job { request, receive });
}

fn download(url: &str) -> ResultFile {
    read(
        download_response(url)?,
        url.rsplit('/').next().unwrap_or("shader.glsl").into(),
    )
}

pub(crate) fn download_text(url: &str, limit: usize) -> Result<String, String> {
    read_text(
        download_response(url)?,
        limit,
        "Shader catalogue resource is too large.",
    )
}

fn download_response(url: &str) -> Result<reqwest::blocking::Response, String> {
    let response = reqwest::blocking::Client::builder()
        .use_rustls_tls()
        .timeout(Duration::from_secs(12))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .and_then(|client| client.get(url).send())
        .map_err(|_| "Shader source could not be loaded.".to_string())?;
    if !response.status().is_success() {
        return Err("Shader source could not be loaded.".into());
    }
    Ok(response)
}

fn read(reader: impl Read, name: String) -> ResultFile {
    let glsl = read_text(reader, MAX_SOURCE_BYTES, "Shader exceeds 32 KiB.")?;
    Ok(ShaderSourceFile { name, glsl })
}

fn read_text(reader: impl Read, limit: usize, too_large: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > limit {
        return Err(too_large.into());
    }
    String::from_utf8(bytes).map_err(|_| "Shader file is not readable UTF-8.".into())
}

fn finish(app: &mut DesktopApp, request: ShaderSourceRequest, result: ResultFile) -> bool {
    let state = app.host.editor_state_mut();
    if model::finish_shader_source(state, request, result, |sksl| {
        skia_safe::RuntimeEffect::make_for_shader(sksl, None).map(|_| ())
    }) {
        app.host.mark_editor_state_dirty();
        true
    } else {
        false
    }
}
