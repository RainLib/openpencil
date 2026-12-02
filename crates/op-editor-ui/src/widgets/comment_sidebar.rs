//! The professional workspace's right-hand review panel. All list controls
//! use the same rects in paint, input and the accessibility tree.

use accesskit::{Action, Node, NodeId, Role, Toggled, TreeUpdate};
use jian_widgets::centered_text_baseline_y;
use op_editor_core::{
    comment_ui::{self, CommentListFilter as Filter, CommentPopover},
    comments::{CanvasComment, CommentLookup, CommentStatus},
    BundledCommentStatus, EditorState,
};
use op_i18n::translate;

use super::{
    comment_pins,
    editor_navigation_host::NavigationHost,
    editor_state_ext::theme_for,
    editor_workspace, file_menu,
    host_canvas_geometry::usable_canvas_rect,
    icons::{draw_icon, Icon},
    sidebar_navigation_chrome::SidebarColors,
    text_metrics, PaintCx,
};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};

const BASE: u64 = 90_716_000;
const OPEN: u64 = BASE + 1;
const RESOLVED: u64 = BASE + 2;
const MARKERS: u64 = BASE + 3;
const REFRESH: u64 = BASE + 4;
const MORE: u64 = BASE + 5;
const CLOSE: u64 = BASE + 6;
const EMPTY: u64 = BASE + 7;
const LOCAL_STATUS: u64 = BASE + 8;
const ROW: u64 = BASE + 16;
const TOP: f32 = 56.0;
const INSET: f32 = 8.0;
const LIST_TOP: f32 = 87.0;
const LOCAL_STATUS_H: f32 = 24.0;
const PITCH: f32 = 58.0;
const RADIUS: f32 = 14.0;

pub(super) fn active(state: &EditorState) -> bool {
    editor_workspace::active(state)
        && state.editor_ui.comments.mode
        && state.document_comments_available()
        && !state.editor_ui.preview.mode
}

pub(super) fn width(w: f32) -> f32 {
    (w * 0.36).clamp(0.0, 280.0)
}

fn layout(state: &EditorState, (w, h): (f32, f32)) -> Option<Layout> {
    let width = width(w);
    let local = state.is_bundled_library();
    let layout = Layout(
        Rect::xywh(w - width - INSET, TOP, width, h - TOP - INSET),
        local,
    );
    (active(state) && width >= 145.0 && h >= TOP + layout.list_top() + 24.0).then_some(layout)
}

#[derive(Clone, Copy)]
struct Layout(Rect, bool);

impl Layout {
    fn local(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::xywh(self.0.origin.x + x, self.0.origin.y + y, w, h)
    }

    fn controls(self) -> [(u64, Rect); 5] {
        let w = self.0.size.x;
        let half = (w - 30.0) * 0.5;
        [
            (OPEN, self.local(14.0, 46.0, half, 25.0)),
            (RESOLVED, self.local(16.0 + half, 46.0, half, 25.0)),
            (MARKERS, self.local(w - 105.0, 7.0, 30.0, 29.0)),
            (REFRESH, self.local(w - 73.0, 7.0, 30.0, 29.0)),
            (MORE, self.local(w - 41.0, 7.0, 29.0, 29.0)),
        ]
    }

    fn list(self) -> Rect {
        let top = self.list_top();
        self.local(14.0, top, self.0.size.x - 28.0, self.0.size.y - top - 8.0)
    }

    fn list_top(self) -> f32 {
        LIST_TOP + if self.1 { LOCAL_STATUS_H } else { 0.0 }
    }

    fn local_status(self) -> Rect {
        self.local(14.0, 78.0, self.0.size.x - 28.0, 22.0)
    }

    fn close(self) -> Rect {
        self.local(self.0.size.x - 154.0, 37.0, 142.0, 30.0)
    }

    fn empty(self) -> (Rect, Rect, Rect) {
        // The scope notice fits above the shared empty state. Its space is
        // reserved for the thread list, not added to the empty-state spacing.
        (
            self.local((self.0.size.x - 36.0) * 0.5, 112.5, 36.0, 36.0),
            self.local(14.0, 154.0, self.0.size.x - 28.0, 22.0),
            self.local(14.0, 177.0, self.0.size.x - 28.0, 22.0),
        )
    }
}

