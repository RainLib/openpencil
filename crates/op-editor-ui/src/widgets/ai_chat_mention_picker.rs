//! Composer suggestions. Text input keeps focus, including at a live IME caret.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use std::collections::HashSet;

use op_editor_core::chat::composer_mentions::{
    ChatProjectFile, ChatProjectFiles, ChatSkillRef, MentionChoice, MentionKind, MentionMenu,
    MAX_CHAT_FONT_REFERENCES,
};
use op_editor_core::{EditorState, EditorUiState};

use super::ai_chat_panel_controls::draw_label;
use super::icons::{draw_icon, Icon};
use super::{AIChatHit, AIChatPlaceholder, PaintCx};
use crate::{Point2D, Rect};

const ROW: f32 = 25.0;
const INSET: f32 = 5.0;
const MAX_ROWS: usize = 8;

enum Row<'a> {
    Heading(&'static str),
    Note(&'static str),
    Attach,
    File(u32, &'a str),
    ProjectFile(&'a ChatProjectFile),
    ProjectFolder,
    Font(&'a str),
    Bundled(&'a str),
    Installed(&'a ChatSkillRef),
}

impl Row<'_> {
    fn label(&self) -> &str {
        match self {
            Self::Heading(s) | Self::Note(s) => s,
            Self::Attach => "Attach file…",
            Self::ProjectFile(file) => &file.name,
            Self::ProjectFolder => "Choose project folder…",
            Self::File(_, s) | Self::Font(s) | Self::Bundled(s) => s,
            Self::Installed(skill) => skill.name(),
        }
    }

    fn selectable(&self) -> bool {
        !matches!(self, Self::Heading(_) | Self::Note(_))
    }

    fn choice(&self) -> Option<MentionChoice> {
        Some(match self {
            Self::Attach => MentionChoice::FileChooser,
            Self::File(id, _) => MentionChoice::DocumentFile(*id),
            Self::ProjectFile(file) => MentionChoice::ProjectFile(file.id),
            Self::ProjectFolder => MentionChoice::ProjectFolderChooser,
            Self::Font(family) => MentionChoice::Font((*family).to_owned()),
            Self::Bundled(name) => MentionChoice::Skill(ChatSkillRef::Bundled((*name).to_owned())),
            Self::Installed(skill) => MentionChoice::Skill((*skill).clone()),
            Self::Heading(_) | Self::Note(_) => return None,
        })
    }
}

struct View<'a> {
    rows: Vec<Row<'a>>,
    first: usize,
    focus: Option<usize>,
    bounds: Rect,
}

fn read_rows<'a>(
    panel: &AIChatPlaceholder<'a>,
    ui: &'a EditorUiState,
    menu: MentionMenu,
    query: &str,
) -> Vec<Row<'a>> {
    let q = query.trim().to_lowercase();
    let matches = |text: &str| q.is_empty() || text.to_lowercase().contains(&q);
    let sources = &ui.chat_mention_sources;
    let mut rows = Vec::new();
    let group = |label, start, rows: &mut Vec<Row<'a>>| {
        if rows.len() > start {
            rows.insert(start, Row::Heading(label));
        }
    };
    match menu.kind {
        MentionKind::Skill => {
            if sources.bundled_skills.is_some()
                && sources.installed_skills.is_none()
                && q.is_empty()
            {
                rows.push(Row::Note("Web · Built-in skills only"));
            }
            if let Some(skills) = &sources.bundled_skills {
                let start = rows.len();
                rows.extend(
                    skills
                        .iter()
                        .filter(|entry| matches(&entry.name) || matches(&entry.description))
                        .map(|entry| Row::Bundled(&entry.name)),
                );
                group("Built-in skills", start, &mut rows);
            }
            if let Some(skills) = &sources.installed_skills {
                let start = rows.len();
                rows.extend(
                    skills
                        .iter()
                        .filter(|entry| {
                            matches(entry.reference.name()) || matches(&entry.description)
                        })
                        .map(|entry| Row::Installed(&entry.reference)),
                );
                group("Installed skills", start, &mut rows);
            }
            if sources.bundled_skills.is_none() && sources.installed_skills.is_none() {
                rows.push(Row::Note("Skill catalog unavailable"));
            }
            if rows.is_empty() {
                rows.push(Row::Note("No matching skills"));
            }
        }
        MentionKind::Context => {
            let can_attach = sources.attach_file
                && panel.state.pending_attachments.len() < op_editor_core::chat::MAX_ATTACHMENTS;
            if matches("Attach file") {
                rows.push(if can_attach {
                    Row::Attach
                } else if sources.attach_file {
                    Row::Note("Attachment limit reached")
                } else {
                    Row::Note("File chooser unavailable here")
                });
            }
            let start = rows.len();
            if let Some(files) = &sources.documents {
                if can_attach {
                    rows.extend(
                        files
                            .iter()
                            .filter(|entry| matches(&entry.name) || matches("saved document files"))
                            .map(|file| Row::File(file.id, &file.name)),
                    );
                }
                if q.is_empty() && files.is_empty() {
                    rows.push(Row::Note("No saved document tabs"));
                }
                group("Open editors", start, &mut rows);
            } else if q.is_empty() && sources.attach_file {
                rows.push(Row::Note("Local document files are desktop-only"));
            }
            if can_attach {
                if let Some(project) = &sources.project_files {
                    let start = rows.len();
                    if !matches!(project, ChatProjectFiles::NeedsSavedDesign)
                        && matches("Choose project folder")
                    {
                        rows.push(Row::ProjectFolder);
                    }
                    match project {
                        ChatProjectFiles::NeedsSavedDesign if q.is_empty() => {
                            rows.push(Row::Note("Save this design to browse its project"));
                        }
                        ChatProjectFiles::Loading => rows.push(Row::Note("Finding project files…")),
                        ChatProjectFiles::Unavailable => {
                            rows.push(Row::Note("Choose a project folder with this design"));
                        }
                        ChatProjectFiles::Ready { files, limited } => {
                            rows.extend(
                                files
                                    .iter()
                                    .filter(|file| {
                                        matches(&file.name) || matches(&file.relative_path)
                                    })
                                    .map(Row::ProjectFile),
                            );
                            if *limited {
                                rows.push(Row::Note("Project listing is limited"));
                            } else if q.is_empty() && files.is_empty() {
                                rows.push(Row::Note("No attachable project files"));
                            }
                        }
                        _ => {}
                    }
                    group("Workspace files", start, &mut rows);
                }
            }
            let start = rows.len();
            let mut seen = HashSet::new();
            let fonts = &panel.state.draft_context.font_families;
            rows.extend(
                sources
                    .document_fonts
                    .iter()
                    .flat_map(|names| names.iter())
                    .chain(ui.imported_font_families.iter())
                    .chain(ui.bundled_font_families.iter())
                    .chain(ui.system_font_families.iter())
                    .filter(|name| {
                        !name.trim().is_empty()
                            && (matches(name) || matches("fonts"))
                            && seen.insert(name.to_lowercase())
                    })
                    .filter(|name| !fonts.contains(name))
                    .filter(|_| fonts.len() < MAX_CHAT_FONT_REFERENCES)
                    .map(|name| Row::Font(name)),
            );
            if q.is_empty() && rows.len() == start {
                rows.push(Row::Note(if fonts.len() >= MAX_CHAT_FONT_REFERENCES {
                    "Font reference limit reached"
                } else {
                    "No more editor font families available"
                }));
            }
            group("Fonts", start, &mut rows);
            if rows.is_empty() {
                rows.push(Row::Note("No matching context"));
            }
        }
    }
    rows
}

impl<'a> View<'a> {
    fn new(panel: &AIChatPlaceholder<'a>, dock: Rect, height: f32) -> Option<Self> {
        let (menu, query) = panel.state.mention_query()?;
        let sources = &panel.mention_ui.chat_mention_sources;
        if !sources.attach_file
            && sources.bundled_skills.is_none()
            && sources.installed_skills.is_none()
        {
            return None;
        }
        if panel.is_minimized_panel() && !panel.composer_only {
            return None;
        }
        let input = panel.input_text_rect(dock);
        let w = (dock.size.x - 20.0).min(302.0);
        if w < 60.0 {
            return None;
        }
        let rows = read_rows(panel, panel.mention_ui, menu, query);
        let focus = if rows.get(menu.active).is_some_and(Row::selectable) {
            Some(menu.active)
        } else {
            rows.iter().position(Row::selectable)
        };
        let visible = rows.len().min(MAX_ROWS);
        let first = menu.first_visible.min(rows.len().saturating_sub(visible));
        let h = visible as f32 * ROW + 2.0 * INSET;
        let anchor_top = input.origin.y - panel.pre_draft_context_h(dock.size.x);
        let y = if anchor_top > h + 5.0 {
            anchor_top - h - 5.0
        } else {
            (input.origin.y + input.size.y + 5.0).min((height - h).max(0.0))
        };
        let x = input
            .origin
            .x
            .clamp(dock.origin.x, dock.origin.x + dock.size.x - w);
        Some(Self {
            rows,
            first,
            focus,
            bounds: Rect::xywh(x, y, w, h),
        })
    }

    fn row(&self, i: usize) -> Rect {
        Rect::xywh(
            self.bounds.origin.x + INSET,
            self.bounds.origin.y + INSET + ROW * i as f32,
            self.bounds.size.x - INSET * 2.0,
            ROW,
        )
    }

    fn hit(&self, point: Point2D) -> Option<usize> {
        (0..MAX_ROWS)
            .take(self.rows.len().saturating_sub(self.first))
            .find(|&i| self.row(i).contains(point))
            .map(|i| self.first + i)
    }
}

pub(super) fn press(
    state: &mut EditorState,
    dock: Rect,
    height: f32,
    point: Point2D,
    now: u64,
) -> bool {
    let panel = AIChatPlaceholder::from_editor(state);
    let Some(view) = View::new(&panel, dock, height) else {
        return false;
    };
    if !view.bounds.contains(point) {
        state.chat.close_mention_menu();
        return false;
    }
    if let Some(choice) = view.hit(point).and_then(|i| view.rows[i].choice()) {
        state.chat.accept_mention(choice, now);
    }
    true
}

pub(super) fn hover(
    state: &mut EditorState,
    dock: Rect,
    height: f32,
    point: Point2D,
) -> Option<bool> {
    let panel = AIChatPlaceholder::from_editor(state);
    let view = View::new(&panel, dock, height)?;
    let first = view.first;
    if !view.bounds.contains(point) {
        return None;
    }
    let hit = view.hit(point).filter(|&i| view.rows[i].selectable());
    let changed = hit.is_some() && hit != view.focus;
    if let Some(i) = hit {
        state.chat.set_mention_highlight(i, first);
    }
    Some(changed)
}

pub(super) fn scroll(
    state: &mut EditorState,
    dock: Rect,
    height: f32,
    point: Point2D,
    delta: f32,
) -> Option<bool> {
    let panel = AIChatPlaceholder::from_editor(state);
    let view = View::new(&panel, dock, height)?;
    if !view.bounds.contains(point) {
        return None;
    }
    let steps = (delta.abs() / ROW).ceil() as usize;
    let last = view.rows.len().saturating_sub(MAX_ROWS);
    let first = if delta > 0.0 {
        view.first.saturating_sub(steps)
    } else {
        view.first.saturating_add(steps).min(last)
    };
    let changed = first != view.first;
    let active = view
        .rows
        .iter()
        .enumerate()
        .skip(first)
        .take(MAX_ROWS)
        .find_map(|(i, row)| row.selectable().then_some(i))
        .unwrap_or(first);
    state.chat.set_mention_highlight(active, first);
    Some(changed)
}

pub(super) fn key(
    state: &mut EditorState,
    dock: Rect,
    height: f32,
    key: &str,
    (modified, shift, alt): (bool, bool, bool),
    now: u64,
) -> Option<bool> {
    let panel = AIChatPlaceholder::from_editor(state);
    let view = View::new(&panel, dock, height)?;
    if modified || alt {
        return (key == "Enter").then_some(true);
    }
    match key {
        "Escape" => {
            state.chat.close_mention_menu();
        }
        "Enter" if !shift => {
            if let Some(choice) = view.focus.and_then(|i| view.rows[i].choice()) {
                state.chat.accept_mention(choice, now);
            }
        }
        "ArrowDown" | "ArrowUp" if !shift => {
            let valid: Vec<_> = view
                .rows
                .iter()
                .enumerate()
                .filter_map(|(i, row)| row.selectable().then_some(i))
                .collect();
            if let Some(at) = view.focus.and_then(|i| valid.iter().position(|&j| i == j)) {
                let next = if key == "ArrowDown" {
                    (at + 1) % valid.len()
                } else {
                    (at + valid.len() - 1) % valid.len()
                };
                let active = valid[next];
                let mut first = view
                    .first
                    .min(active)
                    .max((active + 1).saturating_sub(MAX_ROWS));
                // Preserve the category label when focus lands at its start.
                if first == active && active > 0 && matches!(view.rows[active - 1], Row::Heading(_))
                {
                    first -= 1;
                }
                state.chat.set_mention_highlight(active, first);
            }
        }
        "Enter" | "Tab" => {
            state.chat.close_mention_menu();
            return None;
        }
        _ => return None,
    }
    Some(true)
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, dock: Rect, height: f32) {
    let Some(view) = View::new(panel, dock, height) else {
        return;
    };
    let theme = &panel.theme;
    let (fill, border) = theme.editor_panel_colors();
    cx.backend.fill_round_rect(view.bounds, 8.0, fill);
    cx.backend.stroke_round_rect(view.bounds, 8.0, border, 1.0);
    cx.backend.save();
    cx.backend.clip_round_rect(view.bounds, 8.0);
    for (offset, row) in view.rows.iter().skip(view.first).take(MAX_ROWS).enumerate() {
        let rect = view.row(offset);
        let active = view.focus == Some(offset + view.first);
        if active {
            cx.backend.fill_round_rect(rect, 5.0, theme.button_hover);
        }
        let (icon, prefix) = match row {
            Row::Attach | Row::File(..) | Row::ProjectFile(_) => (Some(Icon::Paperclip), ""),
            Row::Font(_) => (Some(Icon::Type), ""),
            Row::Bundled(_) | Row::Installed(_) => (None, "/"),
            _ => (None, ""),
        };
        let x = if let Some(icon) = icon {
            draw_icon(
                cx.backend,
                icon,
                rect.origin + Point2D::new(7.0, 5.5),
                14.0,
                theme.muted_foreground,
                1.3,
            );
            27.0
        } else {
            8.0
        };
        let mut label = format!("{prefix}{}", row.label());
        if matches!(row, Row::Heading(_)) {
            label.make_ascii_uppercase();
        }
        let font = if matches!(row, Row::Heading(_)) {
            10.0
        } else {
            12.0
        };
        let mut label_w = (rect.size.x - x - 6.0).max(0.0);
        if let Row::ProjectFile(file) = row {
            let location = file
                .relative_path
                .rsplit_once('/')
                .map_or("./", |(dir, _)| dir);
            let detail_font = 10.0;
            let detail_w = label_w * 0.42;
            let location = super::ai_chat_panel_footer::fit_footer_label(
                cx.backend,
                location,
                detail_font,
                detail_w,
            );
            draw_label(
                cx,
                &location,
                detail_font,
                theme.muted_foreground,
                rect.origin.x + rect.size.x - detail_w - 6.0,
                jian_widgets::centered_text_baseline_y(rect, detail_font),
            );
            label_w = (label_w - detail_w - 6.0).max(0.0);
        }
        let label =
            super::ai_chat_panel_footer::fit_footer_label(cx.backend, &label, font, label_w);
        let ink = if row.selectable() {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        draw_label(
            cx,
            &label,
            font,
            ink,
            rect.origin.x + x,
            jian_widgets::centered_text_baseline_y(rect, font),
        );
    }
    cx.backend.restore();
}

// Separate IDs from the Add to context modal. Do not move the accessibility
// tree's focus onto a suggestion: the platform text field owns the IME.
const MENU_ID: u64 = 0x000D_0100_0000_0000;
const FIRST_ROW: u64 = MENU_ID + 1;
const FIRST_CHIP: u64 = FIRST_ROW + MAX_ROWS as u64;
const MAX_CHIPS: u64 =
    (op_editor_core::chat::MAX_ATTACHMENTS + MAX_CHAT_FONT_REFERENCES + 2) as u64;
const PROJECT_ROW_ID: u64 = 0x000D_0101_0000_0000;
const PROJECT_FOLDER_ID: u64 = 0x000D_0102_0000_0000;

fn row_id(row: &Row<'_>, offset: usize) -> u64 {
    match row {
        Row::ProjectFile(file) => PROJECT_ROW_ID | u64::from(file.id),
        Row::ProjectFolder => PROJECT_FOLDER_ID,
        _ => FIRST_ROW + offset as u64,
    }
}

fn project_option(id: u64) -> bool {
    id == PROJECT_FOLDER_ID || (id & !u64::from(u32::MAX)) == PROJECT_ROW_ID
}

pub(crate) fn is_suggestion(id: u64) -> bool {
    (MENU_ID..FIRST_CHIP).contains(&id) || project_option(id)
}

fn chips<'a>(
    panel: &'a AIChatPlaceholder<'_>,
    dock: Rect,
) -> impl Iterator<Item = (Rect, AIChatHit, String)> + 'a {
    panel.pinned_context_chips(dock).into_iter().chain(
        panel
            .mention_row_bounds(dock)
            .into_iter()
            .flat_map(move |row| panel.mention_chips(row))
            .chain(panel.attachment_chip_targets(dock)),
    )
}

