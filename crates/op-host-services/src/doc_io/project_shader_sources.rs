//! A local document open grants its containing folder, not file URLs or
//! network requests carried in authored shader data.

use std::path::{Path, PathBuf};

use jian_ops_schema::PenDocument;
use op_editor_core::pen_glsl::{materialize_project_sources, MAX_SOURCE_BYTES};
use op_editor_core::project_images::resolve_relative_path;

pub(super) fn import(document: &mut PenDocument, path: &Path) {
    let Some((root, name)) = document_scope(path) else {
        return;
    };
    materialize_project_sources(document, |url| read_relative(&root, name, url));
}

/// Reuse the local document open grant for a path typed into its own card.
pub fn read_project_shader_source(path: &Path, source: &str) -> Option<String> {
    let (root, name) = document_scope(path)?;
    read_relative(&root, name, source)
}

fn document_scope(path: &Path) -> Option<(PathBuf, &str)> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
    else {
        return None;
    };
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let Ok(root) = parent.canonicalize() else {
        return None;
    };
    if !root
        .join(name)
        .canonicalize()
        .is_ok_and(|path| path.starts_with(&root))
    {
        return None;
    }
    Some((root, name))
}

fn read_relative(root: &Path, name: &str, url: &str) -> Option<String> {
    let relative: PathBuf = resolve_relative_path(&[name], url)?.iter().collect();
    let extension = relative.extension()?.to_str()?;
    if !["glsl", "frag", "fs", "vert"]
        .iter()
        .any(|kind| extension.eq_ignore_ascii_case(kind))
    {
        return None;
    }
    let contents =
        super::project_images::read_project_file(root, &relative, MAX_SOURCE_BYTES).ok()?;
    String::from_utf8(contents).ok()
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use jian_ops_schema::style::{PenEffect, PenShaderSource};
    use op_editor_core::{fills::node_effects, EditorState, Locale};

    use crate::doc_io::{load_editor_state, load_editor_state_without_thumbnails, save_to_path};

    const PROGRAM: &str = "#version 100\nvoid main() { gl_FragColor = vec4(1.0); }";

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn source(state: &EditorState, index: usize) -> &PenShaderSource {
        let PenEffect::Shader(shader) = &node_effects(&state.active_children()[0])[index] else {
            panic!("the Pen shader row was lost");
        };
        shader.pen_shader.as_ref().unwrap()
    }

    #[test]
    fn only_the_locally_opened_file_can_embed_shader_siblings_and_reopen_them() {
        let scratch = Scratch(
            std::env::temp_dir().join(format!("op-project-shader-source-{}", std::process::id(),)),
        );
        let project = scratch.0.join("project");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("局部.glsl"), PROGRAM).unwrap();
        fs::write(scratch.0.join("outside.glsl"), PROGRAM).unwrap();
        fs::write(
            project.join("large.glsl"),
            " ".repeat(super::MAX_SOURCE_BYTES + 1),
        )
        .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            scratch.0.join("outside.glsl"),
            project.join("symbolic.glsl"),
        )
        .unwrap();
        let pen = project.join("scene.pen");
        let original = serde_json::json!({
            "version":"2.26",
            "children":[{
                "type":"rectangle","id":"rectangle",
                "effect":[
                    {"type":"shader","url":"./%E5%B1%80%E9%83%A8.glsl"},
                    {"type":"shader","url":"../outside.glsl"},
                    {"type":"shader","url":"symbolic.glsl"},
                    {"type":"shader","url":"large.glsl"},
                    {"type":"shader","url":"https://example.invalid/source.glsl"}
                ]
            }]
        })
        .to_string();
        fs::write(&pen, &original).unwrap();

        let local = load_editor_state(&pen, Locale::EnUs).unwrap();
        assert_eq!(source(&local, 0).glsl.as_deref(), Some(PROGRAM));
        for i in 1..=4 {
            assert!(
                source(&local, i).glsl.is_none(),
                "disallowed or unbound row {i}"
            );
        }
        assert_eq!(fs::read_to_string(&pen).unwrap(), original);
        let node = serde_json::to_value(&local.active_children()[0]).unwrap();
        assert!(
            node.get("children").is_none(),
            "source lookup must not add children"
        );

        let online = load_editor_state_without_thumbnails(&pen, Locale::EnUs).unwrap();
        assert!(source(&online, 0).glsl.is_none());
        let canonical = scratch.0.join("portable.op");
        save_to_path(&local, &canonical).unwrap();
        fs::remove_file(project.join("局部.glsl")).unwrap();
        let reopened = load_editor_state(&canonical, Locale::EnUs).unwrap();
        assert_eq!(source(&reopened, 0), source(&local, 0));
        assert_eq!(source(&reopened, 1).url, "../outside.glsl");
        assert_eq!(source(&reopened, 1).glsl, None);
    }
}
