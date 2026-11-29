use super::{center, Layout, Point2D, Rect, ScreenTarget};
use crate::{Color, RenderBackend, TextLayout, Theme};
use op_editor_core::{EditorState, Locale};

// Reserve a block disjoint from the small, fixed widget ids. Keep ids
// exactly representable as JavaScript numbers in the browser mirror.
const HANDLE_ID: u64 = 0x221_0000_0000;

fn copy(state: &EditorState, en: &'static str, zh: &'static str) -> &'static str {
    if state.editor_ui.effective_locale() == Locale::ZhCn {
        zh
    } else {
        en
    }
}

fn qualify(target: &ScreenTarget) -> String {
    format!("{} / {}", target.page_name, target.frame_name)
}

fn label(
    backend: &mut dyn RenderBackend,
    text: &str,
    origin: Point2D,
    width: f32,
    color: Color,
    size: f32,
) {
    let text = super::super::text_metrics::fit_chrome(backend, text, width, size);
    backend.draw_text(
        &TextLayout::single_run(&text, "system-ui", size, color.to_jian(), Point2D::ZERO),
        origin,
    );
}

fn socket(rect: Rect, from: Point2D) -> Point2D {
    let middle = center(rect);
    let d = (from - middle) / rect.size;
    if d.x.abs() >= d.y.abs() {
        middle + Point2D::new(d.x.signum() * rect.size.x * 0.5, 0.0)
    } else {
        middle + Point2D::new(0.0, d.y.signum() * rect.size.y * 0.5)
    }
}

fn cord(backend: &mut dyn RenderBackend, from: Point2D, to: Point2D, color: Color) {
    let distance = (from - to).length();
    let bow = (distance * 0.45).min(110.0);
    let direction = (to.x - from.x).signum();
    let lead = from + Point2D::new(bow * direction, 0.0);
    let tail = to - Point2D::new(bow * direction, 0.0);
    let mut last = from;
    for step in 1..=20 {
        let t = step as f32 / 20.0;
        let b = lead.lerp(tail, t);
        let p = from
            .lerp(lead, t)
            .lerp(b, t)
            .lerp(b.lerp(tail.lerp(to, t), t), t);
        backend.stroke_line(last, p, color, 1.5);
        last = p;
    }
}

