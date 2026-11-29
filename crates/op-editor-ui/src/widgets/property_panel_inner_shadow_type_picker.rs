//! Effect type control shared by paint, pointer, keyboard and accessibility.

use super::*;

const ROW_HEIGHT: f32 = 26.6;
const MENU_PAD: f32 = 5.0;
const MENU_WIDTH: f32 = 200.0;
const MENU_OFFSET: f32 = 22.0;
const FONT: f32 = 11.0;

pub(super) const KINDS: [Kind; 5] = [
    Kind::DropShadow,
    Kind::InnerShadow,
    Kind::LayerBlur,
    Kind::BackgroundBlur,
    Kind::Shader,
];

pub(super) fn label(state: &EditorState, kind: Kind) -> &'static str {
    tr(
        state,
        match kind {
            Kind::DropShadow => "effects.dropShadow",
            Kind::InnerShadow => "effects.addInnerShadow",
            Kind::LayerBlur => "effects.addLayerBlur",
            Kind::BackgroundBlur => "effects.addBackgroundBlur",
            Kind::Shader => "fill.shader",
        },
    )
}

pub(crate) fn icon(kind: Kind) -> Icon {
    match kind {
        Kind::DropShadow => Icon::Copy,
        Kind::InnerShadow => Icon::SquareRoundCorner,
        Kind::LayerBlur => Icon::Focus,
        Kind::BackgroundBlur => Icon::Frame,
        Kind::Shader => Icon::Sparkles,
    }
}

pub(super) fn mode(state: &EditorState) -> Picker {
    state
        .ui
        .inner_shadow_inspector
        .as_ref()
        .map_or(Picker::Idle, |owner| owner.type_picker)
}

pub(super) fn set(state: &mut EditorState, next: Picker) -> bool {
    if model::index(state).is_none() {
        return false;
    }
    let owner = state.ui.inner_shadow_inspector.as_mut().unwrap();
    std::mem::replace(&mut owner.type_picker, next) != next
}

#[derive(Clone, Copy)]
pub(super) struct Menu {
    pub(super) bounds: Rect,
}

impl Menu {
    fn for_card(layout: Layout) -> Option<Self> {
        let trigger = layout.trigger();
        let height = ROW_HEIGHT * KINDS.len() as f32 + 2.0 * MENU_PAD;
        let top = super::super::TOP_BAR_HEIGHT + EDGE;
        if layout.bottom < top + height {
            return None;
        }
        let width = (trigger.size.x - 10.0).min(MENU_WIDTH);
        let right = layout.bounds.origin.x + layout.bounds.size.x;
        let selected = slot(layout.kind) as f32;
        // Align the committed option with the trigger, as in Pen. Move
        // the whole list up when the viewport or pinned composer crowds it.
        let y = center(trigger).y - 1.0 - MENU_PAD - (selected + 0.5) * ROW_HEIGHT;
        Some(Self {
            bounds: Rect::xywh(
                (trigger.origin.x + MENU_OFFSET).min(right - width),
                y.clamp(top, layout.bottom - height),
                width,
                height,
            ),
        })
    }

    pub(super) fn row(self, kind: Kind) -> Rect {
        Rect::xywh(
            self.bounds.origin.x + MENU_PAD,
            self.bounds.origin.y + MENU_PAD + slot(kind) as f32 * ROW_HEIGHT,
            self.bounds.size.x - 2.0 * MENU_PAD,
            ROW_HEIGHT,
        )
    }

    fn hit(self, point: Point2D) -> Option<Kind> {
        KINDS
            .into_iter()
            .find(|&kind| self.row(kind).contains(point))
    }
}

pub(super) fn slot(kind: Kind) -> usize {
    KINDS.iter().position(|&item| item == kind).unwrap()
}

pub(super) fn open_menu(state: &EditorState, layout: Layout) -> Option<Menu> {
    matches!(mode(state), Picker::Menu(_))
        .then(|| Menu::for_card(layout))
        .flatten()
}

pub(super) fn trigger(state: &mut EditorState, layout: Layout) -> bool {
    let next = match mode(state) {
        Picker::Menu(_) => Picker::Trigger,
        _ if Menu::for_card(layout).is_some() => Picker::Menu(layout.kind),
        _ => Picker::Trigger,
    };
    take_header_focus(state, next)
}

pub(super) fn take_header_focus(state: &mut EditorState, mode: Picker) -> bool {
    let ui = &mut state.editor_ui;
    ui.editor_chrome_motion.keyboard_focus = None;
    ui.editor_menus.returned_focus = None;
    ui.pinned_chat_header.focus = None;
    ui.pinned_composer_action_focused = false;
    ui.run_settings.focus = None;
    ui.run_settings.keyboard_focus = false;
    ui.composer_model_focus = None;
    set(state, mode)
}

