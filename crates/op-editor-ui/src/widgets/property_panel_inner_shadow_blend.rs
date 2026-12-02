//! The shadow-only blend picker. Geometry is shared by paint, hit testing and AX.

use jian_ops_schema::style::BlendMode;

use super::*;

const ROW_HEIGHT: f32 = 26.6;
const ROW_WIDTH: f32 = 112.1;
const GROUP_GAP: f32 = 8.55;
const MENU_PAD: f32 = 4.0;
const GROUPS: [u8; 5] = [1, 5, 9, 12, 14];
const EPS: f32 = 0.01;
const DROPLET: &str =
    "M12 22a7 7 0 0 0 7-7c0-2-1-3.9-3-5.5S12.5 5.5 12 2c-.5 3.5-2 6-4 7.5S5 13 5 15a7 7 0 0 0 7 7z";

pub(super) const MODES: [BlendMode; 18] = [
    BlendMode::Normal,
    BlendMode::Darken,
    BlendMode::Multiply,
    BlendMode::ColorBurn,
    BlendMode::LinearBurn,
    BlendMode::Lighten,
    BlendMode::Screen,
    BlendMode::ColorDodge,
    BlendMode::LinearDodge,
    BlendMode::Overlay,
    BlendMode::SoftLight,
    BlendMode::HardLight,
    BlendMode::Difference,
    BlendMode::Exclusion,
    BlendMode::Hue,
    BlendMode::Saturation,
    BlendMode::Color,
    BlendMode::Luminosity,
];
const COUNT: u8 = MODES.len() as u8;
const LAST: u8 = COUNT - 1;
const CONTENT_HEIGHT: f32 = ROW_HEIGHT * COUNT as f32 + GROUP_GAP * GROUPS.len() as f32;

pub(super) fn mode(state: &EditorState) -> BlendPicker {
    state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .map_or(BlendPicker::Idle, |owner| owner.blend_picker)
}

pub(super) fn set(state: &mut EditorState, next: BlendPicker) -> bool {
    let Some(kind) = model::kind(state) else {
        return false;
    };
    if next != BlendPicker::Idle && !has_shadow_fields(kind) {
        return false;
    }
    let owner = state.ui.inner_shadow_inspector.as_mut().unwrap();
    std::mem::replace(&mut owner.blend_picker, next) != next
}

pub(super) fn selected(state: &EditorState) -> u8 {
    model::blend_mode(state)
        .and_then(|mode| MODES.iter().position(|item| item == mode))
        .map_or(0, |slot| slot as u8)
}

pub(super) fn label(state: &EditorState, index: u8) -> &'static str {
    let key = super::super::property_panel_compositing::blend_key(MODES.get(usize::from(index)));
    tr(state, key)
}

fn row_y(index: u8) -> f32 {
    let gaps = GROUPS.into_iter().filter(|start| *start <= index).count() as f32;
    f32::from(index) * ROW_HEIGHT + gaps * GROUP_GAP
}

#[derive(Clone, Copy)]
struct Frame {
    bounds: Rect,
    clip: Rect,
}

impl Frame {
    fn new(layout: Layout, selected: u8) -> Option<Self> {
        let trigger = layout.blend_trigger()?;
        let (w, h) = layout.viewport;
        let width = ROW_WIDTH + 2.0 * MENU_PAD;
        let x = (trigger.origin.x - 5.05 - MENU_PAD).clamp(EDGE, w - EDGE - width);
        let top = super::super::TOP_BAR_HEIGHT + EDGE;
        // Use the menu's horizontal projection, not the smaller card's.
        let bottom = bottom_above_composer(h, layout.composer, x, width);
        let available = bottom - top;
        if available < ROW_HEIGHT + 2.0 * MENU_PAD {
            return None;
        }
        // Align the checked item with the trigger where possible. If only
        // a sliver fits below it, move up enough for a useful viewport.
        let desired = trigger.origin.y - 2.8 - MENU_PAD - row_y(selected);
        let minimum = (4.0 * ROW_HEIGHT + GROUP_GAP + 2.0 * MENU_PAD).min(available);
        let y = desired.clamp(top, (bottom - minimum).max(top));
        let height = (bottom - y).min(CONTENT_HEIGHT + 2.0 * MENU_PAD);
        Some(Self {
            bounds: Rect::xywh(x, y, width, height),
            clip: Rect::xywh(
                x + MENU_PAD,
                y + MENU_PAD,
                ROW_WIDTH,
                height - 2.0 * MENU_PAD,
            ),
        })
    }

