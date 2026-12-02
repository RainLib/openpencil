//! Confirmation for a missing linked library. It queues the same
//! scoped picker lane as Add; it never opens a file chooser itself.

use accesskit::{Action, Node, NodeId, Role, Tree, TreeUpdate};
use op_editor_core::editor_ui_state::left_assets::{
    LocateControl as Control, LocateHit as Hit, LocateLibraryDialog,
};

use super::{
    contains, linked, t, EditorState, Point2D, Rect, RenderBackend, TextLayout, HIT_PREFIX,
};
use crate::widgets::{
    button::paint_button_feedback_wash, canvas_text_wrap::wrap_lines_with_width, draw_icon,
    editor_navigation_host::NavigationHost, editor_state_ext::theme_for,
    prompt_center_panel::estimated_text_width, text_metrics as metrics, Icon,
};
use crate::{Color, Theme};
use std::hash::{DefaultHasher, Hash, Hasher};

const TITLE: &str = "Locate the missing library?";
const CONTROLS: [Control; 3] = [Control::Close, Control::Cancel, Control::Locate];
const FONT: f32 = 13.0;
const LINE: f32 = 18.0;
const GAP: f32 = 16.0;
const RADIUS: f32 = 8.0;
const DIALOG_PREFIX: u64 = HIT_PREFIX | (1 << 43);

pub fn open(state: &EditorState) -> bool {
    state.editor_ui.left_assets.locate_library.is_some()
}

/// Capture editor input through dispatch of the queued file chooser.
pub fn owns_input(state: &EditorState) -> bool {
    open(state) || state.editor_ui.left_assets.locate_pick_pending()
}

fn current(state: &EditorState, epoch: u64, now: u64) -> Option<&LocateLibraryDialog> {
    let ui = &state.editor_ui;
    let dialog = ui.left_assets.locate_library.as_ref()?;
    (dialog.library.scope.document_epoch == epoch
        && dialog.library.scope.generation == state.document_generation()
        && linked::linked_picker_surface_available(state, now)
        && ui.left_assets.is_missing_library(&dialog.library))
    .then_some(dialog)
}

/// A stale confirmation is consumed and dismissed, not forwarded as an
/// underlying pointer, keyboard or accessibility action.
pub fn dismiss_stale(state: &mut EditorState, epoch: u64, now: u64) -> bool {
    current(state, epoch, now).is_none() && state.editor_ui.left_assets.dismiss_locate_library()
}

struct Layout {
    panel: Rect,
    title: Rect,
    body: Rect,
    close: Rect,
    cancel: Rect,
    locate: Rect,
}

fn basename(dialog: &LocateLibraryDialog) -> &str {
    linked::file_name(&dialog.library.relative_uri)
}

