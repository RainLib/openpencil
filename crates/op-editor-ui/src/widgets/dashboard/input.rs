use op_editor_core::{
    editor_ui_state::{
        dashboard::{DashboardMotion, DashboardTab, DashboardTarget as Target},
        FileAction, SceneFilter,
    },
    figma_import_state::ImportSource,
    host_keyboard_transitions,
    svg_import::SvgLinearPlacement,
    EditorState,
};

use super::layout::DashboardLayout;
use crate::widgets::TopBar;
use crate::Point2D;

pub(crate) fn available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    super::super::editor_navigation::available(state)
        && !ui.scene_template_center.open
        && TopBar::for_editor_ui(ui).file_controls_visible()
}

pub(crate) fn input_motion(state: &EditorState, now_ms: u64) -> Option<DashboardMotion> {
    let ui = &state.editor_ui;
    let motion = ui.home.dashboard.motion(now_ms, ui.reduced_motion)?;
    available(state).then_some(motion)
}

pub(crate) fn open(state: &mut EditorState, now_ms: u64) -> bool {
    if !available(state) {
        return false;
    }
    let ui = &mut state.editor_ui;
    ui.file_menu_open = false;
    ui.file_menu.hover = None;
    ui.home.dashboard.open();
    state.chat.blur_input(now_ms);
    true
}

fn close(state: &mut EditorState, now_ms: u64) {
    let ui = &mut state.editor_ui;
    ui.home.dashboard.close(now_ms, ui.reduced_motion);
}

pub(super) fn activate(state: &mut EditorState, target: Target, now_ms: u64) -> bool {
    if !state.editor_ui.home.dashboard.interactive() {
        return false;
    }
    let ui = &mut state.editor_ui;
    let dashboard = &mut ui.home.dashboard;
    match target {
        Target::Close => close(state, now_ms),
        Target::Tab(tab) => {
            dashboard.tab = tab;
            dashboard.focus = Some(target);
            dashboard.hover = None;
        }
        Target::Grid | Target::List => {
            dashboard.list = target == Target::List;
            dashboard.focus = Some(target);
            dashboard.hover = None;
        }
        Target::Templates(scene) => {
            dashboard.leave_for_action();
            ui.open_scene_template_center(now_ms);
            let center = &mut ui.scene_template_center;
            center.tab = op_editor_core::AssetCenterTab::Templates;
            center.filter = scene.map_or(SceneFilter::All, SceneFilter::Scene);
        }
        Target::Figma | Target::Html => {
            dashboard.leave_for_action();
            host_keyboard_transitions::commit_editing_for_modal(state);
            let source = if target == Target::Figma {
                ImportSource::Figma
            } else {
                ImportSource::Html
            };
            host_keyboard_transitions::open_import_modal(&mut state.editor_ui, source);
        }
        _ => {
            let action = match target {
                Target::New => FileAction::New,
                Target::Open => FileAction::Open,
                Target::Studio => FileAction::Home,
                Target::Image => FileAction::ImportImageOrSvg(SvgLinearPlacement::SvgAppearance),
                Target::Recent(i)
                    if dashboard.tab == DashboardTab::Recents && i < ui.recent_files.len() =>
                {
                    FileAction::OpenRecent(i)
                }
                _ => return false,
            };
            dashboard.leave_for_action();
            ui.pending_file_action = Some(action);
        }
    }
    true
}

fn local(layout: &DashboardLayout, point: Point2D, scale: f32) -> Point2D {
    let pivot = layout.panel.origin + layout.panel.size * 0.5;
    pivot + (point - pivot) / scale
}