fn node(role: Role, label: &str, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node.set_bounds(accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    ));
    node
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    panel: &AIChatPlaceholder<'_>,
    dock: Rect,
    height: f32,
) {
    let Some(root) = tree.tree.as_ref().map(|t| t.root) else {
        return;
    };
    let chat_id = NodeId(crate::accessibility_regions::AI_CHAT_WIDGET_ID);
    let group_chips = panel.editor_column && tree.nodes.iter().any(|(id, _)| *id == chat_id);
    let Some((_, window)) = tree.nodes.iter_mut().find(|(id, _)| *id == root) else {
        return;
    };
    let mut children = window.children().to_vec();
    let mut added = Vec::new();
    if let Some(view) = View::new(panel, dock, height) {
        let label = match panel.state.mention_query().map(|(menu, _)| menu.kind) {
            Some(MentionKind::Skill) => "Chat skills",
            _ => "Chat context",
        };
        let mut popup = node(Role::ListBox, label, view.bounds);
        let mut rows = Vec::new();
        for (offset, row) in view.rows.iter().skip(view.first).take(MAX_ROWS).enumerate() {
            let id = NodeId(row_id(row, offset));
            let mut item = node(
                if row.selectable() {
                    Role::ListBoxOption
                } else {
                    Role::Label
                },
                row.label(),
                view.row(offset),
            );
            if row.selectable() {
                item.add_action(Action::Click);
                let selected = view.focus == Some(offset + view.first);
                item.set_selected(selected);
                if selected {
                    popup.set_active_descendant(id);
                }
            }
            if let Row::ProjectFile(file) = row {
                item.set_description(file.relative_path.as_str());
            }
            rows.push(id);
            added.push((id, item));
        }
        popup.set_children(rows);
        children.push(NodeId(MENU_ID));
        added.push((NodeId(MENU_ID), popup));
    }
    let mut chip_children = Vec::new();
    for (i, (rect, hit, label)) in chips(panel, dock).enumerate() {
        let id = NodeId(FIRST_CHIP + i as u64);
        let mut item = node(Role::Button, &format!("Remove {label}"), rect);
        if hit == AIChatHit::RemoveBrowserElement {
            item.set_description("Selected Browser element");
        }
        item.add_action(Action::Click);
        if group_chips {
            chip_children.push(id);
        } else {
            children.push(id);
        }
        added.push((id, item));
    }
    window.set_children(children);
    if let Some((_, chat)) = tree.nodes.iter_mut().find(|(id, _)| *id == chat_id) {
        if !chip_children.is_empty() {
            chip_children.extend_from_slice(chat.children());
            chat.set_children(chip_children);
        }
    }
    tree.nodes.extend(added);
}