fn display_filename(filename: &str) -> String {
    let mut chars = filename.chars();
    let mut short: String = chars.by_ref().take(160).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

fn explanation(filename: &str) -> String {
    format!("“{filename}” is missing. Choose its new location on disk to repair the link.")
}

impl Layout {
    fn new(dialog: &LocateLibraryDialog, w: f32, h: f32) -> Option<Self> {
        if !w.is_finite() || !h.is_finite() || w < 48.0 || h < 64.0 {
            return None;
        }
        let x_margin = (w * 0.08).min(16.0);
        let y_margin = (h * 0.08).min(16.0);
        let width = (w - 2.0 * x_margin).min(512.0);
        let pad = 24.0_f32.min(width / 6.0).min(h / 12.0);
        let usable = width - 2.0 * pad;
        let gap = GAP.min(h / 12.0);
        let title_height = 24.0_f32.min(h / 4.0);
        let button_height = 32.0_f32.min(h / 4.0);
        let filename = display_filename(basename(dialog));
        let body_text = explanation(&filename);
        let estimated_lines =
            wrap_lines_with_width(&body_text, usable, |s| estimated_text_width(s, FONT)).len();
        // Keep mouse, AX and paint geometry independent of the backend.
        // Reserve room for one extra line, then wrap using painted metrics.
        let body_height = (estimated_lines + 1).clamp(2, 5) as f32 * LINE;
        let height = (2.0 * pad + title_height + 2.0 * gap + button_height + body_height)
            .min(h - 2.0 * y_margin);
        let panel = Rect::xywh((w - width) * 0.5, (h - height) * 0.5, width, height);
        let x = panel.origin.x + pad;
        let right = x + usable;
        let top = panel.origin.y + pad;
        let buttons_y = panel.origin.y + height - pad - button_height;
        let close = Rect::xywh(right - title_height, top, title_height, title_height);
        let title = Rect::xywh(x, top, (usable - title_height - 6.0).max(0.0), title_height);
        let body_y = top + title_height + gap;
        let body = Rect::xywh(x, body_y, usable, (buttons_y - gap - body_y).max(0.0));
        let button_gap = GAP.min(usable * 0.15);
        let cancel_width = 76.0_f32.min((usable - button_gap) * 0.4);
        let locate_width = (estimated_text_width(&filename, FONT) + 70.0)
            .max(96.0)
            .min(usable - button_gap - cancel_width);
        let cancel = Rect::xywh(x, buttons_y, cancel_width, button_height);
        let locate = Rect::xywh(right - locate_width, buttons_y, locate_width, button_height);
        Some(Self {
            panel,
            title,
            body,
            close,
            cancel,
            locate,
        })
    }

    fn button(&self, control: Control) -> Rect {
        match control {
            Control::Close => self.close,
            Control::Cancel => self.cancel,
            Control::Locate => self.locate,
        }
    }

    fn hit(&self, point: Point2D) -> Hit {
        CONTROLS
            .into_iter()
            .find(|control| contains(self.button(*control), point))
            .map_or_else(
                || {
                    if contains(self.panel, point) {
                        Hit::Body
                    } else {
                        Hit::Backdrop
                    }
                },
                Hit::Button,
            )
    }
}

fn hit(state: &EditorState, epoch: u64, now: u64, w: f32, h: f32, point: Point2D) -> Option<Hit> {
    let layout = Layout::new(current(state, epoch, now)?, w, h)?;
    Some(layout.hit(point))
}

pub fn pointer_on_button(
    state: &EditorState,
    epoch: u64,
    now: u64,
    w: f32,
    h: f32,
    point: Point2D,
) -> bool {
    matches!(hit(state, epoch, now, w, h, point), Some(Hit::Button(_)))
}

pub fn press(
    state: &mut EditorState,
    epoch: u64,
    now: u64,
    w: f32,
    h: f32,
    point: Point2D,
) -> bool {
    let open = open(state);
    // Drop obsolete capture on a fresh press if the previous release
    // was lost to the window manager.
    state.editor_ui.left_assets.locate_release_captured = open;
    if !open {
        return false;
    }
    let target = hit(state, epoch, now, w, h, point);
    if target.is_none() {
        state.editor_ui.left_assets.dismiss_locate_library();
    } else if let Some(dialog) = state.editor_ui.left_assets.locate_library.as_mut() {
        dialog.hover = target;
        dialog.pressed = target;
        if let Some(Hit::Button(control)) = target {
            dialog.focus = control;
        }
    }
    true
}

pub fn hover(
    state: &mut EditorState,
    epoch: u64,
    now: u64,
    w: f32,
    h: f32,
    point: Point2D,
) -> Option<bool> {
    if !open(state) {
        return None;
    }
    if dismiss_stale(state, epoch, now) {
        return Some(true);
    }
    let hovered = hit(state, epoch, now, w, h, point);
    let dialog = state.editor_ui.left_assets.locate_library.as_mut()?;
    Some(std::mem::replace(&mut dialog.hover, hovered) != hovered)
}

pub fn release(state: &mut EditorState, epoch: u64, now: u64) -> bool {
    let captured = std::mem::take(&mut state.editor_ui.left_assets.locate_release_captured);
    if !open(state) {
        return captured;
    }
    if dismiss_stale(state, epoch, now) {
        return true;
    }
    let Some(dialog) = state.editor_ui.left_assets.locate_library.as_mut() else {
        return true;
    };
    let pressed = dialog.pressed.take();
    if captured && pressed == dialog.hover {
        match pressed {
            Some(Hit::Button(control)) => activate(state, control),
            Some(Hit::Backdrop) => {
                state.editor_ui.left_assets.dismiss_locate_library();
            }
            _ => {}
        }
    }
    true
}

fn activate(state: &mut EditorState, control: Control) {
    let assets = &mut state.editor_ui.left_assets;
    match control {
        Control::Locate => assets.confirm_locate_library(),
        Control::Close | Control::Cancel => {
            assets.dismiss_locate_library();
        }
    }
}

pub fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    (modified, shift, alt): (bool, bool, bool),
) -> Option<bool> {
    let epoch = host.navigation_document_epoch();
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    if !open(state) {
        return state
            .editor_ui
            .left_assets
            .locate_pick_pending()
            .then_some(true);
    }
    if !dismiss_stale(state, epoch, now) {
        if key == "Escape" {
            state.editor_ui.left_assets.dismiss_locate_library();
        } else if !modified && !alt {
            if let Some(dialog) = state.editor_ui.left_assets.locate_library.as_mut() {
                match key {
                    "Tab" => {
                        let index = CONTROLS
                            .iter()
                            .position(|control| *control == dialog.focus)
                            .unwrap_or(0);
                        dialog.focus =
                            CONTROLS[(index + if shift { 2 } else { 1 }) % CONTROLS.len()];
                    }
                    "Enter" | " " | "Space" if Layout::new(dialog, w, h).is_some() => {
                        let control = dialog.focus;
                        activate(state, control);
                    }
                    _ => {}
                }
            }
        }
    }
    host.navigation_invalidate();
    Some(true)
}

