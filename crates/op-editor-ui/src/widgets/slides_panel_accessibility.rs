//! Accessible Slides navigation. Rows name their authored boards and share
//! the scroller's geometry with paint and hit-test. Tab and semantic focus
//! are not selection; plain arrows in the editor can select another slide.
use std::hash::{DefaultHasher, Hash, Hasher};

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{
    editor_ui_state::{editor_chrome_motion::ChromeControl, AssetCenterFocus},
    scene_template_catalog::TemplateScene,
    EditorState, LeftPanelTab, SlidesPanelTarget as Target,
};

use super::{
    deck_boards::{self, BoardChip},
    host_canvas_geometry as geometry, slides_panel_flow as flow, slides_panel_framing,
    SlidesPanelLayout,
};
use crate::{layout_scene::LayoutScene, Point2D, Rect};

// Reserved high namespaces, still below JavaScript's safe integer limit.
// In particular ordinary five-digit widget IDs can fall in Run Settings'
// model route, which reserves a contiguous range.
const KEY_NAMESPACE: u64 = 0x0005_0000_0000_0000;
pub const TREE: u64 = KEY_NAMESPACE;
const PRESENT: u64 = KEY_NAMESPACE + 1;
pub const EXPORT: u64 = KEY_NAMESPACE + 2;
pub const MENU: u64 = KEY_NAMESPACE + 3;
const EXPORT_ALL: u64 = KEY_NAMESPACE + 4;
const EXPORT_SELECTED: u64 = KEY_NAMESPACE + 5;
const ROW_PREFIX: u64 = 0x0004_0000_0000_0000;

pub fn is_row(id: u64) -> bool {
    id >> 48 == ROW_PREFIX >> 48
}

pub fn is_control(id: u64) -> bool {
    matches!(id, PRESENT | EXPORT | EXPORT_ALL | EXPORT_SELECTED) || is_row(id)
}

/// Paint geometry and identity resolved by the current platform host.
pub struct SlidesFrame {
    pub chips: Vec<BoardChip>,
    pub active: Option<usize>,
    pub layout: SlidesPanelLayout,
}

/// Platform tails retain their preview and file-action implementations.
pub struct HostRoutes<H> {
    pub panel: fn(&mut H, f32, f32) -> Option<SlidesFrame>,
    pub finish: fn(&mut H, flow::SlidesRelease, f32, f32, Option<usize>) -> bool,
    pub manual_tab: bool,
}

pub trait Host: super::editor_navigation_host::NavigationHost + Sized {
    const ROUTES: HostRoutes<Self>;
}

/// Route the visible left body before the general canvas wheel.
pub fn host_scroll<H: Host>(host: &mut H, point: Point2D, dy: f32, w: f32, h: f32) -> Option<bool> {
    let (_, _, now) = host.navigation_metrics();
    if let Some(changed) =
        super::left_assets_panel::scroll(host.navigation_state(), point, dy, w, h, now)
    {
        return Some(changed);
    }
    let slides = (H::ROUTES.panel)(host, w, h)?;
    flow::scroll(host.navigation_state(), Some(&slides.layout), point, dy)
}

fn finish_host_action<H: Host>(
    host: &mut H,
    outcome: flow::SlidesRelease,
    slides: &SlidesFrame,
    w: f32,
    h: f32,
) -> bool {
    slides_panel_framing::frame_activated_board(host, outcome, &slides.chips, (w, h));
    (H::ROUTES.finish)(host, outcome, w, h, slides.active)
}

/// Desktop owns the Tab handoff from the selected navigator tab. The
/// Web host lets its DOM mirror give the first visible row focus.
pub fn host_key<H: Host>(host: &mut H, key_text: &str, shift: bool) -> bool {
    let (w, h, now_ms) = host.navigation_metrics();
    let state = host.navigation_state();
    if !available(state, now_ms) {
        return false;
    }
    let panel = state.editor_ui.slides_panel;
    if key_text == "Escape"
        && !panel.export_menu_open
        && slides_panel_framing::owns_row_escape(state, (w, h), now_ms)
    {
        // Leave the row identifiable for the selection-clear rung, after
        // the editor's higher Escape tiers. Do not blur it in native Tab order.
        return false;
    }
    let tab_entry = H::ROUTES.manual_tab
        && key_text == "Tab"
        && state.editor_ui.editor_chrome_motion.keyboard_focus
            == Some(ChromeControl::WorkspaceTab(LeftPanelTab::Slides));
    if panel.focus.is_none() && !panel.export_menu_open && !tab_entry {
        return false;
    }
    let Some(slides) = (H::ROUTES.panel)(host, w, h) else {
        return false;
    };
    let state = host.navigation_state();
    let Some(outcome) = select_with_arrow(state, &slides, key_text, shift).or_else(|| {
        key(
            state,
            &slides.layout,
            slides.active,
            key_text,
            shift,
            H::ROUTES.manual_tab,
        )
    }) else {
        return false;
    };
    finish_host_action(host, outcome, &slides, w, h)
}

