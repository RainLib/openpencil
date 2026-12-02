//! Settlement boundary for a serial direction. A dropped LLM stream cancels
//! its own HTTP call, not the whole direction (which may retry it).

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};

use futures::channel::mpsc;
use futures::stream::{Stream, StreamExt};
use op_orchestrator::{LlmChunk, LlmError};
use tokio::sync::Notify;

#[derive(Default)]
pub(super) struct JoinedCalls {
    pending: AtomicUsize,
    idle: Notify,
    // A retry cannot send until an abandoned request has drained.
    call: Mutex<()>,
}

impl JoinedCalls {
    pub(super) fn begin(self: &Arc<Self>) -> CallLease {
        self.pending.fetch_add(1, Ordering::AcqRel);
        CallLease(self.clone())
    }

    pub(super) async fn settle(&self) {
        loop {
            let idle = self.idle.notified();
            tokio::pin!(idle);
            idle.as_mut().enable();
            if self.pending.load(Ordering::Acquire) == 0 {
                break;
            }
            idle.await;
        }
    }
}

pub(super) struct CallLease(Arc<JoinedCalls>);

impl CallLease {
    pub(super) fn lock(&self) -> MutexGuard<'_, ()> {
        self.0
            .call
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

impl Drop for CallLease {
    fn drop(&mut self) {
        if self.0.pending.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

pub(super) struct JoinedStream {
    pub(super) rx: mpsc::UnboundedReceiver<Result<LlmChunk, LlmError>>,
    pub(super) cancel: Arc<AtomicBool>,
}

impl Stream for JoinedStream {
    type Item = Result<LlmChunk, LlmError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_next_unpin(cx)
    }
}

impl Drop for JoinedStream {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