impl Layout {
    pub fn paint(&self, state: &EditorState, backend: &mut dyn RenderBackend, theme: &Theme) {
        let active = state.editor_ui.prototype_link.draft();
        let (surface, border) = theme.editor_panel_colors();
        let accent = theme.primary;
        let handle = center(self.handle);
        let hot = active.and_then(|draft| self.target_at(draft.point));
        let committed = !self.held && self.context.committed_target().is_some();
        let end = if let Some(draft) = active {
            Some(
                hot.and_then(|dest| self.shown_rows().find(|(_, t, _)| *t == dest))
                    .map_or(draft.point, |(_, _, rect)| socket(rect, handle)),
            )
        } else if committed {
            self.shown_rows()
                .next()
                .map(|(_, _, rect)| socket(rect, handle))
        } else {
            None
        };
        backend.save();
        backend.clip_rect(self.clip);
        backend.stroke_line(self.anchor, handle, accent, 1.5);
        if let Some(end) = end {
            cord(backend, handle, end, accent);
        }
        if self.held || committed {
            let mut tray_rect = self.tray.rect;
            if committed {
                tray_rect.size.y = super::TITLE_HEIGHT + super::ROW_STEP + 4.0;
            }
            backend.fill_round_rect(tray_rect, 8.0, surface);
            backend.stroke_round_rect(tray_rect, 8.0, border, 1.0);
            let title = if committed {
                copy(state, "Linked screen", "已链接的原型屏幕")
            } else if self.context.targets.len() > self.tray.capacity {
                copy(state, "Drop on a screen · scroll", "拖到屏幕 · 可滚动")
            } else {
                copy(state, "Drop on a screen", "拖到原型屏幕")
            };
            label(
                backend,
                title,
                tray_rect.origin + Point2D::new(11.0, 15.0),
                tray_rect.size.x - 22.0,
                theme.muted_foreground,
                11.0,
            );
            for (_, target, rect) in self.shown_rows() {
                let highlighted = hot == Some(target) || committed;
                backend.fill_round_rect(
                    rect,
                    super::ROW_RADIUS,
                    if highlighted {
                        theme.row_selected_primary
                    } else {
                        theme.background
                    },
                );
                backend.stroke_round_rect(
                    rect,
                    super::ROW_RADIUS,
                    if highlighted { accent } else { border },
                    if highlighted { 1.5 } else { 1.0 },
                );
                label(
                    backend,
                    &qualify(target),
                    rect.origin + Point2D::new(8.0, 15.0),
                    rect.size.x - 16.0,
                    theme.foreground,
                    12.0,
                );
                label(
                    backend,
                    &target.route,
                    rect.origin + Point2D::new(8.0, 31.0),
                    rect.size.x - 16.0,
                    theme.muted_foreground,
                    11.0,
                );
            }
        }
        if let Some(end) = end.filter(|_| hot.is_some() || committed) {
            backend.fill_oval(Rect::xywh(end.x - 3.0, end.y - 3.0, 6.0, 6.0), accent);
        }
        backend.fill_oval(
            self.handle,
            if committed || self.held {
                accent
            } else {
                surface
            },
        );
        backend.stroke_oval(self.handle, accent, 1.5);
        let glyph = if self.held || committed {
            theme.primary_foreground
        } else {
            accent
        };
        let (dx, dy) = (Point2D::new(3.0, 0.0), Point2D::new(0.0, 3.0));
        backend.stroke_line(handle - dx, handle + dx, glyph, 1.5);
        if !self.context.retargeting() {
            backend.stroke_line(handle - dy, handle + dy, glyph, 1.5);
        } else {
            backend.stroke_line(handle + dx, handle + dy, glyph, 1.5);
            backend.stroke_line(handle + dx, handle - dy, glyph, 1.5);
        }
        backend.restore();
    }
}

/// Expose the same painted bounds and route description as non-interactive
/// canvas annotations. Keyboard edits remain available through Inspector.
pub(crate) fn extend(tree: &mut accesskit::TreeUpdate, state: &EditorState, layout: &Layout) {
    let Some(root) = tree
        .nodes
        .iter_mut()
        .find(|(id, _)| id.0 == super::super::ROOT_WIDGET_ID.0)
    else {
        return;
    };
    let mut children = root.1.children().to_vec();
    let Some(canvas_slot) = children
        .iter()
        .position(|id| id.0 == crate::accessibility_regions::CANVAS_WIDGET_ID)
    else {
        return;
    };
    let mut nodes = Vec::new();
    let mut add = |id, label: String, rect: Rect| {
        let id = accesskit::NodeId(id);
        let mut node = accesskit::Node::new(accesskit::Role::Label);
        node.set_label(label);
        node.set_bounds(accesskit::Rect {
            x0: f64::from(rect.origin.x),
            y0: f64::from(rect.origin.y),
            x1: f64::from(rect.origin.x + rect.size.x),
            y1: f64::from(rect.origin.y + rect.size.y),
        });
        nodes.push((id, node));
    };
    let grip_label = if layout.context.retargeting() {
        copy(
            state,
            "Retarget prototype link · On tap",
            "改连原型屏幕 · 点击时",
        )
    } else {
        copy(
            state,
            "Drag prototype link · On tap",
            "拖拽链接原型屏幕 · 点击时",
        )
    };
    add(HANDLE_ID, grip_label.into(), layout.handle);
    let role = if layout.held {
        copy(state, "Drop target", "拖拽目标")
    } else {
        copy(state, "Linked screen", "已链接的原型屏幕")
    };
    for (index, target, rect) in layout.shown_rows() {
        add(
            HANDLE_ID + 1 + index as u64,
            format!("{role} · {} · {}", qualify(target), target.route),
            rect,
        );
    }
    children.splice(
        canvas_slot + 1..canvas_slot + 1,
        nodes.iter().map(|(id, _)| *id),
    );
    root.1.set_children(children);
    tree.nodes.extend(nodes);
}