fn desktop_slides_domain(state: &EditorState) -> bool {
    super::editor_workspace::active(state)
        && !state.editor_ui.touch_chrome()
        && state.editor_ui.scenario != Some(TemplateScene::Card)
}

fn select_with_arrow(
    state: &mut EditorState,
    slides: &SlidesFrame,
    key: &str,
    shift: bool,
) -> Option<flow::SlidesRelease> {
    let reverse = match key {
        "ArrowLeft" | "ArrowUp" => true,
        "ArrowRight" | "ArrowDown" => false,
        _ => return None,
    };
    let panel = state.editor_ui.slides_panel;
    if shift
        || !desktop_slides_domain(state)
        || state.chat.focused
        || state.ui.property_focus.is_some()
        || panel.export_menu_open
        || panel.pressed.is_some()
        || panel.drag.is_some()
        || panel.scrollbar_grab.is_some()
        || !matches!(panel.focus, Some(Target::Slide(index)) if index < slides.chips.len())
        || slides.chips.len() < 2
    {
        return None;
    }
    // Selection, rather than the previous DOM/accessibility cursor, is
    // the anchor. An empty selection starts at the first authored slide.
    let count = slides.chips.len();
    let next = match state.selection.set.as_slice() {
        [] => 0,
        [id] => {
            let current = slides
                .chips
                .iter()
                .position(|chip| chip.id == id.as_str())?;
            (current + if reverse { count - 1 } else { 1 }) % count
        }
        _ => return None,
    };
    focus(state, &slides.layout, Target::Slide(next));
    Some(flow::SlidesRelease::Activate {
        index: next,
        framing: flow::SlideFraming::KeyboardSelection,
    })
}

/// Validate the live panel before moving semantic focus or running its action.
pub fn host_access_action<H: Host>(host: &mut H, id: u64, focus_only: bool) -> Option<bool> {
    if !is_control(id) {
        if focus_only && blur(host.navigation_state()) {
            host.navigation_invalidate();
        }
        return None;
    }
    let (w, h, now_ms) = host.navigation_metrics();
    if !available(host.navigation_state(), now_ms) {
        return Some(false);
    }
    let Some(slides) = (H::ROUTES.panel)(host, w, h) else {
        return Some(false);
    };
    let Some(target) = resolve(id, &slides.layout, &slides.chips) else {
        return Some(false);
    };
    host.navigation_blur();
    focus(host.navigation_state(), &slides.layout, target);
    if focus_only {
        host.navigation_invalidate();
        return Some(true);
    }
    let outcome = flow::activate(host.navigation_state(), target, true);
    Some(finish_host_action(host, outcome, &slides, w, h))
}

fn row_id(board: &BoardChip) -> u64 {
    let mut hash = DefaultHasher::new();
    board.id.hash(&mut hash);
    ROW_PREFIX | (hash.finish() & 0x0000_FFFF_FFFF_FFFF)
}

fn id(target: Target, chips: &[BoardChip]) -> Option<NodeId> {
    Some(NodeId(match target {
        Target::Slide(index) => row_id(chips.get(index)?),
        Target::Present => PRESENT,
        Target::ExportMenu => EXPORT,
        Target::ExportAllSlides => EXPORT_ALL,
        Target::ExportSelectedSlides => EXPORT_SELECTED,
        _ => return None,
    }))
}

fn enabled(target: Target, layout: &SlidesPanelLayout) -> bool {
    match target {
        Target::Slide(index) => layout.visible_row_rect(index).is_some(),
        Target::Present => layout.actions.present.size.x > 0.0,
        Target::ExportMenu => layout.actions.export.size.x > 0.0,
        Target::ExportAllSlides | Target::ExportSelectedSlides => {
            layout.actions.menu.is_some() && layout.actions.row_enabled(target)
        }
        _ => false,
    }
}

pub fn resolve(raw: u64, layout: &SlidesPanelLayout, chips: &[BoardChip]) -> Option<Target> {
    let target = match raw {
        PRESENT => Target::Present,
        EXPORT => Target::ExportMenu,
        EXPORT_ALL => Target::ExportAllSlides,
        EXPORT_SELECTED => Target::ExportSelectedSlides,
        _ if is_row(raw) => Target::Slide(chips.iter().position(|chip| row_id(chip) == raw)?),
        _ => return None,
    };
    (enabled(target, layout)
        && (layout.actions.menu.is_none()
            || matches!(
                target,
                Target::ExportMenu | Target::ExportAllSlides | Target::ExportSelectedSlides
            )))
    .then_some(target)
}

