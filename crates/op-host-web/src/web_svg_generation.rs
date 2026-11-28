//! Browser drain for the model picker's editable SVG action.

use std::cell::RefCell;
use std::rc::Rc;

use op_editor_core::svg_generation_session::{SvgGenerationFailure, QUIVER_SVG_ROUTE};
use op_editor_core::Point2D;
use op_editor_ui::widgets::host_canvas_geometry::canvas_centre_doc_point;

use crate::repaint_ctx::RepaintContext;

const TIMEOUT_MS: u32 = 135_000;

pub(crate) fn drain<C: RepaintContext + 'static>(inner: &Rc<RefCell<C>>) {
    let (id, epoch, origin, body) = {
        let Ok(mut context) = inner.try_borrow_mut() else {
            return;
        };
        let (w, h) = context.viewport_size();
        let epoch = context.host().document_epoch();
        let state = context.host_mut().editor_state_mut();
        let Some(request) = state.svg_generation.take_request() else {
            return;
        };
        let origin = canvas_centre_doc_point(state, w, h);
        let body = serde_json::json!({"prompt": request.prompt}).to_string();
        (request.id, epoch, origin, body)
    };
    let url = crate::daemon_base::daemon_url(QUIVER_SVG_ROUTE);
    let handle = inner.clone();
    let started = crate::web_image_panel::post_json_with_timeout(
        &url,
        &body,
        TIMEOUT_MS,
        Rc::new(move |status, body| finish(&handle, id, epoch, origin, parse_reply(status, &body))),
    );
    if !started {
        finish(
            inner,
            id,
            epoch,
            origin,
            Err(SvgGenerationFailure::Provider),
        );
    }
}

fn parse_reply(status: u16, body: &str) -> Result<String, SvgGenerationFailure> {
    use SvgGenerationFailure as Failure;
    #[derive(serde::Deserialize)]
    struct Reply {
        ok: bool,
        svg: String,
    }
    match status {
        200 => serde_json::from_str::<Reply>(body)
            .ok()
            .filter(|reply| reply.ok)
            .map(|reply| reply.svg)
            .ok_or(Failure::Provider),
        404 | 409 => Err(Failure::Unavailable),
        429 => Err(Failure::Busy),
        _ => Err(Failure::Provider),
    }
}

fn finish<C: RepaintContext + 'static>(
    inner: &Rc<RefCell<C>>,
    id: u64,
    epoch: u64,
    origin: Point2D,
    result: Result<String, SvgGenerationFailure>,
) {
    let Ok(mut context) = inner.try_borrow_mut() else {
        return;
    };
    let host = context.host_mut();
    if host.document_epoch() != epoch {
        return;
    }
    if host.editor_state_mut().receive_quiver_svg(
        id,
        origin,
        result,
        crate::listener::now_ms_perf(),
    ) {
        host.mark_editor_state_dirty();
        crate::repaint_coalescer::request();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_requires_success_and_never_displays_provider_text() {
        assert_eq!(
            parse_reply(200, r#"{"ok":true,"svg":"<svg/>"}"#).as_deref(),
            Ok("<svg/>")
        );
        assert_eq!(
            parse_reply(200, r#"{"ok":false,"svg":"<svg/>"}"#),
            Err(SvgGenerationFailure::Provider)
        );
        assert_eq!(
            parse_reply(502, r#"{"error":"not editor copy"}"#),
            Err(SvgGenerationFailure::Provider)
        );
        assert_eq!(parse_reply(404, ""), Err(SvgGenerationFailure::Unavailable));
    }
}
