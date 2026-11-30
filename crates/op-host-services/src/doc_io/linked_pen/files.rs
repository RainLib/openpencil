use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use op_pen_loader::payload::linked_pen::{
    LinkedPenDocument, LinkedPenError, LinkedPenIssue, LinkedPenSources, PenImportManifest,
    MAX_BOUND_BYTES, MAX_DOCUMENT_BYTES,
};

use super::super::atomic_file::{create_sibling_temp, replace_file};
use super::super::project_images::open_canonical_file;
use super::LinkedPenSessionError as Error;

pub(super) fn pen_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pen"))
}

pub(super) fn is_library_name(path: &Path) -> bool {
    const SUFFIX: &str = ".lib.pen";
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.get(name.len().checked_sub(SUFFIX.len())?..))
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(SUFFIX))
}

fn directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn file_error(path: &Path, error: io::Error) -> Error {
    Error::File {
        path: path.to_owned(),
        error,
    }
}

pub(super) fn path_identity(path: &Path) -> Option<PathBuf> {
    path.canonicalize()
        .ok()
        .or_else(|| Some(directory(path).canonicalize().ok()?.join(path.file_name()?)))
}

pub(super) fn read_pen_candidate(path: &Path) -> Result<Option<(PathBuf, Vec<u8>)>, Error> {
    if !pen_extension(path) {
        return Ok(None);
    }
    let root = directory(path)
        .canonicalize()
        .map_err(|e| file_error(path, e))?;
    let canonical = path.canonicalize().map_err(|e| file_error(path, e))?;
    if canonical.parent() != Some(root.as_path()) {
        return Err(file_error(
            path,
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "native Pen consumer resolves outside its parent directory",
            ),
        ));
    }
    let bytes =
        read_bounded(&root, &canonical, MAX_DOCUMENT_BYTES).map_err(|e| file_error(path, e))?;
    Ok(Some((canonical, bytes)))
}

pub(super) fn parse_linked_consumer(bytes: &[u8]) -> Result<Option<LinkedPenDocument<'_>>, Error> {
    match LinkedPenDocument::parse(bytes) {
        Ok(document)
            if document.imports().declarations().next().is_some()
                || document.has_variant_sets() =>
        {
            Ok(Some(document))
        }
        Ok(_) => Ok(None),
        Err(LinkedPenError::NotNativePen) => {
            // A manifest on an unsupported wire version cannot safely fall
            // back into the importer that discards that manifest.
            let root: serde_json::Value =
                serde_json::from_slice(bytes).map_err(LinkedPenError::Json)?;
            if root
                .get("imports")
                .and_then(serde_json::Value::as_object)
                .is_some_and(|imports| !imports.is_empty())
            {
                return Err(LinkedPenError::NotNativePen.into());
            }
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

fn read_bounded(root: &Path, canonical: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = open_canonical_file(root, canonical)?;
    read_regular_file(file, limit)
}

fn read_regular_file(file: File, limit: usize) -> io::Result<Vec<u8>> {
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a regular Pen file",
        ));
    }
    let over_limit = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "linked Pen file exceeds the byte budget",
        )
    };
    if meta.len() > limit as u64 {
        return Err(over_limit());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(over_limit());
    }
    Ok(bytes)
}

#[derive(Clone, Default)]
pub(super) struct Bindings {
    pub(super) sources: LinkedPenSources,
    pub(super) paths: BTreeMap<String, Vec<PathBuf>>,
    pub(super) issues: Vec<LinkedPenIssue>,
    pub(super) invalid_aliases: BTreeSet<String>,
}

impl Bindings {
    pub(super) fn bind_selected(
        &mut self,
        consumer: &Path,
        alias: String,
        source: &Path,
    ) -> Result<(), Error> {
        // Relocation replaces this alias's snapshot; it does not consume
        // the quota for the retired and selected files simultaneously.
        let used: usize = self
            .sources
            .iter()
            .filter(|(bound, _)| bound.as_str() != alias)
            .map(|(_, bytes)| bytes.len())
            .sum();
        let available = MAX_BOUND_BYTES.saturating_sub(used).min(MAX_DOCUMENT_BYTES);
        if available == 0 {
            return Err(LinkedPenError::SizeLimit("total bound library bytes").into());
        }
        let bytes = read_bounded(directory(consumer), source, available)
            .map_err(|error| file_error(source, error))?;
        self.paths.insert(alias.clone(), vec![source.to_owned()]);
        self.invalid_aliases.remove(&alias);
        self.issues.retain(|issue| {
            !matches!(issue,
            LinkedPenIssue::InvalidSource { alias: invalid, .. } if invalid == &alias)
        });
        self.sources.insert(alias, bytes.into());
        Ok(())
    }
}

