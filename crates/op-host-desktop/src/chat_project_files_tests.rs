use super::*;
use std::fs;
use std::io::Read;

fn put(root: &Path, name: &str, data: &[u8]) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, data).unwrap();
    path
}

fn grant(doc: &Path, root: Option<&Path>) -> ProjectScope {
    ProjectScope::grant(doc, root, &RootLimits::default()).unwrap()
}

#[test]
fn searches_the_design_parent_or_explicit_containing_folder_only() {
    let scratch = tempfile::Builder::new().prefix("r280-").tempdir().unwrap();
    let project = scratch.path().join("project");
    let doc = put(&project, "design/spec.op", b"synthetic document");
    put(&project, "design/refs/Brief.md", b"fixture a");
    put(&project, "src/components/Brief.md", b"fixture b");
    put(&project, "design/.env", b"invisible fixture");
    put(&project, "design/target/output.md", b"generated fixture");
    put(&project, "design/oversized.txt", &[0; 128]);
    put(
        &project,
        "third-party/.git",
        b"synthetic nested repository marker",
    );
    put(&project, "third-party/hidden.md", b"another project");
    let unrelated = scratch.path().join("unrelated");
    put(&unrelated, "outside.md", b"unrelated sibling project");
    let paths = |listing: ProjectListing| {
        listing
            .entries
            .into_iter()
            .map(|entry| entry.relative_path)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        paths(grant(&doc, None).scan(&doc, 32, || false).unwrap()),
        ["refs/Brief.md", "spec.op"]
    );
    assert_eq!(
        paths(
            grant(&doc, Some(&project))
                .scan(&doc, 32, || false)
                .unwrap()
        ),
        [
            "design/refs/Brief.md",
            "design/spec.op",
            "src/components/Brief.md"
        ]
    );
    assert!(ProjectScope::grant(&doc, Some(&unrelated), &RootLimits::default()).is_err());
}

#[test]
fn broad_and_private_folders_are_not_project_grants() {
    let scratch = tempfile::Builder::new().prefix("r280-").tempdir().unwrap();
    let home = scratch.path().join("home");
    let state = home.join("AppState");
    let doc = put(&home, "unfiled.op", b"synthetic");
    let daemon = put(&state, "daemon/fixture.op", b"synthetic daemon state");
    let project = put(&home, "design-project/design.op", b"synthetic project");
    let limits = RootLimits {
        broad: vec![home.canonicalize().unwrap()],
        private: vec![state.canonicalize().unwrap()],
    };
    assert!(ProjectScope::grant(&doc, None, &limits).is_err());
    assert!(ProjectScope::grant(&project, Some(&home), &limits).is_err());
    assert!(ProjectScope::grant(&daemon, None, &limits).is_err());
    assert!(ProjectScope::grant(&project, None, &limits).is_ok());
}

#[test]
fn rechecks_both_root_and_candidate_before_returning_a_readable_handle() {
    let scratch = tempfile::Builder::new().prefix("r280-").tempdir().unwrap();
    let root = scratch.path().join("project");
    let doc = put(&root, "design.op", b"synthetic");
    let file = put(&root, "refs/specific.md", b"fixture bytes");
    let scope = grant(&doc, None);
    let listing = scope.scan(&doc, 32, || false).unwrap();
    let entry = listing
        .entries
        .iter()
        .find(|entry| entry.name == "specific.md")
        .unwrap();
    let opened = scope.resolve(&doc, entry).unwrap();
    let mut bytes = Vec::new();
    (&opened.file).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"fixture bytes");
    assert!(opened.unchanged());
    drop(opened);
    let backup = root.join("prior.md");
    fs::rename(&file, &backup).unwrap();
    fs::write(&file, b"new same size").unwrap();
    assert!(scope.resolve(&doc, entry).is_err());
    // A new scan can see changed files. A new directory at the old path
    // cannot impersonate the already-granted project.
    let listing = scope.scan(&doc, 32, || false).unwrap();
    let entry = listing
        .entries
        .iter()
        .find(|entry| entry.name == "specific.md")
        .unwrap();
    fs::rename(&root, scratch.path().join("prior-project")).unwrap();
    put(&root, "design.op", b"synthetic");
    put(&root, "refs/specific.md", b"new same size");
    assert!(scope.resolve(&doc, entry).is_err());
    assert!(scope.scan(&doc, 32, || false).is_err());
}

#[cfg(unix)]
#[test]
fn excludes_links_and_refuses_a_symlink_swap_after_indexing() {
    use std::os::unix::fs::symlink;

    let scratch = tempfile::Builder::new().prefix("r280-").tempdir().unwrap();
    let root = scratch.path().join("project");
    let doc = put(&root, "design.op", b"synthetic");
    let candidate = put(&root, "refs/file.md", b"local synthetic file");
    let outside = put(
        scratch.path(),
        "outside/file.md",
        b"off-scope synthetic file",
    );
    symlink(&outside, root.join("alias.md")).unwrap();
    symlink(outside.parent().unwrap(), root.join("linked-dir")).unwrap();
    let scope = grant(&doc, None);
    let list = scope.scan(&doc, 128, || false).unwrap();
    assert_eq!(
        list.entries
            .iter()
            .map(|e| e.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["design.op", "refs/file.md"]
    );
    let entry = &list.entries[1];
    fs::remove_file(&candidate).unwrap();
    symlink(&outside, &candidate).unwrap();
    assert!(scope.resolve(&doc, entry).is_err());
    fs::rename(root.join("refs"), root.join("prior-refs")).unwrap();
    symlink(outside.parent().unwrap(), root.join("refs")).unwrap();
    assert!(scope.resolve(&doc, entry).is_err());
}

#[test]
fn bounds_results_and_can_cancel_between_entries() {
    let scratch = tempfile::Builder::new().prefix("r280-").tempdir().unwrap();
    let doc = put(scratch.path(), "design.op", b"synthetic");
    for i in 0..MAX_FILES + 10 {
        put(scratch.path(), &format!("fixture-{i:04}.md"), b"synthetic");
    }
    let scope = grant(&doc, None);
    let list = scope.scan(&doc, 32, || false).unwrap();
    assert!(list.limited);
    assert_eq!(list.entries.len(), MAX_FILES);
    assert!(list
        .entries
        .windows(2)
        .all(|w| w[0].relative_path < w[1].relative_path));
    let cancelled = scope.scan(&doc, 32, || true).unwrap();
    assert!(cancelled.limited && cancelled.entries.is_empty());
}
