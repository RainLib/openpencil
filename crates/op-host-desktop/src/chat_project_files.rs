//! A bounded, metadata-only index of the active saved design's project.
//! Only the resolver opens a selected regular file for reading.

use super::chat_project_fs::{invalid, open_stamp, Directory, FileStamp, Identity};
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::{Component, Path, PathBuf};

const MAX_DEPTH: usize = 8;
const MAX_VISITS: usize = 4096;
const MAX_FILES: usize = 512;
const MAX_PATH_BYTES: usize = 320;

#[derive(Default)]
pub(super) struct RootLimits {
    /// Container folders are not project roots, but can contain projects.
    pub broad: Vec<PathBuf>,
    /// Internal config, state, and caches are never project context.
    pub private: Vec<PathBuf>,
}

impl RootLimits {
    fn allows(&self, root: &Path) -> bool {
        root.parent().and_then(Path::parent).is_some()
            && root.components().all(|component| match component {
                Component::Normal(name) => name.to_str().is_some_and(|s| !s.starts_with('.')),
                _ => true,
            })
            && !self.broad.iter().any(|path| path.starts_with(root))
            && !self
                .private
                .iter()
                .any(|path| path.starts_with(root) || root.starts_with(path))
    }
}

#[derive(Clone)]
pub(super) struct ProjectScope {
    root: PathBuf,
    identity: Identity,
    document: PathBuf,
    relative_document: PathBuf,
}

impl ProjectScope {
    pub fn grant(
        document: &Path,
        chosen_root: Option<&Path>,
        limits: &RootLimits,
    ) -> io::Result<Self> {
        let document_name = document.file_name().ok_or_else(invalid)?;
        let parent = document.parent().ok_or_else(invalid)?;
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        let parent = parent.canonicalize()?;
        let canonical_document = parent.join(document_name);
        let root = match chosen_root {
            Some(path) => path.canonicalize()?,
            None => parent,
        };
        let relative_document = canonical_document
            .strip_prefix(&root)
            .map_err(|_| invalid())?;
        if !limits.allows(&root) || document.canonicalize()? != canonical_document {
            return Err(invalid());
        }
        let dir = Directory::root(&root)?;
        let identity = dir.identity()?;
        let (parent, name) = descend(&dir, relative_document)?;
        if dir_for(&dir, &parent).stamp(name)?.identity.volume() != identity.volume() {
            return Err(invalid());
        }
        let relative_document = relative_document.to_owned();
        Ok(Self {
            root,
            identity,
            document: canonical_document,
            relative_document,
        })
    }

    fn recheck(&self, binding: &Path) -> io::Result<Directory> {
        if binding.canonicalize()? != self.document {
            return Err(invalid());
        }
        let root = Directory::root(&self.root)?;
        if root.identity()? != self.identity {
            return Err(invalid());
        }
        let (parent, name) = descend(&root, &self.relative_document)?;
        if dir_for(&root, &parent).stamp(name)?.identity.volume() != self.identity.volume() {
            return Err(invalid());
        }
        Ok(root)
    }

    /// Use one root handle and no-follow traversal, including after a rename
    /// or symlink swap between listing and the user's confirmation.
    pub fn resolve(&self, binding: &Path, entry: &ProjectEntry) -> io::Result<VerifiedFile> {
        let root = self.recheck(binding)?;
        let (parent, name) = descend(&root, &entry.path)?;
        let dir = dir_for(&root, &parent);
        if dir.stamp(name)? != entry.stamp {
            return Err(invalid());
        }
        let file = dir.read(name)?;
        if open_stamp(&file)? != entry.stamp {
            return Err(invalid());
        }
        Ok(VerifiedFile {
            file,
            stamp: entry.stamp,
        })
    }

    pub fn scan(
        &self,
        binding: &Path,
        max_file_bytes: u64,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<ProjectListing> {
        let root = self.recheck(binding)?;
        let mut scan = Scan {
            listing: ProjectListing::default(),
            document: &self.relative_document,
            volume: self.identity.volume(),
            remaining: MAX_VISITS,
            max_file_bytes,
            cancelled,
        };
        scan.directory(&root, Path::new(""), 0)?;
        scan.listing
            .entries
            .sort_unstable_by(|a, b| a.relative_path.cmp(&b.relative_path));
        Ok(scan.listing)
    }
}

// Entries come from this scanner, never from a draft string or an HTTP request.
pub(super) struct ProjectEntry {
    pub relative_path: String,
    pub name: String,
    pub path: PathBuf,
    stamp: FileStamp,
}

pub(super) struct VerifiedFile {
    pub file: File,
    stamp: FileStamp,
}

impl VerifiedFile {
    pub fn unchanged(&self) -> bool {
        open_stamp(&self.file).is_ok_and(|stamp| stamp == self.stamp)
    }
}

#[derive(Default)]
pub(super) struct ProjectListing {
    pub entries: Vec<ProjectEntry>,
    pub limited: bool,
}

struct Scan<'a, F> {
    listing: ProjectListing,
    document: &'a Path,
    volume: u64,
    remaining: usize,
    max_file_bytes: u64,
    cancelled: F,
}

impl<F: Fn() -> bool> Scan<'_, F> {
    fn directory(&mut self, dir: &Directory, relative: &Path, depth: usize) -> io::Result<()> {
        for name in dir.names()? {
            if (self.cancelled)() || self.remaining == 0 || self.listing.entries.len() == MAX_FILES
            {
                self.listing.limited = true;
                break;
            }
            self.remaining -= 1;
            let Ok(name) = name?.into_string() else {
                continue;
            };
            if !visible(&name) {
                continue;
            }
            let path = relative.join(&name);
            let relative_path = path
                .iter()
                .filter_map(OsStr::to_str)
                .collect::<Vec<_>>()
                .join("/");
            if relative_path.len() > MAX_PATH_BYTES {
                self.listing.limited = true;
                continue;
            }
            if let Ok(stamp) = dir.stamp(OsStr::new(&name)) {
                if stamp.identity.volume() == self.volume && stamp.len <= self.max_file_bytes {
                    self.listing.entries.push(ProjectEntry {
                        relative_path,
                        name,
                        path,
                        stamp,
                    });
                }
            } else if let Ok(child) = dir.child(OsStr::new(&name)) {
                if child.identity().is_ok_and(|id| id.volume() == self.volume)
                    && (!child.is_repo() || self.document.starts_with(&path))
                {
                    if depth == MAX_DEPTH {
                        self.listing.limited = true;
                    } else {
                        // One inaccessible child does not remove its siblings.
                        let _ = self.directory(&child, &path, depth + 1);
                    }
                }
            }
        }
        Ok(())
    }
}

fn visible(name: &str) -> bool {
    !name.starts_with('.')
        && !name.contains('\\')
        && !name.chars().any(char::is_control)
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "node_modules" | "target" | "dist" | "build" | "__pycache__"
        )
}

fn descend<'a>(root: &Directory, relative: &'a Path) -> io::Result<(Option<Directory>, &'a OsStr)> {
    let mut parts = relative.components().peekable();
    let mut dir = None;
    while let Some(Component::Normal(name)) = parts.next() {
        if parts.peek().is_none() {
            return Ok((dir, name));
        }
        dir = Some(dir_for(root, &dir).child(name)?);
    }
    Err(invalid())
}

fn dir_for<'a>(root: &'a Directory, dir: &'a Option<Directory>) -> &'a Directory {
    dir.as_ref().unwrap_or(root)
}

#[cfg(test)]
#[path = "chat_project_files_tests.rs"]
mod tests;