pub(crate) fn host_action(
    host: &mut impl super::editor_navigation_host::NavigationHost,
    id: u64,
    focus: bool,
) -> Option<bool> {
    if !(FIRST_ROW..FIRST_CHIP + MAX_CHIPS).contains(&id) && !project_option(id) {
        return None;
    }
    if focus {
        return Some(false);
    }
    let (w, h, now) = host.navigation_metrics();
    let rect = host.navigation_composer(w, h)?;
    let state = host.navigation_state();
    let panel = AIChatPlaceholder::from_editor(state);
    if !project_option(id) && id >= FIRST_CHIP {
        let (_, hit, _) = chips(&panel, rect).nth((id - FIRST_CHIP) as usize)?;
        host.navigation_chat_hit(hit);
    } else {
        let view = View::new(&panel, rect, h)?;
        let choice = view
            .rows
            .iter()
            .skip(view.first)
            .take(MAX_ROWS)
            .enumerate()
            .find_map(|(offset, row)| {
                (row_id(row, offset) == id).then(|| row.choice()).flatten()
            })?;
        if !state.chat.accept_mention(choice, now) {
            return Some(false);
        }
    }
    host.navigation_invalidate();
    Some(true)
}

#[cfg(test)]
#[path = "ai_chat_mention_picker_tests.rs"]
mod tests;
