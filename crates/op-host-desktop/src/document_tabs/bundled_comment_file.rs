//! One bounded app-profile file per trusted library. No editable document
//! supplies a path, namespace or storage baseline.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use op_config_store::ConfigStore;
use op_editor_core::{
    comments::CanvasComment, BundledCommentDataError, BundledCommentStatus, BundledLibraryId,
    EditorState, MAX_BUNDLED_COMMENT_FILE_BYTES,
};
use op_host_services::doc_io::atomic_file::{create_sibling_temp, replace_file};
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;

fn identity(id: BundledLibraryId) -> (&'static str, &'static str) {
    match id {
        BundledLibraryId::Starter => ("openpencil-starter", "bundled-comments-starter.json"),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiskBundle {
    version: u32,
    library: String,
    threads: Vec<CanvasComment>,
}

#[derive(Serialize)]
struct WriteBundle<'a> {
    version: u32,
    library: &'static str,
    threads: &'a [CanvasComment],
}

#[derive(Debug)]
pub(super) enum SidecarError {
    Io(io::Error),
    InvalidFormat,
    TooLarge,
    WrongLibrary,
    NoBaseline,
    ChangedOnDisk,
    Commit,
    Data(BundledCommentDataError),
}

impl std::fmt::Display for SidecarError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "local storage I/O failed ({:?})", error.kind()),
            Self::InvalidFormat => f.write_str("unsupported or malformed comment sidecar"),
            Self::TooLarge => f.write_str("comment sidecar exceeds its size limit"),
            Self::WrongLibrary => {
                f.write_str("comment sidecar identity does not match the library")
            }
            Self::NoBaseline => f.write_str("comment sidecar has not been read"),
            Self::ChangedOnDisk => f.write_str("comment sidecar changed on disk"),
            Self::Commit => f.write_str("could not atomically commit the comment sidecar"),
            Self::Data(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SidecarError {}

impl From<io::Error> for SidecarError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<BundledCommentDataError> for SidecarError {
    fn from(value: BundledCommentDataError) -> Self {
        Self::Data(value)
    }
}

pub(super) struct FileBinding {
    library: BundledLibraryId,
    profile: Option<ConfigStore>,
    /// None until a successful read. Some(None) means the file was absent.
    baseline: Option<Option<Vec<u8>>>,
}

impl FileBinding {
    pub(super) fn new(library: BundledLibraryId) -> Self {
        Self {
            library,
            profile: None,
            baseline: None,
        }
    }

    #[cfg(test)]
    pub(super) fn for_test(library: BundledLibraryId, profile: ConfigStore) -> Self {
        Self {
            library,
            profile: Some(profile),
            baseline: None,
        }
    }

    pub(super) fn library(&self) -> BundledLibraryId {
        self.library
    }

    fn path(&mut self) -> Result<PathBuf, SidecarError> {
        if self.profile.is_none() {
            crate::test_config_root::guard_user_config();
            self.profile = Some(ConfigStore::user()?);
        }
        let profile = self.profile.as_ref().expect("profile was bound");
        check_type(profile.root(), true)?;
        Ok(profile.path(identity(self.library).1)?)
    }

    pub(super) fn load(&mut self, state: &mut EditorState) -> Result<(), SidecarError> {
        if state.bundled_library_id() != Some(self.library) {
            return Err(SidecarError::WrongLibrary);
        }
        let bytes = read_bounded(&self.path()?)?;
        let threads = match bytes.as_deref() {
            Some(bytes) => {
                let disk: DiskBundle =
                    serde_json::from_slice(bytes).map_err(|_| SidecarError::InvalidFormat)?;
                if disk.version != VERSION {
                    return Err(SidecarError::InvalidFormat);
                }
                if disk.library != identity(self.library).0 {
                    return Err(SidecarError::WrongLibrary);
                }
                disk.threads
            }
            None => Vec::new(),
        };
        state.install_bundled_comments(self.library, threads)?;
        self.baseline = Some(bytes);
        Ok(())
    }

    pub(super) fn save(&mut self, state: &EditorState) -> Result<(), SidecarError> {
        if state.bundled_library_id() != Some(self.library) {
            return Err(SidecarError::WrongLibrary);
        }
        let path = self.path()?;
        let expected = self.baseline.as_ref().ok_or(SidecarError::NoBaseline)?;
        if !state
            .bundled_comment_status()
            .is_some_and(BundledCommentStatus::has_unsaved_edits)
        {
            return Err(BundledCommentDataError::Unavailable.into());
        }
        let bytes = serde_json::to_vec(&WriteBundle {
            version: VERSION,
            library: identity(self.library).0,
            threads: state.review_comments(),
        })
        .map_err(|_| SidecarError::InvalidFormat)?;
        if bytes.len() > MAX_BUNDLED_COMMENT_FILE_BYTES {
            return Err(SidecarError::TooLarge);
        }
        atomic_save(&path, &bytes, expected.as_deref())?;
        self.baseline = Some(Some(bytes));
        Ok(())
    }
}

fn check_type(path: &Path, directory: bool) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if (directory && metadata.is_dir()) || (!directory && metadata.is_file()) => {
            Ok(true)
        }
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular profile entry",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn read_bounded(path: &Path) -> Result<Option<Vec<u8>>, SidecarError> {
    if !check_type(path, false)? {
        return Ok(None);
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a regular sidecar").into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_BUNDLED_COMMENT_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BUNDLED_COMMENT_FILE_BYTES {
        return Err(SidecarError::TooLarge);
    }
    Ok(Some(bytes))
}

fn atomic_save(path: &Path, bytes: &[u8], expected: Option<&[u8]>) -> Result<(), SidecarError> {
    let parent = path.parent().expect("profile child has a parent");
    fs::create_dir_all(parent)?;
    check_type(parent, true)?;
    let (temp_path, mut temp) = create_sibling_temp(path).map_err(|_| SidecarError::Commit)?;
    let result = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temp.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        temp.write_all(bytes)?;
        temp.sync_all()?;
        drop(temp);
        // A changed, non-regular or corrupt replacement is not our baseline
        // to overwrite. This is not a multi-process merge protocol.
        if expected != read_bounded(path)?.as_deref() {
            return Err(SidecarError::ChangedOnDisk);
        }
        replace_file(&temp_path, path).map_err(|_| SidecarError::Commit)?;
        #[cfg(unix)]
        if let Ok(directory) = File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp_path);
    }
    result
}

#[cfg(test)]
#[path = "bundled_comment_file_tests.rs"]
mod tests;