pub(super) fn choose(state: &mut EditorState, kind: Kind, size: (f32, f32)) -> bool {
    if !matches!(mode(state), Picker::Menu(_)) || !model::can_set_kind(state, kind) {
        return false;
    }
    if model::kind(state) != Some(kind) && model::set_kind(state, kind) {
        reveal(state, size);
    }
    set(state, Picker::Trigger);
    true
}

pub(super) fn press(
    state: &mut EditorState,
    layout: Layout,
    size: (f32, f32),
    point: Point2D,
) -> Option<PropertyOverlayPress> {
    if let Some(menu) = open_menu(state, layout) {
        if let Some(kind) = menu.hit(point) {
            choose(state, kind, size);
        } else if !menu.bounds.contains(point) {
            if layout.bounds.contains(point) {
                set(state, Picker::Trigger);
            } else {
                model::close(state);
            }
        }
        return Some(PropertyOverlayPress::Swallow);
    }
    if layout.trigger().contains(point) {
        trigger(state, layout);
        return Some(PropertyOverlayPress::Swallow);
    }
    None
}

pub(crate) fn hover(host: &mut (impl NavigationHost + ?Sized), point: Point2D) -> Option<bool> {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let menu = menu_at(state, (w, h), now)?;
    if !menu.bounds.contains(point) {
        return None;
    }
    let changed = menu
        .hit(point)
        .is_some_and(|kind| model::can_set_kind(state, kind) && set(state, Picker::Menu(kind)));
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}

pub(crate) fn covers(state: &EditorState, size: (f32, f32), point: Point2D, now: u64) -> bool {
    menu_at(state, size, now).is_some_and(|menu| menu.bounds.contains(point))
}

fn menu_at(state: &EditorState, size: (f32, f32), now: u64) -> Option<Menu> {
    if !matches!(mode(state), Picker::Menu(_))
        || super::super::editor_menus::higher_surface(state, now)
    {
        return None;
    }
    open_menu(state, layout_at(state, size)?)
}

pub(super) fn menu_key(state: &mut EditorState, key: &str, active: Kind, size: (f32, f32)) -> bool {
    match key {
        "Escape" => model::escape(state),
        "Enter" | " " | "Space" => choose(state, active, size),
        "ArrowUp" | "ArrowDown" | "Home" | "End" => {
            let current = slot(active);
            let n = KINDS.len();
            let next = (1..=n)
                .map(|step| match key {
                    "Home" => step - 1,
                    "End" => n - step,
                    "ArrowUp" => (n + current - step) % n,
                    _ => (current + step) % n,
                })
                .map(|slot| KINDS[slot])
                .find(|&kind| model::can_set_kind(state, kind));
            next.is_some_and(|kind| set(state, Picker::Menu(kind)))
        }
        _ => false,
    }
}

pub(super) fn paint(cx: &mut PaintCx<'_>, state: &EditorState, theme: &Theme, layout: Layout) {
    let r = layout.trigger();
    cx.backend.fill_round_rect(r, 6.0, theme.muted);
    if mode(state) == Picker::Trigger {
        crate::workspace_accessibility::paint_focus(cx.backend, r, 6.0, theme);
    }
    draw_kind(cx, state, theme, layout.kind, r, theme.foreground);
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        Point2D::new(r.origin.x + r.size.x - 19.0, center(r).y - 6.0),
        12.0,
        theme.muted_foreground,
        1.3,
    );
}

pub(super) fn paint_menu(cx: &mut PaintCx<'_>, state: &EditorState, theme: &Theme, layout: Layout) {
    let Picker::Menu(active) = mode(state) else {
        return;
    };
    let Some(menu) = open_menu(state, layout) else {
        return;
    };
    cx.backend.fill_round_rect(menu.bounds, 8.0, theme.popover);
    cx.backend
        .stroke_round_rect(menu.bounds, 8.0, theme.border, 1.0);
    for kind in KINDS {
        let row = menu.row(kind);
        let allowed = model::can_set_kind(state, kind);
        let ink = if allowed {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        if active == kind && allowed {
            cx.backend.fill_round_rect(row, 5.0, theme.muted);
        }
        draw_kind(cx, state, theme, kind, row, ink);
        if kind == layout.kind {
            draw_icon(
                cx.backend,
                Icon::Check,
                Point2D::new(row.origin.x + row.size.x - 20.0, center(row).y - 6.0),
                12.0,
                ink,
                1.4,
            );
        }
    }
}

fn draw_kind(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    kind: Kind,
    r: Rect,
    ink: Color,
) {
    draw_icon(
        cx.backend,
        icon(kind),
        Point2D::new(r.origin.x + 9.0, center(r).y - 6.0),
        12.0,
        theme.muted_foreground,
        1.3,
    );
    let text = super::super::text_metrics::fit_chrome(
        cx.backend,
        label(state, kind),
        r.size.x - 48.0,
        FONT,
    );
    super::label(
        cx,
        &text,
        r.origin.x + 29.0,
        jian_widgets::centered_text_baseline_y(r, FONT),
        ink,
    );
}
