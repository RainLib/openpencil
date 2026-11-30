//! Resolve an explicit local address without changing the HTTP(S) policy.

use std::path::{Component, Path, PathBuf};

use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum LocalPreviewError {
    #[error("Save the design or enter an absolute path to open a local page.")]
    UnsavedDesign,
    #[error("Enter a valid path to a local HTML page.")]
    InvalidPath,
    #[error("This local HTML page could not be found or opened.")]
    Unavailable,
}

#[derive(Clone, Debug)]
pub(super) struct LocalPreview {
    pub(super) entry: Url,
    pub(super) read_scope: Url,
    directory: Option<PathBuf>,
    file: PathBuf,
}

impl LocalPreview {
    /// Match only explicit local addresses. `port/path` and bare hostnames
    /// keep their normal address-field interpretation.
    pub(super) fn from_input(
        input: &str,
        document: Option<&Path>,
    ) -> Option<Result<Self, LocalPreviewError>> {
        let input = input.trim_matches(' ');
        let relative = input.starts_with("./") || input.starts_with("../");
        let absolute = input.starts_with('/') && !input.starts_with("//");
        let file_url = input
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"));
        (relative || absolute || file_url).then(|| {
            if input.chars().any(char::is_control) || input.contains('\\') {
                return Err(LocalPreviewError::InvalidPath);
            }
            if file_url {
                let url = Url::parse(input).map_err(|_| LocalPreviewError::InvalidPath)?;
                let path = url
                    .to_file_path()
                    .map_err(|()| LocalPreviewError::InvalidPath)?;
                return Self::from_path(&path, url.query(), url.fragment());
            }
            let base = if relative {
                document
                    .and_then(Path::parent)
                    .ok_or(LocalPreviewError::UnsavedDesign)?
            } else {
                Path::new("")
            };
            let path = base.join(input);
            if is_html(&path) && path.is_file() {
                return Self::from_path(&path, None, None);
            }
            let (before_fragment, fragment) = split_suffix(input, '#');
            let (path, query) = split_suffix(before_fragment, '?');
            Self::from_path(&base.join(path), query, fragment)
        })
    }

    fn from_path(
        path: &Path,
        query: Option<&str>,
        fragment: Option<&str>,
    ) -> Result<Self, LocalPreviewError> {
        if !is_html(path) {
            return Err(LocalPreviewError::InvalidPath);
        }
        let file = path
            .canonicalize()
            .ok()
            .filter(|file| file.is_file() && is_html(file))
            .ok_or(LocalPreviewError::Unavailable)?;
        // Allow the explicitly opened page's own sibling assets. A page at
        // the filesystem root is allowed to read just the selected file.
        let directory = file
            .parent()
            .filter(|parent| parent.parent().is_some())
            .map(Path::to_path_buf);
        let mut entry = Url::from_file_path(&file).map_err(|()| LocalPreviewError::InvalidPath)?;
        let read_scope = match directory.as_ref() {
            Some(dir) => {
                Url::from_directory_path(dir).map_err(|()| LocalPreviewError::InvalidPath)?
            }
            None => entry.clone(),
        };
        entry.set_query(query);
        entry.set_fragment(fragment);
        Ok(Self {
            entry,
            read_scope,
            directory,
            file,
        })
    }

    pub(super) fn permits_html(&self, url: &Url) -> bool {
        let Some(file) = url
            .to_file_path()
            .ok()
            .and_then(|path| path.canonicalize().ok())
        else {
            return false;
        };
        file.is_file()
            && is_html(&file)
            && (file == self.file
                || self
                    .directory
                    .as_ref()
                    .is_some_and(|dir| file.starts_with(dir)))
    }
}

/// Grants live only in a single Browser session. A directly submitted file
/// can start a local visit. Connections follow that visit's scope, not all
/// previously opened folders. Real back/forward navigation can revisit them.
#[derive(Default)]
pub(super) struct LocalAccess {
    scopes: Vec<LocalPreview>,
    direct: Option<PathBuf>,
}

