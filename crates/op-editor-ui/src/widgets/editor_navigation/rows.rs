use super::{Action, View};
use crate::widgets::{editor_state_ext, Icon};
use jian_ops_schema::node::{PenNode, TextContent};
use op_editor_core::{pen_node_ext::PenNodeExt, EditorState, NodeId, ToolbarAction};

const MAX_RESULTS: usize = 256;

#[derive(Clone)]
pub(super) struct Row {
    pub action: Action,
    pub label: String,
    pub hint: &'static str,
    pub disabled_reason: Option<&'static str>,
    pub icon: Option<Icon>,
    pub group: Option<Group>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    File,
    Edit,
    View,
    Tools,
}

impl Group {
    pub fn label(self, state: &EditorState) -> &'static str {
        match self {
            Self::File => t(state, "menu.file"),
            Self::Edit => t(state, "menu.edit"),
            Self::View => t(state, "menu.view"),
            Self::Tools => "Tools",
        }
    }
}

impl Row {
    pub fn enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }
}

pub(super) fn t(state: &EditorState, key: &'static str) -> &'static str {
    editor_state_ext::translate(&state.editor_ui, key)
}

fn command_rows(state: &EditorState, view: View) -> Vec<Row> {
    use Action::*;
    use ToolbarAction::*;
    let no_selection = state
        .selection
        .is_empty()
        .then(|| t(state, "editorRail.nothingSelected"));
    let no_history = t(state, "editorRail.noHistory");
    let live = state.editor_ui.collab.phase == op_editor_core::CollabConnectionPhase::Active;
    let history_reason = |available: bool| {
        if live {
            Some(t(state, "editorRail.liveHistory"))
        } else if !available {
            Some(no_history)
        } else {
            None
        }
    };
    let row = |action, key, hint, disabled_reason, icon, group| Row {
        action,
        label: t(state, key).to_string(),
        hint,
        disabled_reason,
        icon: Some(icon),
        group: (view == View::Commands).then_some(group),
    };
    use Group::{Edit, File, Tools, View as ViewGroup};
    if view == View::Zoom {
        return [
            (ZoomStep(true), "statusbar.zoomIn", "Mod+Plus", None),
            (ZoomStep(false), "statusbar.zoomOut", "Mod+−", None),
            (ZoomFit, "editorRail.zoomFit", "Shift+1", None),
            (
                ZoomSelection,
                "editorRail.zoomSelection",
                "Shift+2",
                no_selection,
            ),
            (ZoomPercent(50), "editorRail.zoom50", "", None),
            (ZoomPercent(100), "editorRail.zoom100", "Mod+0", None),
            (ZoomPercent(200), "editorRail.zoom200", "", None),
        ]
        .into_iter()
        .map(|(action, label, hint, disabled_reason)| Row {
            action,
            label: t(state, label).into(),
            hint,
            disabled_reason,
            icon: None,
            group: None,
        })
        .collect();
    }
    let mut rows = if view == View::Commands {
        vec![
            Row {
                action: Dashboard,
                label: "Open dashboard".into(),
                hint: "",
                disabled_reason: None,
                icon: Some(Icon::LayoutGrid),
                group: Some(File),
            },
            row(
                Toolbar(Undo),
                "toolbar.undo",
                "Mod+Z",
                history_reason(state.history.can_undo()),
                Icon::Undo,
                Edit,
            ),
            row(
                Toolbar(Redo),
                "toolbar.redo",
                "Mod+Shift+Z",
                history_reason(state.history.can_redo()),
                Icon::Redo,
                Edit,
            ),
            row(
                Duplicate,
                "common.duplicate",
                "Mod+D",
                if live {
                    Some(t(state, "collab.gate.duplicate"))
                } else {
                    no_selection
                },
                Icon::Copy,
                Edit,
            ),
            row(
                Delete,
                "common.delete",
                "Delete",
                no_selection,
                Icon::Trash,
                Edit,
            ),
            row(
                Toolbar(FindLayers),
                "editorRail.findLayers",
                "Mod+F",
                None,
                Icon::Search,
                ViewGroup,
            ),
            row(
                Toolbar(ToggleSidebar),
                "editorRail.sidebar",
                "",
                None,
                Icon::PanelLeft,
                ViewGroup,
            ),
            row(
                Toolbar(ToggleVariablesPanel),
                "toolbar.variables",
                "",
                None,
                Icon::LayoutGrid,
                ViewGroup,
            ),
            row(
                Toolbar(ToggleDesignPanel),
                "editorRail.designNotes",
                "",
                None,
                Icon::FileSearch,
                ViewGroup,
            ),
            row(
                Toolbar(ToggleComments),
                "editorRail.comments",
                "C",
                None,
                Icon::Search,
                ViewGroup,
            ),
            row(
                MotionTimeline,
                "editorRail.motionTimeline",
                "M",
                None,
                Icon::History,
                ViewGroup,
            ),
        ]
    } else {
        Vec::new()
    };
    use op_editor_core::browser_layer;
    if view == View::Commands && browser_layer::authoring_available(state) {
        rows.push(row(
            Tool(op_editor_core::Tool::Browser),
            "editorRail.browser",
            "",
            None,
            Icon::Globe,
            Tools,
        ));
    }
    if view == View::Commands && browser_layer::can_present_selected(state) {
        rows.push(row(
            PresentBrowser,
            "editorRail.presentBrowser",
            "",
            None,
            Icon::Globe,
            ViewGroup,
        ));
    }
    if view == View::Commands && browser_layer::can_open_selected_in_sidebar(state) {
        rows.push(row(
            OpenBrowserSidebar,
            "editorRail.openBrowserSidebar",
            "Shift+Enter",
            None,
            Icon::Globe,
            ViewGroup,
        ));
    }
    rows.extend([
        row(
            ZoomPercent(100),
            "editorRail.zoom100",
            "Mod+0",
            None,
            Icon::Search,
            ViewGroup,
        ),
        row(
            ZoomPercent(50),
            "editorRail.zoom50",
            "",
            None,
            Icon::Search,
            ViewGroup,
        ),
        row(
            ZoomPercent(200),
            "editorRail.zoom200",
            "",
            None,
            Icon::Search,
            ViewGroup,
        ),
        row(
            ZoomFit,
            "editorRail.zoomFit",
            "Shift+1",
            None,
            Icon::Search,
            ViewGroup,
        ),
        row(
            ZoomSelection,
            "editorRail.zoomSelection",
            "Shift+2",
            no_selection,
            Icon::Search,
            ViewGroup,
        ),
    ]);
    if view == View::Commands {
        rows.extend([
            row(
                Tool(op_editor_core::Tool::Select),
                "editorRail.move",
                "V",
                None,
                Icon::Cursor,
                Tools,
            ),
            row(
                Tool(op_editor_core::Tool::Pen),
                "shapes.pen",
                "P",
                None,
                Icon::Pen,
                Tools,
            ),
        ]);
        // Embedded workbenches own their file-level navigation.
        if !crate::widgets::TopBar::for_editor_ui(&state.editor_ui).file_controls_visible() {
            rows.retain(|row| row.action != Dashboard);
        }
        if state.is_bundled_library() {
            rows.retain(|row| match &row.action {
                Tool(tool) => state.allows_canvas_tool(*tool),
                Toolbar(ToggleComments) => state.document_comments_available(),
                Duplicate | Delete | Toolbar(Undo | Redo) | MotionTimeline => false,
                _ => true,
            });
        }
    }
    rows
}

fn query_rows(state: &EditorState, query: &str) -> Vec<Row> {
    use crate::widgets::layer_panel_walkers::{icon_for_node, kind_label};
    if query.is_empty() {
        return Vec::new();
    }
    // Search the canonical tree, including descendants of collapsed
    // rows. Reverse siblings match the outliner's top-first layer order.
    let mut stack = vec![state.active_children().iter().rev()];
    let mut hits = Vec::new();
    while let Some(iter) = stack.last_mut() {
        let Some(node) = iter.next() else {
            stack.pop();
            continue;
        };
        let base = node.base();
        let id_match = base.id.to_lowercase() == query;
        let label = base
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| kind_label(node));
        let label_match = label.to_lowercase().contains(query);
        let mut snippet = None;
        if let PenNode::Text(text) = node {
            let content = match &text.content {
                TextContent::Plain(value) => std::borrow::Cow::Borrowed(value.as_str()),
                TextContent::Styled(segments) => std::borrow::Cow::Owned(
                    segments.iter().map(|s| s.text.as_str()).collect::<String>(),
                ),
            };
            if content.to_lowercase().contains(query) {
                snippet = Some(
                    content
                        .lines()
                        .find(|line| line.to_lowercase().contains(query))
                        .unwrap_or(&content)
                        .chars()
                        .take(120)
                        .collect::<String>(),
                );
            }
        }
        if id_match || label_match || snippet.is_some() {
            if let Some(id) = NodeId::new_opt(&base.id) {
                hits.push(Row {
                    action: Action::SelectLayer(id),
                    label: if !label_match && !id_match {
                        format!("{label} · {}", snippet.unwrap_or_default())
                    } else {
                        label.to_string()
                    },
                    hint: "",
                    disabled_reason: None,
                    icon: Some(icon_for_node(node)),
                    group: None,
                });
            }
            if hits.len() == MAX_RESULTS {
                break;
            }
        }
        if let Some(children) = node.children() {
            stack.push(children.iter().rev());
        }
    }
    hits
}

pub(super) fn rows(state: &EditorState, view: View) -> Vec<Row> {
    let query = state
        .editor_ui
        .editor_navigation
        .input
        .text()
        .trim()
        .to_lowercase();
    if view == View::Layers {
        return query_rows(state, &query);
    }
    let mut rows = command_rows(state, view);
    if view == View::Commands && !query.is_empty() {
        rows.retain(|row| row.label.to_lowercase().contains(&query));
    }
    rows
}
