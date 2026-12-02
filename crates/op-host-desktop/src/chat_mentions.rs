//! Desktop-only installed skill metadata and on-selection resolution. Browser
//! requests never consult these roots or receive their paths or skill bodies.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use op_ai_skills::frontmatter::{agent_skill_body, parse_agent_skill_metadata};
use op_editor_core::chat::composer_mentions::{ChatSkillRef, InstalledChatSkill};

const MAX_SKILLS: usize = 384;
const MAX_HEADER: u64 = 8192;
const MAX_SKILL_BYTES: u64 = 128 * 1024;

struct InstalledFile {
    skill: InstalledChatSkill,
    path: PathBuf,
}

#[derive(Default)]
struct InstalledCatalog {
    visible: Arc<Vec<InstalledChatSkill>>,
    files: Vec<InstalledFile>,
}

fn installed() -> &'static InstalledCatalog {
    static CATALOG: OnceLock<InstalledCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let Some(home) = dirs::home_dir() else {
            return InstalledCatalog::default();
        };
        // Includes the Codex/OpenCode install locations used by `op install`,
        // Claude's OpenPencil bundle cache, and the user skill roots.
        let roots = [
            home.join(".agents/skills"),
            std::env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".codex"))
                .join("skills"),
            home.join(".claude/skills"),
            home.join(".config/opencode/skills"),
            home.join(".cursor/skills"),
            home.join(".claude/plugins/cache/openpencil-skill/openpencil-skill"),
        ];
        discover(&roots)
    })
}

pub(crate) fn installed_skill_metadata() -> Arc<Vec<InstalledChatSkill>> {
    Arc::clone(&installed().visible)
}

pub(crate) fn load_installed_skill(id: &str, name: &str) -> Option<String> {
    installed().load(id, name)
}

impl InstalledCatalog {
    fn load(&self, id: &str, name: &str) -> Option<String> {
        let file = self.files.iter().find(|file| matches!(&file.skill.reference,
            ChatSkillRef::Installed { id: known_id, name: known_name } if known_id == id && known_name == name))?;
        let mut raw = String::new();
        regular_file(&file.path)?
            .take(MAX_SKILL_BYTES + 1)
            .read_to_string(&mut raw)
            .ok()?;
        if raw.len() as u64 > MAX_SKILL_BYTES || parse_agent_skill_metadata(&raw)?.0 != name {
            return None;
        }
        agent_skill_body(&raw)
    }
}

fn regular_file(path: &Path) -> Option<File> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_SKILL_BYTES {
        return None;
    }
    File::open(path).ok()
}

fn read_header(path: &Path) -> Option<(String, String)> {
    let mut header = String::new();
    for (i, line) in BufReader::new(regular_file(path)?.take(MAX_HEADER))
        .lines()
        .enumerate()
    {
        let line = line.ok()?;
        if i == 0 && line.trim() != "---" {
            return None;
        }
        header.push_str(&line);
        header.push('\n');
        if i != 0 && line.trim() == "---" {
            return parse_agent_skill_metadata(&header);
        }
    }
    None
}

fn discover(roots: &[PathBuf]) -> InstalledCatalog {
    let mut dirs_seen = HashSet::new();
    let mut names_seen = HashSet::new();
    let mut files = Vec::new();
    for root in roots {
        scan(root, 4, &mut dirs_seen, &mut names_seen, &mut files);
    }
    files.sort_by(|a, b| a.skill.reference.name().cmp(b.skill.reference.name()));
    let visible = Arc::new(files.iter().map(|file| file.skill.clone()).collect());
    InstalledCatalog { visible, files }
}

fn scan(
    dir: &Path,
    depth: u8,
    dirs: &mut HashSet<PathBuf>,
    names: &mut HashSet<String>,
    files: &mut Vec<InstalledFile>,
) {
    if dirs.len() >= MAX_SKILLS * 2 || files.len() >= MAX_SKILLS {
        return;
    }
    let Ok(dir) = dir.canonicalize() else {
        return;
    };
    if !dir.is_dir() || !dirs.insert(dir.clone()) {
        return;
    }
    let path = dir.join("SKILL.md");
    if let Some((name, description)) = read_header(&path) {
        if names.insert(name.clone()) {
            let id = format!("installed:{}", files.len());
            files.push(InstalledFile {
                skill: InstalledChatSkill {
                    reference: ChatSkillRef::Installed { id, name },
                    description,
                },
                path,
            });
        }
        return;
    }
    if depth == 0 {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        let mut paths: Vec<_> = entries
            .flatten()
            .take(MAX_SKILLS)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        paths.sort_unstable();
        for path in paths {
            scan(&path, depth - 1, dirs, names, files);
        }
    }
}

#[cfg(test)]
#[path = "chat_mentions_tests.rs"]
mod tests;
