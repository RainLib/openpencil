//! Snapshot versions, explicit membership, and review-scoped feedback.

use std::collections::HashMap;
use std::sync::{Arc, MutexGuard};

use serde::Serialize;

use super::projection::CanvasProjection;
use super::{Anchor, Error, Policy, Resolution, Reviews};
use crate::web_canvas_server::tenant_auth::ResolvedIdentity;

const MAX_REVIEWS: usize = 24;
const MAX_FEEDBACK_MESSAGES: usize = 100;

pub(super) struct Capture {
    pub title: String,
    pub page: String,
    pub live_version: u64,
    pub preview: Arc<[u8]>,
    pub source: Arc<[u8]>,
    pub canvas: CanvasProjection,
}

pub(super) struct Review {
    owner_id: String,
    viewer_id: String,
    version: u32,
    capture: Capture,
    policy: Policy,
    comments: Vec<Comment>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    id: usize,
    version: u32,
    author: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    anchor: Option<Anchor>,
    resolved: bool,
    replies: Vec<CommentReply>,
}

#[derive(Clone, Serialize)]
struct CommentReply {
    author: String,
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReviewView {
    pub id: String,
    pub url: String,
    pub version: u32,
    source_version: u64,
    title: String,
    page: String,
    viewer_id: String,
    owner: bool,
    policy: Policy,
    can_comment: bool,
    can_download: bool,
    comments: Vec<Comment>,
    #[serde(flatten)]
    canvas: CanvasProjection,
}

impl Review {
    fn view(&self, id: &str, owner: bool) -> ReviewView {
        ReviewView {
            id: id.to_owned(),
            url: format!("/review/{id}"),
            version: self.version,
            source_version: self.capture.live_version,
            title: self.capture.title.clone(),
            page: self.capture.page.clone(),
            viewer_id: self.viewer_id.clone(),
            owner,
            policy: self.policy,
            can_comment: owner || self.policy.allow_comments,
            can_download: owner || self.policy.allow_download,
            comments: self.comments.clone(),
            canvas: self.capture.canvas.clone(),
        }
    }

    fn owner(&self, who: &ResolvedIdentity) -> Result<bool, Error> {
        if self.owner_id == who.user_id {
            Ok(true)
        } else if self.viewer_id == who.user_id {
            Ok(false)
        } else {
            Err(Error::NotFound)
        }
    }

    fn check_version(&self, expected: u32) -> Result<(), Error> {
        if self.version == expected {
            Ok(())
        } else {
            Err(Error::VersionChanged)
        }
    }

    fn can_append_feedback(&self, who: &ResolvedIdentity, version: u32) -> Result<bool, Error> {
        let owner = self.owner(who)?;
        if !owner && !self.policy.allow_comments {
            return Err(Error::CommentsDisabled);
        }
        self.check_version(version)?;
        let count = self
            .comments
            .iter()
            .map(|thread| 1 + thread.replies.len())
            .sum::<usize>();
        if count >= MAX_FEEDBACK_MESSAGES {
            return Err(Error::Capacity);
        }
        Ok(owner)
    }

    fn thread(&mut self, comment_id: usize) -> Result<&mut Comment, Error> {
        self.comments
            .iter_mut()
            .find(|thread| thread.id == comment_id)
            .ok_or(Error::ThreadNotFound)
    }
}

impl Reviews {
    fn lock(&self) -> Result<MutexGuard<'_, HashMap<String, Review>>, Error> {
        self.entries.lock().map_err(|_| Error::Unavailable)
    }