    fn max_offset(self) -> f32 {
        (CONTENT_HEIGHT - self.clip.size.y).max(0.0)
    }

    fn offset(self, top: u8) -> f32 {
        row_y(top).min(self.max_offset())
    }

    fn max_top(self) -> u8 {
        (0..COUNT)
            .find(|&index| row_y(index) + EPS >= self.max_offset())
            .unwrap_or(LAST)
    }

    fn reveal(self, top: u8, index: u8) -> u8 {
        let limit = self.max_top();
        let top = top.min(limit);
        let y = row_y(index);
        let offset = self.offset(top);
        if y + EPS < offset {
            index.min(limit)
        } else if y + ROW_HEIGHT > offset + self.clip.size.y + EPS {
            (top..=limit)
                .find(|&i| self.offset(i) + self.clip.size.y + EPS >= y + ROW_HEIGHT)
                .unwrap_or(limit)
        } else {
            top
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Row {
    pub(super) index: u8,
    pub(super) bounds: Rect,
    uncut: Rect,
}

#[derive(Clone, Copy)]
pub(super) struct Menu {
    frame: Frame,
    top: u8,
}

impl Menu {
    pub(super) fn bounds(self) -> Rect {
        self.frame.bounds
    }

    fn y(self, index: u8) -> f32 {
        self.frame.clip.origin.y + row_y(index) - self.frame.offset(self.top)
    }

    pub(super) fn rows(self) -> impl Iterator<Item = Row> {
        let clip = self.frame.clip;
        (0..COUNT).filter_map(move |index| {
            let y = self.y(index);
            let start = y.max(clip.origin.y);
            let end = (y + ROW_HEIGHT).min(clip.origin.y + clip.size.y);
            (end > start + EPS).then_some(Row {
                index,
                bounds: Rect::xywh(clip.origin.x, start, clip.size.x, end - start),
                uncut: Rect::xywh(clip.origin.x, y, clip.size.x, ROW_HEIGHT),
            })
        })
    }

    fn hit(self, point: Point2D) -> Option<Row> {
        self.rows().find(|row| row.bounds.contains(point))
    }

    fn in_view(self, highlight: u8) -> u8 {
        let full = self
            .rows()
            .filter(|row| row.bounds.size.y + EPS >= ROW_HEIGHT);
        full.min_by_key(|row| row.index.abs_diff(highlight))
            .map_or(highlight, |row| row.index)
    }
}

pub(super) fn open_menu(state: &EditorState, layout: Layout) -> Option<Menu> {
    let BlendPicker::Menu { highlight, top } = mode(state) else {
        return None;
    };
    let frame = Frame::new(layout, selected(state))?;
    Some(Menu {
        frame,
        top: frame.reveal(top, highlight.min(LAST)),
    })
}

pub(super) fn can_open(state: &EditorState, layout: Layout) -> bool {
    Frame::new(layout, selected(state)).is_some()
}

pub(super) fn focus_trigger(state: &mut EditorState) -> bool {
    if !model::kind(state).is_some_and(has_shadow_fields) {
        return false;
    }
    take_header_focus(state);
    type_picker::set(state, Picker::Idle);
    set(state, BlendPicker::Trigger)
}

pub(super) fn trigger(state: &mut EditorState, layout: Layout) -> bool {
    let highlight = selected(state);
    let frame = Frame::new(layout, highlight);
    if matches!(mode(state), BlendPicker::Menu { .. }) || frame.is_none() {
        return focus_trigger(state);
    }
    focus_trigger(state);
    let top = frame.unwrap().reveal(0, highlight);
    set(state, BlendPicker::Menu { highlight, top })
}

pub(super) fn choose(state: &mut EditorState, index: u8) -> bool {
    let Some(choice) = MODES.get(usize::from(index)) else {
        return false;
    };
    if !matches!(mode(state), BlendPicker::Menu { .. })
        || !model::kind(state).is_some_and(has_shadow_fields)
    {
        return false;
    }
    if selected(state) != index && !model::set_blend_mode(state, choice.clone()) {
        return false;
    }
    focus_trigger(state);
    true
}

pub(super) fn focus_row(state: &mut EditorState, menu: Menu, highlight: u8) -> bool {
    let top = menu.frame.reveal(menu.top, highlight);
    set(state, BlendPicker::Menu { highlight, top })
}

pub(super) fn press(
    state: &mut EditorState,
    layout: Layout,
    point: Point2D,
) -> Option<PropertyOverlayPress> {
    if let Some(menu) = open_menu(state, layout) {
        if let Some(row) = menu.hit(point) {
            choose(state, row.index);
        } else if !menu.bounds().contains(point) {
            if layout.bounds.contains(point) {
                focus_trigger(state);
            } else {
                model::close(state);
            }
        }
        return Some(PropertyOverlayPress::Swallow);
    }
    if layout.blend_trigger()?.contains(point) {
        trigger(state, layout);
        return Some(PropertyOverlayPress::Swallow);
    }
    None
}

fn active_layout(state: &EditorState, size: (f32, f32), now: u64) -> Option<Layout> {
    if !matches!(mode(state), BlendPicker::Menu { .. })
        || state.ui.color_picker.is_some()
        || super::super::editor_menus::higher_surface(state, now)
    {
        return None;
    }
    layout_at(state, size)
}

pub(crate) fn owns_accessibility(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    active_layout(state, (w, h), now).is_some_and(|layout| open_menu(state, layout).is_some())
}

pub(crate) fn press_open(
    state: &mut EditorState,
    point: Point2D,
    size: (f32, f32),
    now: u64,
) -> Option<bool> {
    let layout = active_layout(state, size, now)?;
    open_menu(state, layout)?;
    press(state, layout, point).map(|_| true)
}

pub(crate) fn dismiss_open(state: &mut EditorState, size: (f32, f32), now: u64) -> bool {
    active_layout(state, size, now)
        .is_some_and(|layout| open_menu(state, layout).is_some() && model::escape(state))
}

pub(super) fn hover(host: &mut (impl NavigationHost + ?Sized), point: Point2D) -> Option<bool> {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let menu = open_menu(state, active_layout(state, (w, h), now)?)?;
    let changed = menu
        .hit(point)
        .filter(|row| row.bounds.size.y + EPS >= ROW_HEIGHT)
        .is_some_and(|row| focus_row(state, menu, row.index));
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}

pub(crate) fn scroll(
    state: &mut EditorState,
    point: Point2D,
    delta: f32,
    size: (f32, f32),
    now: u64,
) -> Option<bool> {
    let menu = open_menu(state, active_layout(state, size, now)?)?;
    // Both hosts use negative deltas to scroll a popup towards later rows.
    if !menu.bounds().contains(point) || !delta.is_finite() || delta.abs() < 0.5 {
        return Some(false);
    }
    let BlendPicker::Menu { highlight, .. } = mode(state) else {
        return Some(false);
    };
    let steps = (delta.abs() / ROW_HEIGHT)
        .round()
        .clamp(1.0, f32::from(LAST)) as i8;
    let step = if delta < 0.0 { steps } else { -steps };
    let top = menu
        .top
        .saturating_add_signed(step)
        .min(menu.frame.max_top());
    let next = Menu { top, ..menu };
    let highlight = next.in_view(highlight);
    Some(set(state, BlendPicker::Menu { highlight, top }))
}

pub(super) fn menu_key(state: &mut EditorState, layout: Layout, key: &str, highlight: u8) {
    if key == "Escape" {
        model::escape(state);
        return;
    }
    let Some(menu) = open_menu(state, layout) else {
        return;
    };
    let index = highlight.min(LAST);
    let page = menu
        .rows()
        .filter(|row| row.bounds.size.y + EPS >= ROW_HEIGHT)
        .count() as u8;
    let next = match key {
        "Enter" | " " | "Space" => {
            choose(state, index);
            return;
        }
        "ArrowUp" => (index + LAST) % COUNT,
        "ArrowDown" => (index + 1) % COUNT,
        "Home" => 0,
        "End" => LAST,
        "PageUp" => index.saturating_sub(page.max(1)),
        "PageDown" => index.saturating_add(page.max(1)).min(LAST),
        _ => return,
    };
    focus_row(state, menu, next);
}

pub(super) fn paint_trigger(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    layout: Layout,
) {
    let Some(rect) = layout.blend_trigger() else {
        return;
    };
    let changed_blend = selected(state) != 0;
    if changed_blend {
        cx.backend
            .fill_round_rect(rect, 6.0, theme.primary.with_alpha(0.18));
    }
    if mode(state) == BlendPicker::Trigger {
        crate::workspace_accessibility::paint_focus(cx.backend, rect, 6.0, theme);
    }
    let ink = if changed_blend {
        theme.primary
    } else {
        theme.muted_foreground
    };
    let ink = if can_open(state, layout) {
        ink
    } else {
        ink.with_alpha(0.4)
    };
    cx.backend
        .stroke_svg_path(DROPLET, center(rect) - Point2D::splat(8.0), 16.0, ink, 1.35);
}

pub(super) fn paint_menu(cx: &mut PaintCx<'_>, state: &EditorState, theme: &Theme, layout: Layout) {
    let Some(menu) = open_menu(state, layout) else {
        return;
    };
    let BlendPicker::Menu { highlight, .. } = mode(state) else {
        return;
    };
    let selected = selected(state);
    cx.backend
        .fill_round_rect(menu.bounds(), 8.0, theme.popover);
    cx.backend
        .stroke_round_rect(menu.bounds(), 8.0, theme.border, 1.0);
    cx.backend.save();
    let clip = menu.frame.clip;
    cx.backend.clip_rect(clip);
    for group in GROUPS {
        let y = menu.y(group) - GROUP_GAP * 0.5;
        if y > clip.origin.y && y < clip.origin.y + clip.size.y {
            cx.backend.stroke_line(
                Point2D::new(clip.origin.x, y),
                Point2D::new(clip.origin.x + clip.size.x, y),
                theme.border,
                1.0,
            );
        }
    }
    for row in menu.rows() {
        let rect = row.uncut;
        let checked = row.index == selected;
        if highlight == row.index {
            cx.backend.fill_round_rect(rect, 5.0, theme.muted);
        }
        let text = super::super::text_metrics::fit_chrome(
            cx.backend,
            label(state, row.index),
            rect.size.x - if checked { 28.0 } else { 16.0 },
            11.0,
        );
        super::label(
            cx,
            &text,
            rect.origin.x + 8.0,
            jian_widgets::centered_text_baseline_y(rect, 11.0),
            theme.foreground,
        );
        if checked {
            draw_icon(
                cx.backend,
                Icon::Check,
                Point2D::new(rect.origin.x + rect.size.x - 19.0, center(rect).y - 6.0),
                12.0,
                theme.foreground,
                1.4,
            );
        }
    }
    cx.backend.restore();
    let max_offset = menu.frame.max_offset();
    if max_offset > EPS {
        let thumb = (clip.size.y * clip.size.y / CONTENT_HEIGHT).clamp(12.0, clip.size.y);
        let y = clip.origin.y + (clip.size.y - thumb) * menu.frame.offset(menu.top) / max_offset;
        let x = menu.bounds().origin.x + menu.bounds().size.x - 3.0;
        cx.backend.fill_round_rect(
            Rect::xywh(x, y, 2.0, thumb),
            1.0,
            theme.muted_foreground.with_alpha(0.55),
        );
    }
}