impl LocalAccess {
    pub(super) fn begin(&mut self, preview: LocalPreview) {
        self.direct = Some(preview.file.clone());
        if !self
            .scopes
            .iter()
            .any(|scope| scope.read_scope == preview.read_scope)
        {
            self.scopes.push(preview);
        }
    }

    pub(super) fn clear_direct(&mut self) {
        self.direct = None;
    }

    pub(super) fn permits_action(
        &mut self,
        target: &Url,
        source: Option<&Url>,
        main: bool,
        history: bool,
    ) -> bool {
        if main
            && self
                .direct
                .as_ref()
                .is_some_and(|requested| target.to_file_path().ok().as_ref() == Some(requested))
        {
            self.clear_direct();
            return true;
        }
        self.scopes.iter().any(|scope| {
            scope.permits_html(target)
                && ((main && history) || source.is_some_and(|source| scope.permits_html(source)))
        })
    }

    pub(super) fn permits_result(&self, url: &Url) -> bool {
        self.scopes.iter().any(|scope| scope.permits_html(url))
    }

    pub(super) fn reload(&self, url: &Url) -> Option<LocalPreview> {
        let scope = self.scopes.iter().find(|scope| scope.permits_html(url))?;
        Some(LocalPreview {
            entry: url.clone(),
            read_scope: scope.read_scope.clone(),
            directory: scope.directory.clone(),
            file: url.to_file_path().ok()?.canonicalize().ok()?,
        })
    }
}

pub(super) fn display_address(url: &Url, document: Option<&Path>) -> String {
    let Ok(target) = url.to_file_path() else {
        return url.as_str().to_owned();
    };
    let Some(document_dir) = document
        .and_then(Path::parent)
        .and_then(|dir| dir.canonicalize().ok())
    else {
        return url.as_str().to_owned();
    };
    let mut target_parts = target.components().peekable();
    let mut doc_parts = document_dir.components().peekable();
    while target_parts.peek().is_some() && target_parts.peek() == doc_parts.peek() {
        target_parts.next();
        doc_parts.next();
    }
    let up = doc_parts.count();
    let tail: PathBuf = target_parts.collect();
    if tail.as_os_str().is_empty() || tail.components().any(|part| part == Component::RootDir) {
        return url.as_str().to_owned();
    }
    let Some(tail) = tail.to_str() else {
        return url.as_str().to_owned();
    };
    // Use the encoded file URL whenever shortening would change the file
    // name on a later submit or address-history selection.
    if tail.contains(['?', '#']) {
        return url.as_str().to_owned();
    }
    let mut short = if up == 0 {
        "./".to_owned()
    } else {
        "../".repeat(up)
    };
    short.push_str(tail);
    if let Some(query) = url.query() {
        short.push('?');
        short.push_str(query);
    }
    if let Some(fragment) = url.fragment() {
        short.push('#');
        short.push_str(fragment);
    }
    short
}

fn is_html(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["html", "htm", "xhtml"]
                .iter()
                .any(|html| ext.eq_ignore_ascii_case(html))
        })
}

fn split_suffix(input: &str, mark: char) -> (&str, Option<&str>) {
    input
        .split_once(mark)
        .map_or((input, None), |(path, suffix)| (path, Some(suffix)))
}

#[cfg(test)]
mod tests {
    use std::fs::{create_dir_all, write};

    use super::*;