fn threads(state: &EditorState) -> impl Iterator<Item = (usize, &CanvasComment)> {
    let filter = state.editor_ui.comments.list_filter;
    state
        .review_comments()
        .iter()
        .enumerate()
        .rev()
        .filter(move |(_, t)| {
            state.comment_page_index(t) == Some(state.ui.active_page_index)
                && (t.status == CommentStatus::Pending) == (filter == Filter::Open)
        })
}

fn max_scroll(state: &EditorState, layout: Layout) -> f32 {
    (PITCH * threads(state).count() as f32 - layout.list().size.y).max(0.0)
}

fn row_boxes(
    state: &EditorState,
    layout: Layout,
) -> impl Iterator<Item = (u64, &CanvasComment, Rect)> {
    let clip = layout.list();
    let offset = state
        .editor_ui
        .comments
        .list_scroll
        .clamp(0.0, max_scroll(state, layout));
    threads(state)
        .enumerate()
        .filter_map(move |(row, (i, thread))| {
            let y = clip.origin.y + row as f32 * PITCH - offset;
            let rect = Rect::xywh(clip.origin.x, y, clip.size.x, PITCH - 4.0);
            (y + rect.size.y > clip.origin.y && y < clip.origin.y + clip.size.y).then_some((
                ROW + i as u64,
                thread,
                rect,
            ))
        })
}

fn label(state: &EditorState, id: u64) -> &'static str {
    use BundledCommentStatus::*;
    let local = state.bundled_comment_status();
    let key = match id {
        OPEN => "comments.sidebar.open",
        RESOLVED => "comments.sidebar.resolved",
        MARKERS if state.editor_ui.comments.markers_hidden => "comments.sidebar.showMarkers",
        MARKERS => "comments.sidebar.hideMarkers",
        REFRESH if matches!(local, Some(LoadFailed | SaveFailed)) => "bundledComments.retry",
        REFRESH if local.is_some() => "bundledComments.refresh",
        REFRESH => "comments.sidebar.refresh",
        MORE => "comments.sidebar.more",
        CLOSE => "git.close",
        EMPTY if local == Some(LoadFailed) => "bundledComments.unavailable",
        EMPTY if state.editor_ui.comments.list_filter == Filter::Resolved => {
            "comments.sidebar.noResolved"
        }
        EMPTY => "comments.sidebar.noOpen",
        LOCAL_STATUS => match local {
            Some(PendingSave) => "bundledComments.saving",
            Some(SaveFailed) => "bundledComments.saveFailed",
            Some(LoadFailed) => "bundledComments.loadFailed",
            _ if state.editor_ui.browser_library_menu
                == op_editor_core::editor_ui_state::chrome::BrowserLibraryMenu::DownloadCopy =>
            {
                "bundledComments.browserProfileOnly"
            }
            _ => "bundledComments.profileOnly",
        },
        BASE if local.is_some() => "bundledComments.title",
        _ => "comments.sidebar.title",
    };
    translate(state.editor_ui.effective_locale(), key)
}