pub fn focus(state: &mut EditorState, layout: &SlidesPanelLayout, target: Target) {
    let desktop_slides = desktop_slides_domain(state);
    let ui = &mut state.editor_ui;
    ui.editor_chrome_motion.keyboard_focus = None;
    // Tab can pass through the closed gallery trigger before the rail.
    // A live Slides focus must not hand the semantic tree back to it.
    if desktop_slides
        && !ui.scene_template_center.open
        && ui.scene_template_center.chrome_focus == AssetCenterFocus::Trigger
    {
        ui.scene_template_center.chrome_focus = AssetCenterFocus::Editor;
    }
    let panel = &mut ui.slides_panel;
    panel.focus = Some(target);
    panel.focus_visible = true;
    if let Target::Slide(index) = target {
        panel.scroll.offset = layout.reveal_offset(index);
    }
}

pub fn blur(state: &mut EditorState) -> bool {
    let panel = &mut state.editor_ui.slides_panel;
    panel.focus_visible = false;
    panel.focus.take().is_some()
}

fn control(role: Role, rect: Rect, label: impl Into<Box<str>>, actionable: bool) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node.set_bounds(accesskit::Rect {
        x0: f64::from(rect.origin.x),
        y0: f64::from(rect.origin.y),
        x1: f64::from(rect.origin.x + rect.size.x),
        y1: f64::from(rect.origin.y + rect.size.y),
    });
    if actionable {
        node.add_action(Action::Focus);
        node.add_action(Action::Click);
    }
    node
}