    pub(super) fn publish(
        &self,
        who: &ResolvedIdentity,
        viewer_id: String,
        policy: Policy,
        capture: Capture,
    ) -> Result<ReviewView, Error> {
        let mut entries = self.lock()?;
        if entries.len() >= MAX_REVIEWS {
            return Err(Error::Capacity);
        }
        let id = {
            let mut bytes = [0_u8; 16];
            getrandom::fill(&mut bytes).map_err(|_| Error::Unavailable)?;
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        if entries.contains_key(&id) {
            return Err(Error::Unavailable);
        }
        let review = Review {
            owner_id: who.user_id.clone(),
            viewer_id,
            version: 1,
            capture,
            policy,
            comments: Vec::new(),
        };
        let view = review.view(&id, true);
        entries.insert(id, review);
        Ok(view)
    }

    pub(super) fn view(&self, id: &str, who: &ResolvedIdentity) -> Result<ReviewView, Error> {
        let entries = self.lock()?;
        let review = entries.get(id).ok_or(Error::NotFound)?;
        Ok(review.view(id, review.owner(who)?))
    }

    pub(super) fn bytes(
        &self,
        id: &str,
        who: &ResolvedIdentity,
        version: u32,
        download: bool,
    ) -> Result<Arc<[u8]>, Error> {
        let entries = self.lock()?;
        let review = entries.get(id).ok_or(Error::NotFound)?;
        let owner = review.owner(who)?;
        if download && !(owner || review.policy.allow_download) {
            return Err(Error::DownloadDisabled);
        }
        review.check_version(version)?;
        Ok(Arc::clone(if download {
            &review.capture.source
        } else {
            &review.capture.preview
        }))
    }

    pub(super) fn check_owner(
        &self,
        id: &str,
        who: &ResolvedIdentity,
        expected: u32,
    ) -> Result<(), Error> {
        let entries = self.lock()?;
        let review = entries.get(id).ok_or(Error::NotFound)?;
        if !review.owner(who)? {
            return Err(Error::OwnerRequired);
        }
        review.check_version(expected)
    }

    pub(super) fn update(
        &self,
        id: &str,
        who: &ResolvedIdentity,
        expected: u32,
        policy: Policy,
        capture: Capture,
    ) -> Result<ReviewView, Error> {
        let mut entries = self.lock()?;
        let review = entries.get_mut(id).ok_or(Error::NotFound)?;
        if !review.owner(who)? {
            return Err(Error::OwnerRequired);
        }
        review.check_version(expected)?;
        review.version = review.version.checked_add(1).ok_or(Error::Capacity)?;
        review.capture = capture;
        review.policy = policy;
        Ok(review.view(id, true))
    }

    pub(super) fn comment(
        &self,
        id: &str,
        who: &ResolvedIdentity,
        version: u32,
        text: String,
        anchor: Option<Anchor>,
    ) -> Result<ReviewView, Error> {
        let mut entries = self.lock()?;
        let review = entries.get_mut(id).ok_or(Error::NotFound)?;
        let owner = review.can_append_feedback(who, version)?;
        review.comments.push(Comment {
            id: review.comments.len() + 1,
            version,
            author: who.display_name.clone(),
            text,
            anchor,
            resolved: false,
            replies: Vec::new(),
        });
        Ok(review.view(id, owner))
    }

    pub(super) fn reply(
        &self,
        id: &str,
        who: &ResolvedIdentity,
        version: u32,
        comment_id: usize,
        text: String,
    ) -> Result<ReviewView, Error> {
        let mut entries = self.lock()?;
        let review = entries.get_mut(id).ok_or(Error::NotFound)?;
        let owner = review.can_append_feedback(who, version)?;
        review.thread(comment_id)?.replies.push(CommentReply {
            author: who.display_name.clone(),
            text,
        });
        Ok(review.view(id, owner))
    }

    pub(super) fn resolve(
        &self,
        id: &str,
        who: &ResolvedIdentity,
        resolution: Resolution,
    ) -> Result<ReviewView, Error> {
        let mut entries = self.lock()?;
        let review = entries.get_mut(id).ok_or(Error::NotFound)?;
        if !review.owner(who)? {
            return Err(Error::OwnerRequired);
        }
        review.check_version(resolution.version)?;
        review.thread(resolution.comment_id)?.resolved = resolution.resolved;
        Ok(review.view(id, true))
    }

    pub(super) fn revoke(
        &self,
        id: &str,
        who: &ResolvedIdentity,
        expected: u32,
    ) -> Result<(), Error> {
        let mut entries = self.lock()?;
        let review = entries.get(id).ok_or(Error::NotFound)?;
        if !review.owner(who)? {
            return Err(Error::OwnerRequired);
        }
        review.check_version(expected)?;
        entries.remove(id);
        Ok(())
    }
}
