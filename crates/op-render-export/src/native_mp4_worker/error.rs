//! Typed failures for the one-shot native MP4 snapshot and its media preflight.

use std::{fmt, io};

use op_editor_core::motion_export::MotionExportFormat;

use crate::ExportError;

#[derive(Debug)]
pub enum WorkerError {
    ReadSnapshot(io::Error),
    SnapshotJson(serde_json::Error),
    SnapshotTooLarge { observed_bytes: usize, limit: usize },
    ProtocolVersion { received: u8, expected: u8 },
    NonMp4Plan { format: MotionExportFormat },
    UnreferencedImage { key: String },
    InvalidImageBindings { received: usize, accepted: usize },
    ActivePageOutOfBounds { index: usize },
    VideoSource { node_id: String },
    ImageUnavailable { reference: String },
    InvalidBitmap,
    Render(ExportError),
}

impl fmt::Display for WorkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadSnapshot(error) => fmt::Display::fmt(error, f),
            Self::SnapshotJson(error) => fmt::Display::fmt(error, f),
            Self::SnapshotTooLarge { limit, .. } => {
                write!(
                    f,
                    "MP4 worker snapshot exceeds {} MiB",
                    limit / (1024 * 1024)
                )
            }
            Self::ProtocolVersion { .. } => f.write_str("unsupported MP4 worker protocol version"),
            Self::NonMp4Plan { .. } => {
                f.write_str("the isolated worker accepts only an MP4 export plan")
            }
            Self::UnreferencedImage { .. } => {
                f.write_str("MP4 worker received an image not referenced by this document")
            }
            Self::InvalidImageBindings { .. } => {
                f.write_str("invalid or oversized MP4 worker image bindings")
            }
            Self::ActivePageOutOfBounds { .. } => {
                f.write_str("MP4 worker active page is out of bounds")
            }
            Self::VideoSource { .. } => {
                f.write_str("the isolated MP4 worker does not resolve video sources")
            }
            Self::ImageUnavailable { reference } => write!(
                f,
                "image missing from the authorized snapshot or not local: {:?}",
                reference.chars().take(140).collect::<String>()
            ),
            Self::InvalidBitmap => f.write_str("invalid or unsupported bitmap in the MP4 snapshot"),
            Self::Render(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for WorkerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ReadSnapshot(error) => Some(error),
            Self::SnapshotJson(error) => Some(error),
            Self::Render(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for WorkerError {
    fn from(error: io::Error) -> Self {
        Self::ReadSnapshot(error)
    }
}

impl From<serde_json::Error> for WorkerError {
    fn from(error: serde_json::Error) -> Self {
        Self::SnapshotJson(error)
    }
}

impl From<ExportError> for WorkerError {
    fn from(error: ExportError) -> Self {
        Self::Render(error)
    }
}
