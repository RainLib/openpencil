use super::*;

#[test]
fn nested_installed_skill_metadata_and_exact_body_are_resolved_from_fixture() {
    let temp = tempfile::tempdir().unwrap();
    let nested = temp.path().join("openpencil-skill/skills/demo-skill");
    fs::create_dir_all(&nested).unwrap();
    let path = nested.join("SKILL.md");
    fs::write(&path, "---\nname: demo-skill\ndescription: 'Synthetic layout helper'\n---\nUse the fixture spacing rule.\n").unwrap();
    let catalog = discover(&[temp.path().to_path_buf()]);
    let [skill] = catalog.visible.as_slice() else {
        panic!("one synthetic skill expected");
    };
    let ChatSkillRef::Installed { id, name } = &skill.reference else {
        panic!("installed skill expected");
    };
    assert_eq!(name, "demo-skill");
    assert_eq!(skill.description, "Synthetic layout helper");
    assert_eq!(
        catalog.load(id, name).as_deref(),
        Some("Use the fixture spacing rule.")
    );
    assert!(catalog.load("../../SKILL.md", name).is_none());
    fs::write(path, "---\nname: a-different-skill\n---\nNew file\n").unwrap();
    assert!(catalog.load(id, name).is_none());
}