pub(crate) fn press(
    state: &mut EditorState,
    point: Point2D,
    w: f32,
    h: f32,
    now_ms: u64,
) -> Option<bool> {
    let ui = &state.editor_ui;
    let motion = input_motion(state, now_ms)?;
    if !ui.home.dashboard.interactive() {
        return Some(false);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if point.y < crate::widgets::TOP_BAR_HEIGHT && ui.document_tabs.is_some() {
        use crate::widgets::{editor_workspace, press_flow, TopBarHit};
        let bar = TopBar::for_editor_ui(ui);
        if let Some(hit @ TopBarHit::ActivateDocumentTab(_)) =
            bar.hit_test(editor_workspace::top_bar_rect(w), point)
        {
            press_flow::apply_shared_top_bar_hit(state, hit, now_ms);
            return Some(true);
        }
    }
    let layout = DashboardLayout::new(state, w, h);
    let point = local(&layout, point, motion.scale);
    if !layout.panel.contains(point) {
        close(state, now_ms);
        return Some(true);
    }
    Some(
        layout
            .hit(point)
            .is_some_and(|target| activate(state, target, now_ms)),
    )
}

pub(crate) fn hover(
    state: &mut EditorState,
    point: Point2D,
    w: f32,
    h: f32,
    now_ms: u64,
) -> Option<bool> {
    let ui = &state.editor_ui;
    let motion = input_motion(state, now_ms)?;
    if !ui.home.dashboard.interactive() {
        return Some(false);
    }
    let layout = DashboardLayout::new(state, w, h);
    let target = layout.hit(local(&layout, point, motion.scale));
    let dashboard = &mut state.editor_ui.home.dashboard;
    let changed = dashboard.hover != target;
    dashboard.hover = target;
    Some(changed)
}

pub(crate) fn scroll(
    state: &mut EditorState,
    point: Point2D,
    delta: f32,
    w: f32,
    h: f32,
    now_ms: u64,
) -> Option<bool> {
    let ui = &state.editor_ui;
    let motion = input_motion(state, now_ms)?;
    if !ui.home.dashboard.interactive() || !delta.is_finite() {
        return Some(false);
    }
    let layout = DashboardLayout::new(state, w, h);
    if !layout.body.contains(local(&layout, point, motion.scale)) {
        return Some(false);
    }
    let dashboard = &mut state.editor_ui.home.dashboard;
    dashboard.scroll = (layout.offset - delta).clamp(0.0, layout.max_scroll);
    dashboard.hover = None;
    Some(dashboard.scroll != layout.offset)
}

fn focus(state: &mut EditorState, layout: &DashboardLayout, target: Target) {
    let dashboard = &mut state.editor_ui.home.dashboard;
    dashboard.focus = Some(target);
    if let Some(control) = layout
        .controls
        .iter()
        .find(|c| c.target == target && !c.pinned)
    {
        let top = layout.body.origin.y;
        let bottom = top + layout.body.size.y;
        let y = control.rect.origin.y;
        let shift = if y < top {
            y - top - 4.0
        } else {
            (y + control.rect.size.y + 4.0 - bottom).max(0.0)
        };
        dashboard.scroll = (layout.offset + shift).clamp(0.0, layout.max_scroll);
    }
}

pub(crate) fn key(
    state: &mut EditorState,
    key: &str,
    (modified, shift, alt): (bool, bool, bool),
    w: f32,
    h: f32,
    now_ms: u64,
) -> Option<bool> {
    let ui = &state.editor_ui;
    input_motion(state, now_ms)?;
    let dashboard = &ui.home.dashboard;
    if !dashboard.interactive() {
        // An in-flight exit still covers the editor. Repeated Esc must not
        // also fall through to deselect on the canvas.
        return Some(true);
    }
    if !modified && !alt {
        match key {
            "Escape" => close(state, now_ms),
            "Tab" => {
                let layout = DashboardLayout::new(state, w, h);
                let count = layout.controls.len();
                let index = layout
                    .controls
                    .iter()
                    .position(|c| Some(c.target) == dashboard.focus);
                let next = if shift {
                    index.map_or(count - 1, |i| (i + count - 1) % count)
                } else {
                    index.map_or(0, |i| (i + 1) % count)
                };
                focus(state, &layout, layout.controls[next].target);
            }
            "ArrowLeft" | "ArrowRight" if matches!(dashboard.focus, Some(Target::Tab(_))) => {
                let tab = DashboardTab::ALL
                    .iter()
                    .position(|t| Some(Target::Tab(*t)) == dashboard.focus)
                    .unwrap_or(0);
                let next = if key == "ArrowRight" {
                    (tab + 1) % 3
                } else {
                    (tab + 2) % 3
                };
                let layout = DashboardLayout::new(state, w, h);
                focus(state, &layout, Target::Tab(DashboardTab::ALL[next]));
            }
            "Enter" | " " => {
                if let Some(target) = dashboard.focus {
                    activate(state, target, now_ms);
                }
            }
            _ => {}
        }
    }
    Some(true)
}