// One disjoint band for modal nodes, with a different ID on each open.
fn dialog_id(dialog: &LocateLibraryDialog) -> u64 {
    let mut hash = DefaultHasher::new();
    dialog.library.hash(&mut hash);
    dialog.serial.hash(&mut hash);
    DIALOG_PREFIX | ((hash.finish() & ((1 << 41) - 1)) << 2)
}

pub fn is_id(id: u64) -> bool {
    id >> 43 == DIALOG_PREFIX >> 43
}

fn button_id(dialog: &LocateLibraryDialog, control: Control) -> NodeId {
    NodeId(
        dialog_id(dialog) | (CONTROLS.iter().position(|item| *item == control).unwrap() as u64 + 1),
    )
}

fn label(state: &EditorState, dialog: &LocateLibraryDialog, control: Control) -> String {
    match control {
        Control::Close => t(state, "common.close").to_owned(),
        Control::Cancel => t(state, "common.cancel").to_owned(),
        Control::Locate => format!("Locate {}", basename(dialog)),
    }
}

fn ax_bounds(rect: Rect) -> accesskit::Rect {
    accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    )
}

/// While the confirmation owns the window, publish no document, rail or
/// editor controls below it. Previously published IDs cannot dispatch either.
pub fn accessibility_tree(
    state: &EditorState,
    epoch: u64,
    now: u64,
    w: f32,
    h: f32,
) -> Option<TreeUpdate> {
    let dialog = current(state, epoch, now)?;
    let layout = Layout::new(dialog, w, h);
    let window = Rect::xywh(0.0, 0.0, w.max(0.0), h.max(0.0));
    let root_id = NodeId(0);
    let mut root = Node::new(Role::Window);
    root.set_bounds(ax_bounds(window));
    let dialog_node = NodeId(dialog_id(dialog));
    root.set_children(vec![dialog_node]);
    let mut panel = Node::new(Role::Dialog);
    panel.set_modal();
    panel.set_bounds(ax_bounds(
        layout.as_ref().map_or(window, |layout| layout.panel),
    ));
    panel.set_label(TITLE);
    panel.set_description(explanation(basename(dialog)));
    let mut nodes = vec![(root_id, root)];
    let focus = if let Some(layout) = layout {
        panel.set_children(CONTROLS.map(|control| button_id(dialog, control)).to_vec());
        for control in CONTROLS {
            let mut button = Node::new(Role::Button);
            button.set_bounds(ax_bounds(layout.button(control)));
            button.set_label(label(state, dialog, control));
            button.add_action(Action::Focus);
            button.add_action(Action::Click);
            nodes.push((button_id(dialog, control), button));
        }
        button_id(dialog, dialog.focus)
    } else {
        dialog_node
    };
    nodes.push((dialog_node, panel));
    Some(TreeUpdate {
        nodes,
        tree: Some(Tree::new(root_id)),
        tree_id: accesskit::TreeId::ROOT,
        focus,
    })
}

pub fn accessibility_action(
    state: &mut EditorState,
    epoch: u64,
    now: u64,
    w: f32,
    h: f32,
    id: u64,
    focus: bool,
) -> Option<bool> {
    if !open(state) {
        return None;
    }
    if dismiss_stale(state, epoch, now) {
        return Some(true);
    }
    let dialog = current(state, epoch, now)?;
    if Layout::new(dialog, w, h).is_none() {
        return Some(false);
    }
    let Some(control) = CONTROLS
        .into_iter()
        .find(|control| button_id(dialog, *control).0 == id)
    else {
        return Some(false);
    };
    if focus {
        state.editor_ui.left_assets.locate_library.as_mut()?.focus = control;
    } else {
        activate(state, control);
    }
    Some(true)
}

