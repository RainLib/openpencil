//! Desktop drain for the model picker's explicit editable SVG request.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use op_editor_core::svg_generation_session::SvgGenerationFailure as Failure;
use op_editor_core::Point2D;
use op_editor_ui::widgets::host_canvas_geometry::canvas_centre_doc_point;
use op_host_native::WidgetHostNative;
use op_host_services::svg_generation::{generate_quiver_svg, operator_quiver_api_key};

type Outcome = Result<String, Failure>;

struct Job {
    id: u64,
    epoch: u64,
    origin: Point2D,
    receiver: Receiver<Outcome>,
}

#[derive(Default)]
pub(crate) struct SvgGenerationJobs(Option<Job>);

impl SvgGenerationJobs {
    pub(crate) fn is_pending(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn pump(&mut self, host: &mut WidgetHostNative, w: f32, h: f32) -> bool {
        let changed = self.poll(host);
        if self.is_pending() {
            return changed;
        }
        let epoch = host.document_epoch();
        let state = host.editor_state_mut();
        let Some(request) = state.svg_generation.take_request() else {
            return changed;
        };
        let origin = canvas_centre_doc_point(state, w, h);
        let (send, receiver) = mpsc::channel();
        // Browser and desktop invoke the same provider transport and import
        // command, while the native worker leaves the winit loop responsive.
        let _ = std::thread::Builder::new()
            .name("op-svg-generate".into())
            .spawn(move || {
                let result = operator_quiver_api_key()
                    .ok_or(Failure::Unavailable)
                    .and_then(|key| {
                        op_host_services::chat_runtime::block_on_anywhere(generate_quiver_svg(
                            &key,
                            &request.prompt,
                        ))
                        .map_err(|_| Failure::Provider)
                    });
                let _ = send.send(result);
            });
        self.0 = Some(Job {
            id: request.id,
            epoch,
            origin,
            receiver,
        });
        changed
    }

    fn poll(&mut self, host: &mut WidgetHostNative) -> bool {
        let Some(job) = &self.0 else {
            return false;
        };
        let outcome = match job.receiver.try_recv() {
            Ok(value) => value,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(Failure::Provider),
        };
        let (id, epoch, origin) = (job.id, job.epoch, job.origin);
        self.0 = None;
        let now = host.now_ms();
        if host.document_epoch() == epoch
            && host
                .editor_state_mut()
                .receive_quiver_svg(id, origin, outcome, now)
        {
            host.mark_editor_state_dirty();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn received(host: &mut WidgetHostNative) -> SvgGenerationJobs {
        let epoch = host.document_epoch();
        let state = host.editor_state_mut();
        state.svg_generation.quiver_available = true;
        state.chat.set_input_text("Desktop fixture");
        state.request_quiver_svg().unwrap();
        let request = state.svg_generation.take_request().unwrap();
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Ok(
                r#"<svg><rect x="0" y="0" width="20" height="30"/></svg>"#.into(),
            ))
            .unwrap();
        SvgGenerationJobs(Some(Job {
            id: request.id,
            epoch,
            origin: Point2D::ZERO,
            receiver,
        }))
    }

    #[test]
    fn quiver_svg_worker_inserts_only_into_its_original_native_document() {
        let mut host = WidgetHostNative::new();
        assert!(host.replace_editor_state(op_editor_core::EditorState::new()));
        let mut jobs = received(&mut host);
        assert!(jobs.poll(&mut host));
        assert!(!jobs.is_pending());
        assert_eq!(host.editor_state().active_children().len(), 1);
        assert!(host.editor_state_mut().undo());
        assert!(host.editor_state().active_children().is_empty());

        let mut obsolete = received(&mut host);
        assert!(host.replace_editor_state(op_editor_core::EditorState::new()));
        assert!(!obsolete.poll(&mut host));
        assert!(host.editor_state().active_children().is_empty());
        assert!(host.editor_state().svg_generation.quiver_available);
    }
}