pub(super) fn bind_libraries(consumer: &Path, imports: &PenImportManifest) -> Bindings {
    let root = directory(consumer);
    let mut bindings = Bindings::default();
    let mut available = MAX_BOUND_BYTES;
    for (alias, relative_uri) in imports.declarations() {
        // The manifest parser already excludes schemes, traversal, escapes and
        // absolute paths. Checking the canonical result also contains symlinks.
        let declared = root.join(relative_uri);
        let mut paths = Vec::new();
        if is_library_name(&declared) {
            paths.push(declared.clone());
        }
        let source = library_path(root, consumer, &declared).and_then(|canonical| {
            paths.push(canonical.clone());
            if available == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "linked Pen source budget exhausted",
                ));
            }
            read_bounded(root, &canonical, available.min(MAX_DOCUMENT_BYTES))
        });
        if !paths.is_empty() {
            bindings.paths.insert(alias.into(), paths);
        }
        match source {
            Ok(bytes) => {
                available -= bytes.len();
                bindings.sources.insert(alias.into(), bytes.into());
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // The projection emits MissingSource for this declared alias.
            }
            Err(error) => {
                bindings.invalid_aliases.insert(alias.into());
                bindings.issues.push(LinkedPenIssue::InvalidSource {
                    alias: alias.into(),
                    relative_uri: relative_uri.into(),
                    error: error.to_string(),
                });
            }
        }
    }
    bindings
}

/// Convert the chosen file to an explicitly downward URI, using the same
/// canonical containment check as reopening declared libraries.
pub(super) fn select_library(
    consumer: &Path,
    source: &Path,
    imports: &PenImportManifest,
    bindings: Option<&Bindings>,
    relocating: Option<&str>,
) -> Result<(PathBuf, String), Error> {
    let root = directory(consumer);
    let canonical =
        library_path(root, consumer, source).map_err(|error| file_error(source, error))?;
    if !is_library_name(&canonical) {
        return Err(file_error(
            source,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "selected source must resolve to a .lib.pen file",
            ),
        ));
    }
    let same_source = |path: &Path| {
        path == canonical.as_path()
            || path
                .canonicalize()
                .is_ok_and(|resolved| resolved == canonical)
    };
    if bindings.is_some_and(|bound| {
        bound
            .paths
            .iter()
            .filter(|(alias, _)| Some(alias.as_str()) != relocating)
            .flat_map(|(_, paths)| paths)
            .any(|path| same_source(path))
    }) || imports
        .declarations()
        .any(|(alias, uri)| Some(alias) != relocating && same_source(&root.join(uri)))
    {
        return Err(Error::LibraryAlreadyLinked(canonical));
    }
    let relative_uri = canonical
        .strip_prefix(root)
        .expect("checked by library_path")
        .iter()
        .map(|part| part.to_str())
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            file_error(
                source,
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Pen library paths must be UTF-8",
                ),
            )
        })?
        .join("/");
    Ok((canonical, relative_uri))
}

fn library_path(root: &Path, consumer: &Path, declared: &Path) -> io::Result<PathBuf> {
    if !is_library_name(declared) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a .lib.pen source",
        ));
    }
    let canonical = declared.canonicalize()?;
    if canonical == root || canonical == consumer || !canonical.starts_with(root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "expected a library inside the consumer's directory and distinct from the consumer",
        ));
    }
    Ok(canonical)
}

/// List real files through directory handles, never through a browser path.
/// Only portable relative labels leave the daemon. Symlinks, other file
/// types, and excessive depth / count are deliberately outside this picker.
#[cfg(unix)]
pub(crate) fn selectable_libraries(consumer: &Path) -> io::Result<Vec<String>> {
    use rustix::fs::{openat, Dir, FileType, Mode, OFlags};

    const MAX_CHOICES: usize = 128;
    const MAX_ENTRIES: usize = 4096;
    const MAX_SUBDIRS: usize = 128;
    const MAX_DEPTH: usize = 6;
    const DIRECTORY: OFlags = OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    let root = directory(consumer);
    let mut pending = vec![(open_canonical_file(root, root)?, String::new(), 0)];
    let mut entries_left = MAX_ENTRIES;
    let mut subdirs_left = MAX_SUBDIRS;
    let mut choices = Vec::new();
    while let Some((parent, prefix, depth)) = pending.pop() {
        for entry in Dir::read_from(&parent)? {
            if entries_left == 0 || choices.len() == MAX_CHOICES {
                break;
            }
            entries_left -= 1;
            let entry = entry?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if !op_pen_loader::payload::linked_pen::portable_uri(name) {
                continue;
            }
            let relative = format!("{prefix}{name}");
            match entry.file_type() {
                FileType::Directory if depth < MAX_DEPTH && subdirs_left > 0 => {
                    if let Ok(fd) = openat(&parent, entry.file_name(), DIRECTORY, Mode::empty()) {
                        pending.push((fd.into(), format!("{relative}/"), depth + 1));
                        subdirs_left -= 1;
                    }
                }
                FileType::RegularFile if is_library_name(Path::new(name)) => {
                    choices.push(relative);
                }
                _ => {}
            }
        }
        if entries_left == 0 || choices.len() == MAX_CHOICES {
            break;
        }
    }
    choices.sort_unstable();
    Ok(choices)
}

