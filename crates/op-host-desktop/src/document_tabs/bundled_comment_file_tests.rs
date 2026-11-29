use super::*;
use op_editor_core::comment_ui;

const STARTER: BundledLibraryId = BundledLibraryId::Starter;

fn bound(root: &Path) -> FileBinding {
    FileBinding::for_test(STARTER, ConfigStore::at(root))
}

fn sidecar(root: &Path) -> PathBuf {
    root.join(identity(STARTER).1)
}

fn bundle() -> EditorState {
    EditorState::new().into_bundled_library()
}

fn post(state: &mut EditorState, text: &str, timestamp: u64) {
    let anchor = comment_ui::comment_anchor_at(state, None, [20.0, 30.0]);
    comment_ui::begin_comment_draft(state, anchor);
    comment_ui::comment_insert_str(state, text, timestamp);
    assert_eq!(comment_ui::comment_submit(state, timestamp), Some(Ok(true)));
}

#[test]
fn bundled_comment_file_roundtrips_in_the_bound_profile_only() {
    let scratch = tempfile::tempdir().unwrap();
    let profile_a = scratch.path().join("a");
    let profile_b = scratch.path().join("b");
    let mut state = bundle();
    let mut binding = bound(&profile_a);
    binding.load(&mut state).unwrap();
    assert!(!profile_a.exists(), "opening alone creates no profile file");
    post(&mut state, "Profile A feedback", 1);
    binding.save(&state).unwrap();
    state.acknowledge_bundled_comment_save(STARTER, true);
    let path = sidecar(&profile_a);
    let disk: DiskBundle = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(disk.version, VERSION);
    assert_eq!(disk.library, identity(STARTER).0);
    assert_eq!(disk.threads, state.review_comments());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    let mut reopened = bundle();
    bound(&profile_a).load(&mut reopened).unwrap();
    assert_eq!(reopened.review_comments(), state.review_comments());
    assert_eq!(
        reopened.bundled_comment_status(),
        Some(BundledCommentStatus::Saved)
    );
    let mut other = bundle();
    bound(&profile_b).load(&mut other).unwrap();
    assert!(other.review_comments().is_empty());
    assert!(!profile_b.exists());
    assert!(matches!(
        binding.load(&mut EditorState::new()),
        Err(SidecarError::WrongLibrary)
    ));
}

#[test]
fn bundled_comment_file_does_not_replace_a_changed_baseline() {
    let scratch = tempfile::tempdir().unwrap();
    let mut binding = bound(scratch.path());
    let mut state = bundle();
    binding.load(&mut state).unwrap();
    post(&mut state, "First comment", 1);
    binding.save(&state).unwrap();
    state.acknowledge_bundled_comment_save(STARTER, true);
    let path = sidecar(scratch.path());
    let baseline = fs::read(&path).unwrap();
    let external = br#"{"version":1,"library":"openpencil-starter","threads":[]}"#;
    fs::write(&path, external).unwrap();
    post(&mut state, "Unsaved comment", 2);

    assert!(matches!(
        binding.save(&state),
        Err(SidecarError::ChangedOnDisk)
    ));
    assert_eq!(fs::read(&path).unwrap(), external);
    assert_eq!(
        fs::read_dir(scratch.path()).unwrap().count(),
        1,
        "failed write cleans up the sibling temp"
    );
    state.acknowledge_bundled_comment_save(STARTER, false);
    assert!(state.bundled_comment_status().unwrap().has_unsaved_edits());
    assert_eq!(
        state.review_comments()[1].messages[0].text,
        "Unsaved comment"
    );

    fs::write(&path, baseline).unwrap();
    binding.save(&state).unwrap();
    state.acknowledge_bundled_comment_save(STARTER, true);
    let mut reopened = bundle();
    bound(scratch.path()).load(&mut reopened).unwrap();
    assert_eq!(reopened.review_comments().len(), 2);
    assert_eq!(
        reopened.review_comments()[1].messages[0].text,
        "Unsaved comment"
    );
}

#[test]
fn bundled_comment_file_rejects_bad_unknown_or_oversized_stores_without_writing() {
    let scratch = tempfile::tempdir().unwrap();
    let path = sidecar(scratch.path());
    let mut state = bundle();
    let mut binding = bound(scratch.path());
    fs::write(&path, b"{").unwrap();
    assert!(matches!(
        binding.load(&mut state),
        Err(SidecarError::InvalidFormat)
    ));
    assert!(matches!(
        binding.save(&state),
        Err(SidecarError::NoBaseline)
    ));
    assert_eq!(fs::read(&path).unwrap(), b"{");

    fs::write(
        &path,
        br#"{"version":9,"library":"openpencil-starter","threads":[]}"#,
    )
    .unwrap();
    assert!(matches!(
        binding.load(&mut state),
        Err(SidecarError::InvalidFormat)
    ));
    fs::write(
        &path,
        br#"{"version":1,"library":"not-the-bundle","threads":[]}"#,
    )
    .unwrap();
    assert!(matches!(
        binding.load(&mut state),
        Err(SidecarError::WrongLibrary)
    ));
    let oversized = vec![b' '; MAX_BUNDLED_COMMENT_FILE_BYTES + 1];
    fs::write(&path, &oversized).unwrap();
    assert!(matches!(
        binding.load(&mut state),
        Err(SidecarError::TooLarge)
    ));
    assert_eq!(fs::read(path).unwrap(), oversized);
}

#[cfg(unix)]
#[test]
fn bundled_comment_file_refuses_symlinked_root_or_leaf() {
    use std::os::unix::fs::symlink;

    let scratch = tempfile::tempdir().unwrap();
    let it = scratch.path().join("not-profile-data");
    fs::write(&it, b"untouched").unwrap();
    let peer = scratch.path().join("real-profile");
    fs::create_dir(&peer).unwrap();
    let root = scratch.path().join("profile-link");
    symlink(&peer, &root).unwrap();
    symlink(&it, sidecar(&peer)).unwrap();
    let mut state = bundle();
    for path in [root, peer] {
        assert!(matches!(
            bound(&path).load(&mut state),
            Err(SidecarError::Io(_))
        ));
    }
    assert_eq!(fs::read(it).unwrap(), b"untouched");
}