fn text(
    cx: &mut PaintCx<'_>,
    value: &str,
    rect: Rect,
    color: Color,
    size: f32,
    weight: u16,
    center: bool,
) {
    let value = file_menu::truncate_to_width(cx, value, size, rect.size.x);
    let x = if center {
        rect.origin.x
            + (rect.size.x
                - text_metrics::measure_chrome_weighted(cx.backend, &value, size, weight))
                * 0.5
    } else {
        rect.origin.x
    };
    let layout = TextLayout::single_run(&value, "system-ui", size, color.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    cx.backend.draw_text(
        &layout,
        Point2D::new(x, centered_text_baseline_y(rect, size)),
    );
}

pub fn paint(backend: &mut dyn RenderBackend, state: &EditorState, view: (f32, f32)) {
    let Some(layout) = layout(state, view) else {
        return;
    };
    let ui = &state.editor_ui.comments;
    let theme = theme_for(&state.editor_ui);
    let c = SidebarColors::new(&theme);
    let dark = theme.background.r < 0.5;
    let mut cx = PaintCx { backend };
    cx.backend.fill_round_rect(layout.0, RADIUS, c.surface);
    cx.backend.stroke_round_rect(layout.0, RADIUS, c.edge, 1.0);
    text(
        &mut cx,
        label(state, BASE),
        layout.local(12.0, 7.0, layout.0.size.x - 121.0, 30.0),
        c.ink,
        13.0,
        600,
        false,
    );
    for (id, rect) in layout.controls() {
        match id {
            OPEN | RESOLVED => {
                let selected = (id == OPEN) == (ui.list_filter == Filter::Open);
                if selected {
                    let wash = if dark {
                        Color::rgb_u8(63, 63, 70)
                    } else {
                        c.tab_wash
                    };
                    cx.backend.fill_round_rect(rect, 5.0, wash);
                }
                text(
                    &mut cx,
                    label(state, id),
                    rect,
                    if selected { c.ink } else { c.muted_ink },
                    12.0,
                    500,
                    true,
                );
            }
            _ => {
                let icon = match id {
                    MARKERS if ui.markers_hidden => Icon::EyeOff,
                    MARKERS => Icon::Eye,
                    REFRESH => Icon::RefreshCw,
                    _ => Icon::MoreHorizontal,
                };
                let size = 15.0;
                draw_icon(
                    cx.backend,
                    icon,
                    rect.origin + (rect.size - Point2D::splat(size)) * 0.5,
                    size,
                    c.muted_ink,
                    1.5,
                );
            }
        }
    }
    if layout.1 {
        text(
            &mut cx,
            label(state, LOCAL_STATUS),
            layout.local_status(),
            c.muted_ink,
            11.0,
            500,
            false,
        );
    }
    if threads(state).next().is_none() {
        let (circle, title, hint) = layout.empty();
        let circle_fill = if dark {
            Color::rgb_u8(45, 45, 48)
        } else {
            c.row_hover
        };
        cx.backend.fill_oval(circle, circle_fill);
        draw_icon(
            cx.backend,
            Icon::MessageCircle,
            circle.origin + Point2D::splat(10.0),
            16.0,
            c.muted_ink,
            1.3,
        );
        text(&mut cx, label(state, EMPTY), title, c.ink, 12.0, 500, true);
        if ui.list_filter == Filter::Open
            && state.bundled_comment_status() != Some(BundledCommentStatus::LoadFailed)
        {
            let key = if comment_ui::can_edit_comments(state) {
                "comments.sidebar.hint"
            } else {
                "collab.gate.readOnly"
            };
            let hint_text = translate(state.editor_ui.effective_locale(), key);
            text(&mut cx, hint_text, hint, c.muted_ink, 11.0, 400, true);
        }
    } else {
        cx.backend.save();
        cx.backend.clip_rect(layout.list());
        for (_, thread, rect) in row_boxes(state, layout) {
            if matches!(&ui.open, Some(CommentPopover::Thread {id}) if id == &thread.id) {
                cx.backend.fill_round_rect(rect, 8.0, c.tab_wash);
            }
            if let Some(m) = thread.messages.first() {
                let line = |y| {
                    Rect::xywh(
                        rect.origin.x + 8.0,
                        rect.origin.y + y,
                        rect.size.x - 16.0,
                        21.0,
                    )
                };
                let name = if layout.1 {
                    translate(state.editor_ui.effective_locale(), "comments.you")
                } else {
                    &m.author.name
                };
                text(&mut cx, name, line(4.0), c.ink, 12.0, 600, false);
                text(&mut cx, &m.text, line(24.0), c.muted_ink, 11.0, 400, false);
            }
            let divider = Rect::xywh(rect.origin.x, rect.origin.y + rect.size.y, rect.size.x, 1.0);
            cx.backend.fill_rect(divider, c.divider);
        }
        cx.backend.restore();
    }
    if ui.list_menu_open {
        let rect = layout.close();
        cx.backend.fill_round_rect(rect, 8.0, c.row_hover);
        cx.backend.stroke_round_rect(rect, 8.0, c.edge, 1.0);
        text(&mut cx, label(state, CLOSE), rect, c.ink, 12.0, 500, true);
    }
}

fn activate(host: &mut (impl NavigationHost + ?Sized), id: u64, view: (f32, f32)) -> bool {
    let (state, scene) = host.navigation_scene();
    let Some(layout) = layout(state, view) else {
        return false;
    };
    let ui = &mut state.editor_ui.comments;
    match id {
        OPEN | RESOLVED => {
            ui.list_filter = if id == OPEN {
                Filter::Open
            } else {
                Filter::Resolved
            };
            ui.list_scroll = 0.0;
            ui.list_menu_open = false;
        }
        MARKERS => {
            ui.markers_hidden = !ui.markers_hidden;
            ui.list_menu_open = false;
        }
        REFRESH => {
            // Only the bundle needs IO. Document threads are already live.
            ui.list_scroll = 0.0;
            ui.list_menu_open = false;
            state.request_bundled_comment_refresh();
        }
        MORE => ui.list_menu_open = !ui.list_menu_open,
        CLOSE if ui.list_menu_open => {
            comment_ui::close_comment_popover(state);
            comment_ui::toggle_comment_mode(state);
        }
        id if id >= ROW => {
            let Some((_, thread, _)) = row_boxes(state, layout).find(|(key, _, _)| *key == id)
            else {
                return false;
            };
            let Some(doc) = comment_pins::thread_doc_point(state, scene, thread) else {
                return false;
            };
            let thread = thread.id.clone();
            let usable = usable_canvas_rect(state, view.0, view.1);
            let tip = comment_pins::doc_to_screen(state, doc);
            if !usable.contains(tip) && usable.size.x > 0.0 && usable.size.y > 0.0 {
                let shift = usable.origin + usable.size * 0.5 - tip;
                state.viewport.pan(shift.x, shift.y);
            }
            comment_ui::open_comment_thread(state, &thread);
        }
        _ => return false,
    }
    host.navigation_invalidate();
    true
}

pub fn press(host: &mut (impl NavigationHost + ?Sized), point: Point2D, view: (f32, f32)) -> bool {
    let state = host.navigation_state();
    let Some(layout) = layout(state, view).filter(|l| l.0.contains(point)) else {
        return false;
    };
    let id = if state.editor_ui.comments.list_menu_open && layout.close().contains(point) {
        Some(CLOSE)
    } else {
        layout
            .controls()
            .into_iter()
            .find(|(_, r)| r.contains(point))
            .map(|(id, _)| id)
            .or_else(|| {
                layout
                    .list()
                    .contains(point)
                    .then(|| {
                        row_boxes(state, layout)
                            .find(|(_, _, r)| r.contains(point))
                            .map(|(id, _, _)| id)
                    })
                    .flatten()
            })
    };
    if let Some(id) = id {
        activate(host, id, view);
    } else if std::mem::take(&mut state.editor_ui.comments.list_menu_open) {
        host.navigation_invalidate();
    }
    // The full panel is opaque to canvas gestures, including empty space.
    true
}

fn scroll(state: &mut EditorState, point: Point2D, delta: f32, view: (f32, f32)) -> Option<bool> {
    let layout = layout(state, view).filter(|l| l.0.contains(point))?;
    let max = max_scroll(state, layout);
    let offset = &mut state.editor_ui.comments.list_scroll;
    let next = if delta.is_finite() {
        (*offset + delta).clamp(0.0, max)
    } else {
        *offset
    };
    Some(std::mem::replace(offset, next) != next)
}

pub fn host_scroll(
    host: &mut (impl NavigationHost + ?Sized),
    point: Point2D,
    delta: f32,
    view: (f32, f32),
) -> bool {
    let Some(changed) = scroll(host.navigation_state(), point, delta, view) else {
        return false;
    };
    if changed {
        host.navigation_invalidate();
    }
    true
}

pub(crate) fn extend(tree: &mut TreeUpdate, state: &EditorState, view: (f32, f32)) {
    let Some(layout) = layout(state, view) else {
        return;
    };
    let Some((_, root)) = tree.nodes.first_mut() else {
        return;
    };
    let mut existing = root.children().to_vec();
    existing.push(NodeId(BASE));
    root.set_children(existing);

    let mut panel = node(Role::Group, layout.0, label(state, BASE));
    let mut children = Vec::new();
    let mut add = |id: u64, mut entry: Node, clickable| {
        let id = NodeId(id);
        if clickable {
            entry.add_action(Action::Click);
        }
        children.push(id);
        tree.nodes.push((id, entry));
    };
    for (id, rect) in layout.controls() {
        let mut entry = node(
            if matches!(id, OPEN | RESOLVED) {
                Role::Tab
            } else {
                Role::Button
            },
            rect,
            label(state, id),
        );
        if matches!(id, OPEN | RESOLVED) {
            entry.set_selected(
                (id == OPEN) == (state.editor_ui.comments.list_filter == Filter::Open),
            );
        }
        if id == MARKERS {
            entry.set_toggled(if state.editor_ui.comments.markers_hidden {
                Toggled::False
            } else {
                Toggled::True
            });
        }
        if id == MORE {
            entry.set_expanded(state.editor_ui.comments.list_menu_open);
        }
        add(id, entry, true);
    }
    if layout.1 {
        add(
            LOCAL_STATUS,
            node(
                Role::Label,
                layout.local_status(),
                label(state, LOCAL_STATUS),
            ),
            false,
        );
    }
    if threads(state).next().is_none() {
        add(
            EMPTY,
            node(Role::Label, layout.empty().1, label(state, EMPTY)),
            false,
        );
    }
    for (id, thread, rect) in row_boxes(state, layout) {
        let clip = layout.list();
        let top = rect.origin.y.max(clip.origin.y);
        let bottom = (rect.origin.y + rect.size.y).min(clip.origin.y + clip.size.y);
        let bits = thread.messages.first().map_or("", |m| m.text.as_str());
        add(
            id,
            node(
                Role::Button,
                Rect::xywh(rect.origin.x, top, rect.size.x, bottom - top),
                bits,
            ),
            true,
        );
    }
    if state.editor_ui.comments.list_menu_open {
        add(
            CLOSE,
            node(Role::Button, layout.close(), label(state, CLOSE)),
            true,
        );
    }
    panel.set_children(children);
    tree.nodes.push((NodeId(BASE), panel));
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    is_focus: bool,
    view: (f32, f32),
) -> Option<bool> {
    if is_focus || !(OPEN..=BASE + 65_536).contains(&id) {
        return None;
    }
    let state = host.navigation_state();
    let layout = layout(state, view)?;
    if !matches!(id, OPEN | RESOLVED | MARKERS | REFRESH | MORE | CLOSE)
        && !row_boxes(state, layout).any(|(key, _, _)| key == id)
    {
        return None;
    }
    Some(activate(host, id, view))
}

fn node(role: Role, r: Rect, label: &str) -> Node {
    let mut result = Node::new(role);
    result.set_label(label.to_owned());
    result.set_bounds(accesskit::Rect {
        x0: f64::from(r.origin.x),
        y0: f64::from(r.origin.y),
        x1: f64::from(r.origin.x + r.size.x),
        y1: f64::from(r.origin.y + r.size.y),
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_review_uses_the_same_anchor_without_moving_the_local_notice_or_rows() {
        let panel = Rect::xywh(992.0, 56.0, 280.0, 1066.0);
        let local = Layout(panel, true);
        let (circle, title, hint) = local.empty();
        assert_eq!((circle, title, hint), Layout(panel, false).empty());
        assert_eq!(circle, Rect::xywh(1114.0, 168.5, 36.0, 36.0));
        assert_eq!(title.origin.y, 210.0);
        assert_eq!(hint.origin.y, 233.0);
        assert_eq!(local.local_status(), Rect::xywh(1006.0, 134.0, 252.0, 22.0));
        assert_eq!(local.list().origin.y, 167.0);
        assert_eq!(Layout(panel, false).list().origin.y, 143.0);
    }
}
