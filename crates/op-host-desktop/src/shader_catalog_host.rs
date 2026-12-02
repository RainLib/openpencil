//! Desktop transport for shared Pen catalogue actions.

use std::sync::mpsc;

use op_editor_core::{
    pen_glsl::MAX_SOURCE_BYTES,
    pen_shader_catalog_actions::{self as catalog, Assets, SourcePlan, SourceRequest},
    EditorState,
};

use crate::{shader_effect_source_host::download_text, DesktopApp};

pub(crate) struct Job {
    request: SourceRequest,
    receive: mpsc::Receiver<Result<Assets, String>>,
}

pub(crate) fn drain(app: &mut DesktopApp, now_ms: u64) -> bool {
    let clipboard = &mut app.shader_catalog_clipboard;
    let copied = deliver_copy(app.host.editor_state_mut(), now_ms, |html| {
        // X11/Wayland own clipboard contents until the last handle drops.
        if clipboard.is_none() {
            *clipboard = arboard::Clipboard::new().ok();
        }
        clipboard
            .as_mut()
            .is_some_and(|clipboard| clipboard.set_html(html, None).is_ok())
    });
    let mut changed = copied;
    if let Some(job) = app.shader_catalog_job.take() {
        if job.request.is_current(app.host.editor_state()) {
            match job.receive.try_recv() {
                Ok(result) => changed |= finish(app, job.request, result, now_ms),
                Err(mpsc::TryRecvError::Empty) => app.shader_catalog_job = Some(job),
                Err(mpsc::TryRecvError::Disconnected) => {
                    changed |= finish(
                        app,
                        job.request,
                        Err("Shader download stopped.".into()),
                        now_ms,
                    );
                }
            }
        }
    }
    if let Some(request) = catalog::take_source_request(app.host.editor_state_mut()) {
        match request.plan() {
            Err(message) => changed |= finish(app, request, Err(message), now_ms),
            Ok(plan) => {
                let (send, receive) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = send.send(load(plan));
                });
                app.shader_catalog_job = Some(Job { request, receive });
                changed = true;
            }
        }
    }
    changed
}

fn load(plan: SourcePlan) -> Result<Assets, String> {
    let glsl = download_text(&plan.glsl_url, MAX_SOURCE_BYTES)?;
    let example = plan
        .example_url
        .as_deref()
        .map(|url| download_text(url, catalog::MAX_EXAMPLE_BYTES))
        .transpose()?;
    Ok(Assets { glsl, example })
}

fn finish(
    app: &mut DesktopApp,
    request: SourceRequest,
    result: Result<Assets, String>,
    now_ms: u64,
) -> bool {
    let state = app.host.editor_state_mut();
    let revision = state.document_revision();
    let handled = finish_in_state(state, request, result, now_ms);
    if state.document_revision() != revision {
        app.host.mark_editor_state_dirty();
    }
    handled
}

fn finish_in_state(
    state: &mut EditorState,
    request: SourceRequest,
    result: Result<Assets, String>,
    now_ms: u64,
) -> bool {
    catalog::finish_source(
        state,
        request,
        result,
        now_ms,
        |sksl| skia_safe::RuntimeEffect::make_for_shader(sksl, None).map(|_| ()),
        op_pen_loader::load_catalog_shader_example,
    )
}

fn deliver_copy(
    state: &mut EditorState,
    now_ms: u64,
    write_html: impl FnOnce(&str) -> bool,
) -> bool {
    let Some(request) = catalog::take_copy_request(state) else {
        return false;
    };
    let written = catalog::copy_html(state, &request, || {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).ok()?;
        Some(u128::from_be_bytes(bytes))
    })
    .is_some_and(|html| write_html(&html));
    catalog::finish_copy(state, request, written, now_ms)
}

#[cfg(test)]
#[path = "shader_catalog_host_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "shader_catalog_coverage_tests.rs"]
mod coverage;
