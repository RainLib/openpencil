//! Transient request state for an explicitly requested editable vector.

use crate::collab_gate::{
    CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUnsupportedFeature,
};
use crate::render_backend::Point2D;
use crate::{EditorCommand, EditorState, NodeId};

pub const QUIVER_SVG_ROUTE: &str = "/api/ai/svg/generate";
pub const MAX_SVG_PROMPT_CHARS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgGenerationFailure {
    Unavailable,
    Busy,
    PromptTooLong,
    Provider,
    EmptyVector,
    TargetChanged,
}

impl SvgGenerationFailure {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "ai.svgGenerationUnavailable",
            Self::Busy => "ai.svgGenerationBusy",
            Self::PromptTooLong => "ai.svgGenerationPromptTooLong",
            Self::Provider => "ai.svgGenerationFailed",
            Self::EmptyVector => "ai.svgGenerationEmpty",
            Self::TargetChanged => "ai.svgGenerationTargetChanged",
        }
    }
}

#[derive(Debug, Clone)]
struct Target {
    id: u64,
    document: u64,
    page_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SvgGenerationRequest {
    pub id: u64,
    pub prompt: String,
}

#[derive(Debug, Clone, Default)]
pub struct SvgGenerationSession {
    pub quiver_available: bool,
    next_id: u64,
    target: Option<Target>,
    prompt: Option<String>,
}

impl SvgGenerationSession {
    pub fn is_busy(&self) -> bool {
        self.target.is_some()
    }

    pub(crate) fn invalidate_document(&mut self) {
        self.target = None;
        self.prompt = None;
    }

    pub fn take_request(&mut self) -> Option<SvgGenerationRequest> {
        Some(SvgGenerationRequest {
            id: self.target.as_ref()?.id,
            prompt: self.prompt.take()?,
        })
    }
}

impl EditorState {
    pub fn receive_quiver_svg(
        &mut self,
        id: u64,
        origin: Point2D,
        result: Result<String, SvgGenerationFailure>,
        now: u64,
    ) -> bool {
        use crate::editor_toast::EditorToastLevel;
        let (label, level) = match self.finish_quiver_svg(id, origin, result) {
            Ok(false) => return false,
            Ok(true) => ("ai.svgGenerationInserted", EditorToastLevel::Info),
            Err(reason) => (reason.label(), EditorToastLevel::Warn),
        };
        self.editor_ui.show_toast(label, vec![], level, now);
        true
    }

    pub fn quiver_svg_allowed(&self) -> bool {
        self.svg_generation.quiver_available
            && self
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

    /// Snapshot the draft and its destination without sending the chat turn.
    pub fn request_quiver_svg(&mut self) -> Result<bool, SvgGenerationFailure> {
        use SvgGenerationFailure as F;
        if !self.quiver_svg_allowed() {
            return Err(F::Unavailable);
        }
        if self.svg_generation.is_busy() {
            return Err(F::Busy);
        }
        let prompt = self.chat.input.text().trim();
        if prompt.is_empty() {
            return Ok(false);
        }
        if prompt.chars().nth(MAX_SVG_PROMPT_CHARS).is_some() {
            return Err(F::PromptTooLong);
        }
        let page_id = self.doc.pages.as_ref().and_then(|pages| {
            pages
                .get(self.ui.active_page_index.min(pages.len().saturating_sub(1)))
                .map(|page| page.id.clone())
        });
        let document = self.document_generation();
        let request = &mut self.svg_generation;
        request.next_id = request.next_id.wrapping_add(1);
        request.target = Some(Target {
            id: request.next_id,
            document,
            page_id,
        });
        request.prompt = Some(prompt.to_owned());
        Ok(true)
    }

    /// Ignore superseded replies and never insert into a newly opened file or
    /// a different page. The normal SVG command owns the one undo snapshot.
    pub fn finish_quiver_svg(
        &mut self,
        id: u64,
        origin: Point2D,
        result: Result<String, SvgGenerationFailure>,
    ) -> Result<bool, SvgGenerationFailure> {
        use SvgGenerationFailure as F;
        let session = &mut self.svg_generation;
        if session.prompt.is_some() || session.target.as_ref().map(|t| t.id) != Some(id) {
            return Ok(false);
        }
        let Some(target) = session.target.take() else {
            return Ok(false);
        };
        let has_page = match (target.page_id.as_deref(), self.doc.pages.as_deref()) {
            (Some(id), Some(pages)) => {
                !id.trim().is_empty() && pages.iter().any(|page| page.id == id)
            }
            (None, None | Some([])) => true,
            _ => false,
        };
        if target.document != self.document_generation() || !has_page {
            return Err(F::TargetChanged);
        }
        if !self.quiver_svg_allowed() {
            return Err(F::Unavailable);
        }
        let command = EditorCommand::ImportSvg {
            svg: result?,
            x: origin.x.round() as i32,
            y: origin.y.round() as i32,
            target_parent: NodeId::NONE,
            page_id: target.page_id,
        };
        self.apply(command).then_some(true).ok_or(F::EmptyVector)
    }
}

#[cfg(test)]
#[path = "svg_generation_session_tests.rs"]
mod tests;