pub fn available(state: &EditorState, now_ms: u64) -> bool {
    !super::editor_menus::higher_surface(state, now_ms)
        && !super::editor_menus::layer_open(state)
        && !super::editor_menus::shape_open(state)
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    scene: &LayoutScene,
    rail: Rect,
    viewport: (f32, f32),
    now_ms: u64,
) {
    let (w, h) = viewport;
    if !available(state, now_ms) {
        return;
    }
    let chips = flow::slides(state);
    let Some(layout) = flow::layout(state, &chips, scene, rail, h) else {
        return;
    };
    let active =
        deck_boards::active_chip_index(&chips, scene, state, geometry::canvas_rect(state, w, h));
    let panel_focus = state.editor_ui.slides_panel.focus;
    let mut rows = Vec::new();
    let labels = flow::tab_row_desc(state);
    for (index, bounds) in layout.visible_rows() {
        let board = &chips[index];
        let name = if board.name.is_empty() {
            format!("{}", index + 1)
        } else {
            board.name.clone()
        };
        let mut row = control(Role::TreeItem, bounds, name, true);
        row.set_selected(
            state
                .selection
                .contains(&op_editor_core::NodeId::new(board.id.clone())),
        );
        row.set_position_in_set(index + 1);
        row.set_size_of_set(chips.len());
        rows.push((NodeId(row_id(board)), row));
    }
    let mut list = control(Role::Tree, layout.list, labels.slides_label, false);
    list.set_children(rows.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    let stop = panel_focus
        .filter(|target| matches!(target, Target::Slide(_)) && enabled(*target, &layout))
        .or_else(|| {
            active
                .map(Target::Slide)
                .filter(|target| enabled(*target, &layout))
        })
        .and_then(|target| id(target, &chips))
        .or_else(|| rows.first().map(|(id, _)| *id));
    if let Some(stop) = stop {
        list.set_active_descendant(stop);
    }
    let actions = flow::action_labels(state, layout.actions.selected_slides);
    let mut export = control(Role::Button, layout.actions.export, actions.export, true);
    export.set_expanded(layout.actions.menu.is_some());
    let mut root_children = vec![NodeId(TREE), NodeId(PRESENT), NodeId(EXPORT)];
    let mut nodes = vec![
        (NodeId(TREE), list),
        (
            NodeId(PRESENT),
            control(Role::Button, layout.actions.present, actions.present, true),
        ),
    ];
    nodes.extend(rows);
    if let Some(bounds) = layout.actions.menu {
        let mut menu = control(Role::Menu, bounds, actions.export, false);
        menu.set_children(vec![NodeId(EXPORT_ALL), NodeId(EXPORT_SELECTED)]);
        export.set_controls(vec![NodeId(MENU)]);
        root_children.push(NodeId(MENU));
        nodes.push((NodeId(MENU), menu));
        for (index, (target, label)) in [
            (Target::ExportAllSlides, actions.export_all),
            (
                Target::ExportSelectedSlides,
                actions.export_selected.as_str(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = layout
                .actions
                .menu_row_rect(index)
                .expect("laid-out menu row");
            let enabled = enabled(target, &layout);
            let mut row = control(Role::MenuItem, rect, label, enabled);
            if !enabled {
                row.set_disabled();
            }
            nodes.push((id(target, &chips).expect("fixed menu id"), row));
        }
    }
    nodes.push((NodeId(EXPORT), export));
    if !state.chat.focused && state.ui.property_focus.is_none() {
        if let Some(focus) = panel_focus
            .filter(|target| enabled(*target, &layout))
            .and_then(|target| id(target, &chips))
        {
            tree.focus = focus;
        }
    }

    if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == 0) {
        let mut children = root.children().to_vec();
        // After the complete tab strip, before the Inspector and canvas.
        let position = children
            .iter()
            .rposition(|id| {
                matches!(
                    id.0,
                    1012 | crate::workspace_accessibility::LIBRARIES_TAB_ID
                )
            })
            .map_or(1, |i| i + 1);
        children.splice(position..position, root_children);
        root.set_children(children);
    }
    tree.nodes.extend(nodes);
}

/// Return the same actions as pointer release. The browser handles
/// ordinary Tab order using the mirror; the native keyboard advances
/// only once the user has entered the Slides rail.
pub fn key(
    state: &mut EditorState,
    layout: &SlidesPanelLayout,
    active: Option<usize>,
    key: &str,
    shift: bool,
    tab_in_host: bool,
) -> Option<flow::SlidesRelease> {
    let panel = state.editor_ui.slides_panel;
    if layout.actions.menu.is_some() {
        let all = Target::ExportAllSlides;
        let last = if layout.actions.selected_enabled {
            Target::ExportSelectedSlides
        } else {
            all
        };
        let current = panel.focus.filter(|t| *t == all || *t == last);
        let next = match key {
            "Escape" => {
                state.editor_ui.slides_panel.close_export_menu();
                focus(state, layout, Target::ExportMenu);
                return Some(flow::SlidesRelease::Cancelled);
            }
            "Home" => all,
            "End" => last,
            "Tab" | "ArrowDown" | "ArrowUp" => {
                let reverse = key == "ArrowUp" || (key == "Tab" && shift);
                match current {
                    None if reverse => last,
                    None => all,
                    Some(t) if t == all => last,
                    _ => all,
                }
            }
            "Enter" | " " => {
                if let Some(current) = current {
                    return Some(flow::activate(state, current, true));
                }
                all
            }
            _ => return None,
        };
        focus(state, layout, next);
        return Some(flow::SlidesRelease::Cancelled);
    }
    if layout.count == 0 {
        return None;
    }
    let first = || {
        active
            .filter(|index| layout.visible_row_rect(*index).is_some())
            .or_else(|| layout.visible_rows().first().map(|(index, _)| *index))
            .map_or(Target::Present, Target::Slide)
    };
    let next = match (key, panel.focus) {
        ("Enter" | " ", Some(target)) if enabled(target, layout) => {
            return Some(flow::activate(state, target, true));
        }
        ("ArrowDown", Some(Target::Slide(index))) => {
            Target::Slide((index + 1).min(layout.count - 1))
        }
        ("ArrowUp", Some(Target::Slide(index))) => Target::Slide(index.saturating_sub(1)),
        ("Home", Some(Target::Slide(_))) => Target::Slide(0),
        ("End", Some(Target::Slide(_))) => Target::Slide(layout.count - 1),
        ("Tab", Some(Target::Slide(_))) if tab_in_host && !shift => Target::Present,
        ("Tab", Some(Target::ExportMenu)) if tab_in_host && shift => Target::Present,
        ("Tab", Some(Target::Present)) if tab_in_host && shift => first(),
        ("Tab", Some(Target::Present)) if tab_in_host => Target::ExportMenu,
        ("Tab", Some(Target::Slide(_))) if tab_in_host && shift => {
            blur(state);
            state.editor_ui.editor_chrome_motion.keyboard_focus =
                Some(ChromeControl::WorkspaceTab(LeftPanelTab::Slides));
            return Some(flow::SlidesRelease::Cancelled);
        }
        ("Tab", None)
            if tab_in_host
                && !shift
                && state.editor_ui.editor_chrome_motion.keyboard_focus
                    == Some(ChromeControl::WorkspaceTab(LeftPanelTab::Slides)) =>
        {
            first()
        }
        ("Tab" | "Escape", Some(_)) if tab_in_host && blur(state) => return None,
        _ => return None,
    };
    focus(state, layout, next);
    Some(flow::SlidesRelease::Cancelled)
}