fn draw_text(
    backend: &mut dyn RenderBackend,
    text: &str,
    rect: Rect,
    ink: Color,
    weight: u16,
    center: bool,
) {
    if rect.size.x <= 0.0 || rect.size.y < FONT {
        return;
    }
    let fitted = crate::util::ellipsize_to_width(text, rect.size.x, |line| {
        metrics::measure_chrome_weighted(backend, line, FONT, weight)
    });
    let x = if center {
        rect.origin.x
            + (rect.size.x - metrics::measure_chrome_weighted(backend, &fitted, FONT, weight)) * 0.5
    } else {
        rect.origin.x
    };
    backend.draw_text(
        &TextLayout::single_run(
            &fitted,
            metrics::CHROME_FONT_FAMILY,
            FONT,
            ink.to_jian(),
            Point2D::ZERO,
        )
        .with_font_weight(weight),
        Point2D::new(x, jian_widgets::centered_text_baseline_y(rect, FONT)),
    );
}

pub fn paint(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    epoch: u64,
    now: u64,
    w: f32,
    h: f32,
) {
    let Some(dialog) = current(state, epoch, now) else {
        return;
    };
    let theme = theme_for(&state.editor_ui);
    backend.fill_rect(Rect::xywh(0.0, 0.0, w, h), Color::BLACK.with_alpha(0.6));
    let Some(layout) = Layout::new(dialog, w, h) else {
        return;
    };
    backend.fill_round_rect(layout.panel, RADIUS, theme.popover);
    backend.stroke_round_rect(layout.panel, RADIUS, theme.border, 1.0);
    backend.save();
    backend.clip_rect(layout.panel);
    draw_text(
        backend,
        TITLE,
        layout.title,
        theme.popover_foreground,
        600,
        false,
    );
    let body_text = explanation(&display_filename(basename(dialog)));
    let lines = wrap_lines_with_width(&body_text, layout.body.size.x, |s| {
        metrics::measure_chrome(backend, s, FONT)
    });
    let max_lines = (layout.body.size.y / LINE).floor() as usize;
    for (index, line) in lines.iter().take(max_lines).enumerate() {
        let rect = Rect::xywh(
            layout.body.origin.x,
            layout.body.origin.y + index as f32 * LINE,
            layout.body.size.x,
            LINE,
        );
        let overflow =
            (index + 1 == max_lines && lines.len() > max_lines).then(|| format!("{line}…"));
        draw_text(
            backend,
            overflow.as_deref().unwrap_or(line),
            rect,
            theme.muted_foreground,
            400,
            false,
        );
    }
    for control in CONTROLS {
        paint_button(
            backend,
            state,
            dialog,
            control,
            layout.button(control),
            &theme,
        );
    }
    backend.restore();
}

fn paint_button(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    dialog: &LocateLibraryDialog,
    control: Control,
    rect: Rect,
    theme: &Theme,
) {
    let hovered = dialog.hover == Some(Hit::Button(control));
    let pressed = dialog.pressed == Some(Hit::Button(control)) && hovered;
    if control == Control::Locate {
        backend.fill_round_rect(rect, 6.0, theme.primary);
    } else if control == Control::Cancel {
        backend.stroke_round_rect(rect, 6.0, theme.border, 1.0);
    }
    let ink = paint_button_feedback_wash(backend, theme, rect, 6.0, hovered, pressed);
    if control == Control::Close {
        let size = 16.0_f32.min(rect.size.x);
        draw_icon(
            backend,
            Icon::Close,
            rect.origin + (rect.size - Point2D::new(size, size)) * 0.5,
            size,
            ink,
            1.5,
        );
    } else {
        let title = if control == Control::Locate {
            format!("Locate {}", display_filename(basename(dialog)))
        } else {
            label(state, dialog, control)
        };
        let inset = 8.0_f32.min(rect.size.x * 0.15);
        draw_text(
            backend,
            &title,
            Rect::xywh(
                rect.origin.x + inset,
                rect.origin.y,
                rect.size.x - 2.0 * inset,
                rect.size.y,
            ),
            if control == Control::Locate {
                theme.primary_foreground
            } else {
                theme.popover_foreground
            },
            500,
            true,
        );
    }
    if dialog.focus == control {
        crate::workspace_accessibility::paint_focus(backend, rect, 6.0, theme);
    }
}