    #[test]
    fn explicit_local_paths_resolve_against_the_document_and_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let design = tmp.path().join("design/fixture.op");
        create_dir_all(design.parent().unwrap()).unwrap();
        let page = tmp.path().join("preview folder/index.html");
        create_dir_all(page.parent().unwrap()).unwrap();
        write(&page, "<!doctype html><title>Local preview</title>").unwrap();
        let preview = LocalPreview::from_input(
            "../preview folder/index.html?variant=mobile#demo",
            Some(&design),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            preview.entry.to_file_path().unwrap(),
            page.canonicalize().unwrap()
        );
        assert_eq!(preview.entry.query(), Some("variant=mobile"));
        assert_eq!(preview.entry.fragment(), Some("demo"));
        assert_eq!(
            display_address(&preview.entry, Some(&design)),
            "../preview folder/index.html?variant=mobile#demo",
        );
        for input in [page.to_str().unwrap(), preview.entry.as_str()] {
            assert!(LocalPreview::from_input(input, None).unwrap().is_ok());
        }
    }

    #[test]
    fn an_opened_page_cannot_navigate_to_unrelated_files_through_its_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let preview_dir = tmp.path().join("preview");
        create_dir_all(&preview_dir).unwrap();
        let index = preview_dir.join("index.html");
        let details = preview_dir.join("details.html");
        let other = tmp.path().join("unrelated.html");
        let text = preview_dir.join("notes.txt");
        for file in [&index, &details, &other, &text] {
            write(file, "fixture").unwrap();
        }
        let preview = LocalPreview::from_input(index.to_str().unwrap(), None)
            .unwrap()
            .unwrap();
        assert_eq!(
            preview.read_scope.to_file_path().unwrap(),
            preview_dir.canonicalize().unwrap()
        );
        assert!(preview.permits_html(&Url::from_file_path(details).unwrap()));
        assert!(!preview.permits_html(&Url::from_file_path(&other).unwrap()));
        assert!(!preview.permits_html(&Url::from_file_path(text).unwrap()));
        #[cfg(unix)]
        {
            let shortcut = preview_dir.join("shortcut.html");
            std::os::unix::fs::symlink(other, &shortcut).unwrap();
            assert!(!preview.permits_html(&Url::from_file_path(shortcut).unwrap()));
        }
    }

    #[test]
    fn nonlocal_and_missing_addresses_remain_distinct() {
        for input in [
            "example.org",
            "4192/index.html",
            "https://example.org",
            "//example.org",
        ] {
            assert!(LocalPreview::from_input(input, None).is_none());
        }
        assert!(matches!(
            LocalPreview::from_input("./index.html", None),
            Some(Err(LocalPreviewError::UnsavedDesign))
        ));
        assert!(matches!(
            LocalPreview::from_input("file://example.org/index.html", None),
            Some(Err(LocalPreviewError::InvalidPath))
        ));
    }

    #[test]
    fn only_host_submits_and_local_links_can_start_a_local_visit() {
        let tmp = tempfile::tempdir().unwrap();
        let site = tmp.path().join("site");
        let second = tmp.path().join("second");
        create_dir_all(&site).unwrap();
        create_dir_all(&second).unwrap();
        let disk_page = |path: &Path, name| {
            let file = path.join(name);
            write(&file, "<!doctype html>").unwrap();
            LocalPreview::from_input(file.to_str().unwrap(), None)
                .unwrap()
                .unwrap()
        };
        let first = disk_page(&site, "index.html");
        let linked = disk_page(&site, "details.html");
        let outside = disk_page(&second, "index.html");
        let remote = Url::parse("https://example.org/").unwrap();
        let mut access = LocalAccess::default();
        assert!(!access.permits_action(&first.entry, Some(&remote), true, false));
        access.begin(first.clone());
        assert!(!access.permits_action(&first.entry, Some(&remote), false, false));
        assert!(access.permits_action(&first.entry, Some(&remote), true, false));
        assert!(!access.permits_action(&first.entry, Some(&remote), true, false));
        assert!(access.permits_action(&linked.entry, Some(&first.entry), true, false));
        access.begin(outside.clone());
        assert!(access.permits_action(&outside.entry, None, true, false));
        assert!(!access.permits_action(&outside.entry, Some(&first.entry), true, false));
        assert!(access.permits_action(&outside.entry, Some(&remote), true, true));
        assert!(access.permits_result(&linked.entry));
        assert_eq!(access.reload(&linked.entry).unwrap().entry, linked.entry);
    }
}