/// Check legacy/canonical desktop Save routes, including Save As before a
/// target can be rebound. Neither this check nor a canonical Save loads any
/// libraries. Linked-session Save uses the original authored bytes instead.
pub fn guard_canonical_target(path: &Path) -> Result<(), Error> {
    if is_library_name(path) {
        return Err(Error::LibraryTarget(path.to_owned()));
    }
    let canonical = match path.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(file_error(path, error)),
    };
    if is_library_name(&canonical) {
        return Err(Error::LibraryTarget(path.to_owned()));
    }
    if !pen_extension(path) && !pen_extension(&canonical) {
        return Ok(());
    }
    let bytes = read_bounded(directory(&canonical), &canonical, MAX_DOCUMENT_BYTES)
        .map_err(|error| file_error(path, error))?;
    if parse_linked_consumer(&bytes)?.is_some() {
        return Err(Error::SessionRequired(path.to_owned()));
    }
    Ok(())
}

pub(super) fn replace_consumer(path: &Path, previous: &[u8], bytes: &[u8]) -> Result<(), Error> {
    let validate = || {
        let changed = || Error::ExternalChange(path.to_owned());
        if path.canonicalize().map_err(|_| changed())?.as_path() != path {
            return Err(changed());
        }
        let disk =
            read_bounded(directory(path), path, MAX_DOCUMENT_BYTES).map_err(|_| changed())?;
        if disk.as_slice() != previous {
            return Err(changed());
        }
        Ok(())
    };
    validate()?;
    if bytes == previous {
        return Ok(());
    }
    let (temporary, mut file) = create_sibling_temp(path)?;
    let result = (|| {
        file.write_all(bytes)
            .map_err(|error| file_error(path, error))?;
        file.sync_all().map_err(|error| file_error(path, error))?;
        drop(file);
        validate()?;
        replace_file(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Stage only the name the desktop picker authorized, never a symlink leaf.
/// On overwrite the bounded original bytes act as a compare-and-swap receipt.
pub(super) fn prepare_copy_target(path: &Path) -> Result<(PathBuf, Option<Vec<u8>>), Error> {
    if is_library_name(path) {
        return Err(Error::LibraryTarget(path.to_owned()));
    }
    let name = path
        .file_name()
        .filter(|_| pen_extension(path))
        .ok_or_else(|| Error::NativeCopyTarget(path.to_owned()))?;
    let parent = directory(path)
        .canonicalize()
        .map_err(|error| file_error(path, error))?;
    let target = parent.join(name);
    let found = match fs::symlink_metadata(&target) {
        Ok(meta) if meta.is_file() => {
            let canonical = target.canonicalize().map_err(|e| file_error(path, e))?;
            if canonical.parent() != Some(parent.as_path()) || is_library_name(&canonical) {
                return Err(Error::NativeCopyTarget(target));
            }
            let previous = read_bounded(&parent, &canonical, MAX_DOCUMENT_BYTES)
                .map_err(|e| file_error(&canonical, e))?;
            return Ok((canonical, Some(previous)));
        }
        Ok(_) => return Err(Error::NativeCopyTarget(target)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(file_error(&target, error)),
    };
    Ok((target, found))
}

pub(super) fn write_native_copy(
    path: &Path,
    previous: Option<&[u8]>,
    bytes: &[u8],
) -> Result<(), Error> {
    if let Some(previous) = previous {
        return replace_consumer(path, previous, bytes);
    }
    let (temporary, mut file) = create_sibling_temp(path)?;
    let result = (|| {
        file.write_all(bytes).map_err(|e| file_error(path, e))?;
        file.sync_all().map_err(|e| file_error(path, e))?;
        drop(file);
        // Link is atomic and does not replace a racing new destination.
        fs::hard_link(&temporary, path).map_err(|e| file_error(path, e))
    })();
    let _ = fs::remove_file(&temporary);
    result
}
