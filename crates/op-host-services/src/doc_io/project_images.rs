//! Resolve only document-referenced files under an operator-granted root.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use jian_ops_schema::PenDocument;
use op_editor_core::project_images::{
    relative_image_sources, resolve_relative_path, ProjectImageBuilder, ProjectImages,
};

pub struct ProjectImageLoad {
    pub images: ProjectImages,
    pub requested: usize,
}

impl ProjectImageLoad {
    pub fn has_unresolved(&self) -> bool {
        self.images.len() < self.requested
    }
}

/// Opening a file authorizes its containing directory only. The optional
/// root comes from an explicit local directory picker or the daemon's
/// startup arguments, never from document JSON or a browser request.
pub fn load_project_images(
    document: &PenDocument,
    document_path: &Path,
    root: Option<&Path>,
) -> io::Result<ProjectImageLoad> {
    let sources = relative_image_sources(document);
    let requested = sources.len();
    let parent = document_path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing document parent"))?;
    let base = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    }
    .canonicalize()?;
    let file_name = document_path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing document name"))?;
    let document_path = base.join(file_name);
    let root = match root {
        Some(root) => root.canonicalize()?,
        None => base,
    };
    if !root.is_dir()
        || !document_path.starts_with(&root)
        || !document_path.canonicalize()?.starts_with(&root)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the project folder must contain the document",
        ));
    }
    let Some(relative_document): Option<Vec<&str>> = document_path
        .strip_prefix(&root)
        .ok()
        .and_then(|path| path.iter().map(|part| part.to_str()).collect())
    else {
        return Ok(ProjectImageLoad {
            images: ProjectImages::default(),
            requested,
        });
    };
    let mut builder = ProjectImageBuilder::default();
    for source in sources {
        let limit = builder.byte_limit();
        if limit == 0 {
            break;
        }
        let Some(parts) = resolve_relative_path(&relative_document, &source) else {
            continue;
        };
        let relative: PathBuf = parts.iter().collect();
        if let Ok(bytes) = read_project_file(&root, &relative, limit) {
            builder.insert_bytes(source, &bytes);
        }
    }
    Ok(ProjectImageLoad {
        images: builder.finish(),
        requested,
    })
}

pub(super) fn read_project_file(root: &Path, relative: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file_path = root.join(relative).canonicalize()?;
    if !file_path.starts_with(root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "file outside project",
        ));
    }
    let file = open_canonical_file(root, &file_path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a bounded regular file",
        ));
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeds budget",
        ));
    }
    Ok(bytes)
}

#[cfg(unix)]
pub(super) fn open_canonical_file(_root: &Path, path: &Path) -> io::Result<File> {
    use rustix::fs::{openat, Mode, OFlags};
    // Re-open canonical components without following links. If a component
    // is replaced with a symlink after canonicalization, fail instead of
    // reading outside the grant. NONBLOCK also avoids opening a FIFO that
    // was swapped in before the regular-file check.
    let mut directory = File::open("/")?;
    let mut parts = path.iter().skip(1).peekable();
    while let Some(part) = parts.next() {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        if parts.peek().is_none() {
            return Ok(File::from(openat(&directory, part, flags, Mode::empty())?));
        }
        directory = File::from(openat(
            &directory,
            part,
            flags | OFlags::DIRECTORY,
            Mode::empty(),
        )?);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "missing file name",
    ))
}

#[cfg(windows)]
pub(super) fn open_canonical_file(root: &Path, path: &Path) -> io::Result<File> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;

    if !path.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular file",
        ));
    }
    let file = File::open(path)?;
    let mut name = vec![0u16; 32_768];
    // SAFETY: The handle is live and the buffer has the passed length.
    let len = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            name.as_mut_ptr(),
            name.len() as u32,
            0,
        )
    } as usize;
    if len == 0 || len >= name.len() {
        return Err(io::Error::last_os_error());
    }
    let resolved = PathBuf::from(std::ffi::OsString::from_wide(&name[..len]));
    if !resolved.starts_with(root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "file outside project",
        ));
    }
    Ok(file)
}

#[cfg(not(any(unix, windows)))]
pub(super) fn open_canonical_file(_root: &Path, _path: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "project files are not supported",
    ))
}

#[cfg(test)]
mod tests;
