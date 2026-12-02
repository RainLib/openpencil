//! A desktop Save As copies the authored revision and opens a new binding.
//! The source session, file, insertion ledger and staged links are untouched.

use std::borrow::Cow;

use op_editor_core::pen_glsl::materialize_project_sources;
use op_editor_core::project_images::{
    relative_image_sources, resolve_relative_path, MAX_PROJECT_IMAGE_BYTES,
};

use super::*;
use LinkedPenSessionError as Error;

impl LinkedPenSession {
    /// The destination was chosen by the native Save dialog. Unlike Save,
    /// a copy can recover the in-memory draft even if the source changed
    /// externally. Every original dependency must retain its meaning.
    pub fn save_as_native(&self, state: &EditorState, path: &Path) -> Result<Self, Error> {
        if self.protects_library_target(path) {
            return Err(Error::LibraryTarget(path.to_owned()));
        }
        let (target, previous) = files::prepare_copy_target(path)?;
        if target == self.path {
            return Err(Error::NativeCopyTarget(target));
        }

        let raw = self.rebase_copy_manifest(&target)?;
        let authored = LinkedPenDocument::parse(&raw)?;
        let bindings = files::bind_libraries(&target, authored.imports());
        for (alias, _) in authored.imports().declarations() {
            if bindings.sources.get(alias) != self.bindings.sources.get(alias)
                || bindings.invalid_aliases.contains(alias)
                    != self.bindings.invalid_aliases.contains(alias)
                || (bindings.sources.contains_key(alias)
                    && bound_source(&bindings, alias) != bound_source(&self.bindings, alias))
            {
                return Err(dependency(&target, alias));
            }
        }
        let (catalogue, issues) = inspect_bindings(&authored, &bindings)?;
        let canvas = Arc::new(LinkedPenCanvas::new(
            raw,
            Arc::clone(&self.canvas.baseline),
            bindings.sources.clone(),
            catalogue,
            Some(&self.canvas),
        ));
        let saved = self
            .last_written
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let revision = canvas.authored_revision(&state.doc, &saved)?;
        if revision.has_insertions() {
            canvas.project_revision(&revision, &state.ui.variables.active_theme)?;
        }
        if target.parent() != self.path.parent() {
            validate_project_resources(&revision.bytes, &state.doc, &self.path, &target)?;
        }
        files::write_native_copy(&target, previous.as_deref(), &revision.bytes)?;
        canvas.admit(&revision);
        let written = revision.into_saved(&saved);
        Ok(Self {
            path: target,
            canvas,
            bindings,
            last_written: Arc::new(Mutex::new(written)),
            issues,
            pending_library_links: false,
        })
    }

    fn rebase_copy_manifest(&self, target: &Path) -> Result<Arc<[u8]>, Error> {
        let mut raw = Arc::clone(&self.canvas.raw);
        if target.parent() == self.path.parent() {
            return Ok(raw);
        }
        let aliases: Vec<_> = LinkedPenDocument::parse(&raw)?
            .imports()
            .declarations()
            .map(|(alias, _)| alias.to_owned())
            .collect();
        let parent = target
            .parent()
            .ok_or_else(|| Error::NativeCopyTarget(target.into()))?;
        for alias in aliases {
            let uri = bound_source(&self.bindings, &alias)
                .filter(|_| self.bindings.sources.contains_key(&alias))
                .and_then(|source| source.strip_prefix(parent).ok())
                .and_then(|relative| {
                    relative
                        .iter()
                        .map(|part| part.to_str())
                        .collect::<Option<Vec<_>>>()
                })
                .map(|parts| parts.join("/"))
                .ok_or_else(|| dependency(target, &alias))?;
            let authored = LinkedPenDocument::parse(&raw)?;
            if let Cow::Owned(bytes) = authored.relocate_library_import(&alias, &uri)? {
                raw = bytes.into();
            }
        }
        Ok(raw)
    }
}

fn bound_source<'a>(bindings: &'a files::Bindings, alias: &str) -> Option<&'a Path> {
    bindings.paths.get(alias)?.last().map(PathBuf::as_path)
}

fn dependency(path: &Path, resource: &str) -> Error {
    Error::NativeCopyDependency {
        path: path.to_owned(),
        dependency: resource.to_owned(),
    }
}

fn validate_project_resources(
    bytes: &[u8],
    live: &jian_ops_schema::PenDocument,
    original: &Path,
    target: &Path,
) -> Result<(), Error> {
    // Use the cold wire document as well as the editor shadow: a loaded
    // project GLSL program may be materialized in the latter.
    let source =
        std::str::from_utf8(bytes).map_err(|e| DocIoError::InvalidUtf8Document(e.to_string()))?;
    let mut authored = op_pen_loader::load_canonical(source)
        .map_err(LinkedPenError::Schema)?
        .value;
    let mut assets = relative_image_sources(&authored);
    assets.extend(relative_image_sources(live));
    materialize_project_sources(&mut authored, |uri| {
        assets.insert(uri.into());
        None
    });
    let mut checked_bytes = 0;
    for resource in assets {
        let source = project_resource(original, &resource);
        let destination = project_resource(target, &resource);
        if source == destination {
            continue;
        }
        // A copied project can already contain an exact mirror of its
        // image or shader. Read only bounded regular files in the two
        // granted folders, without staging additional files on Save As.
        let equivalent = source
            .zip(destination)
            .is_some_and(|(source, destination)| {
                compare_resources(original, &source, target, &destination, &mut checked_bytes)
                    .unwrap_or(false)
            });
        if !equivalent {
            return Err(dependency(target, &resource));
        }
    }
    Ok(())
}

fn compare_resources(
    original: &Path,
    source: &Path,
    target: &Path,
    destination: &Path,
    checked_bytes: &mut usize,
) -> Option<bool> {
    use super::super::project_images::read_project_file;
    use op_pen_loader::payload::linked_pen::MAX_BOUND_BYTES;

    let original_root = original.parent()?;
    let target_root = target.parent()?;
    let limit = MAX_BOUND_BYTES
        .saturating_sub(*checked_bytes)
        .min(MAX_PROJECT_IMAGE_BYTES);
    if limit == 0 {
        return None;
    }
    let contents = read_project_file(
        original_root,
        source.strip_prefix(original_root).ok()?,
        limit,
    )
    .ok()?;
    *checked_bytes += contents.len();
    read_project_file(
        target_root,
        destination.strip_prefix(target_root).ok()?,
        contents.len(),
    )
    .ok()
    .map(|copied| contents == copied)
}

fn project_resource(document: &Path, source: &str) -> Option<PathBuf> {
    let parent = document.parent()?;
    let name = document.file_name()?.to_str()?;
    let relative: PathBuf = resolve_relative_path(&[name], source)?
        .into_iter()
        .collect();
    let canonical = parent.join(relative).canonicalize().ok()?;
    (canonical.starts_with(parent) && canonical.is_file()).then_some(canonical)
}
