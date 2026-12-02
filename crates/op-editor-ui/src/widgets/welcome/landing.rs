use super::*;
use crate::widgets::{AIChatPlaceholder, PaintCx, Widget};

pub const SUGGESTIONS: [&str; 4] = [
    "Design a clean SaaS dashboard for a solar energy monitoring startup",
    "Design a control panel for a humanoid robotics factory floor",
    "Design a warm, minimal booking site for a Lisbon coworking space",
    "Compare how Linear and Jira triage a bug, with the workflows side by side",
];

pub fn landing_composer_rect(state: &EditorState, w: f32, h: f32, now: u64) -> Rect {
    let panel = AIChatPlaceholder::from_editor_at(state, now);
    let width = (w - 32.).clamp(1., 598.);
    let height =
        crate::widgets::editor_composer_card::height(&panel, width, 1.).clamp(0., h * 0.35);
    let top = (h * 0.514).clamp(90., (h - 135.).max(90.));
    Rect::xywh((w - width) / 2., top, width, height)
}

const HISTORY_ROW: f32 = 46.;

pub fn history_viewport(w: f32, h: f32, expanded: bool) -> Option<Rect> {
    if w < 1060. && !expanded {
        return None;
    }
    let width = if w >= 1060. {
        ((w - 650.) / 2. - 45.).min(286.)
    } else {
        (w - 48.).min(286.)
    };
    let bottom = if w >= 1060. {
        h - 98.
    } else {
        (h * 0.514 - 47.).max(181.)
    };
    Some(Rect::xywh(
        28.,
        138.,
        width.max(1.),
        (bottom - 138.).max(1.),
    ))
}

pub fn max_history_scroll(state: &EditorState, w: f32, h: f32) -> f32 {
    let ui = &state.editor_ui.welcome;
    history_viewport(w, h, ui.history_expanded).map_or(0., |view| {
        let rows = if ui.history_expanded {
            ui.history.len()
        } else {
            ui.history.len().min(5)
        };
        (rows as f32 * HISTORY_ROW - view.size.y).max(0.)
    })
}

pub(super) fn controls(state: &EditorState, w: f32, h: f32) -> Vec<Control> {
    let mut items = vec![];
    let cx = w / 2.;
    let composer = landing_composer_rect(state, w, h, 0);
    let after = composer.origin.y + composer.size.y + 20.;
    add(
        &mut items,
        Action::Home,
        Rect::xywh(cx - 104., 8., 79., 37.),
        "Home",
    );
    add(
        &mut items,
        Action::NewChat,
        Rect::xywh(cx - 24., 8., 127., 37.),
        "New chat    +",
    );
    let brand_x = if cfg!(target_os = "macos") { 94. } else { 18. };
    add(
        &mut items,
        Action::Replay,
        Rect::xywh(brand_x, 11., 111., 31.),
        "Welcome tour",
    );
    let bar = crate::widgets::TopBar::for_editor(state);
    let top = Rect::xywh(0., 0., w, crate::widgets::TOP_BAR_HEIGHT);
    use crate::widgets::TopBarHit as Hit;
    use op_editor_core::TopBarButton as Button;
    for (button, action, name) in [
        (Button::OpenAccount, Hit::Account, "Account"),
        (Button::OpenCollaboration, Hit::Collaboration, "Share"),
        (Button::OpenAssetCenter, Hit::OpenAssetCenter, "Goodies"),
        (Button::TogglePreview, Hit::TogglePreview, "Play"),
        (Button::BrowserSidebar, Hit::BrowserSidebar, "Browser"),
    ] {
        if let Some(bounds) = bar
            .button_rect(top, button)
            .filter(|r| r.origin.x > cx + 116.)
        {
            add(&mut items, Action::WindowCommand(action), bounds, name);
        }
    }
    add(
        &mut items,
        Action::Canvas,
        Rect::xywh(cx - 147., after, 139., 40.),
        "Go to Canvas",
    );
    add(
        &mut items,
        Action::Browser,
        Rect::xywh(cx, after, 147., 40.),
        "Open Browser",
    );
    let ui = &state.editor_ui.welcome;
    let total = ui.history.len();
    if let Some(view) = history_viewport(w, h, ui.history_expanded) {
        let visible = if ui.history_expanded {
            total
        } else {
            total.min(5)
        };
        let offset = ui.history_scroll.min(max_history_scroll(state, w, h));
        for (index, row) in ui.history.iter().take(visible).enumerate() {
            let rect = Rect::xywh(
                view.origin.x,
                view.origin.y + index as f32 * HISTORY_ROW - offset,
                view.size.x,
                HISTORY_ROW,
            );
            items.push(Control {
                action: Action::History(row.target),
                rect,
                label: row.title.clone(),
                subtitle: Some(row.source.clone()),
            });
        }
        if total > 5 || w < 1060. {
            let y = view.origin.y + (visible as f32 * HISTORY_ROW).min(view.size.y) + 5.;
            add(
                &mut items,
                Action::MoreHistory,
                Rect::xywh(28., y, 110., 30.),
                if ui.history_expanded {
                    "Show less"
                } else {
                    "Show more"
                },
            );
        }
    } else if total > 0 {
        add(
            &mut items,
            Action::MoreHistory,
            Rect::xywh(18., 55., 110., 29.),
            "Chat history",
        );
    }
    let count = if w < 760. { 1 } else { 2 };
    let slots = if state.editor_ui.welcome.suggestions_expanded {
        4
    } else {
        count
    };
    let max = (w - 150.).clamp(100., 1150.);
    let chip_w = max / count as f32;
    let left = (w - max - 82.) / 2.;
    for (i, label) in SUGGESTIONS.iter().enumerate().take(slots) {
        let row = if slots > count {
            (slots - 1) / count - i / count
        } else {
            0
        };
        add(
            &mut items,
            Action::Suggested(i),
            Rect::xywh(
                left + (i % count) as f32 * chip_w,
                h - 45. - row as f32 * 33.,
                chip_w - 15.,
                28.,
            ),
            *label,
        );
    }
    add(
        &mut items,
        Action::MoreSuggestions,
        Rect::xywh(left + max, h - 45., 86., 28.),
        if slots > count {
            "Show less"
        } else {
            "Show more"
        },
    );
    items
}

pub(super) fn paint(b: &mut dyn RenderBackend, state: &EditorState, w: f32, h: f32, now: u64) {
    let bg = Color::rgb_u8(24, 24, 27);
    b.fill_rect(Rect::xywh(0., 0., w, h), bg);
    let cx = w * 0.5;
    let cy = h * 0.48;
    let step = 24.;
    let mut y = 15.;
    while y < h {
        let mut x = cx % step;
        while x < w {
            let dx = (x - cx) / (w * 0.44).max(1.);
            let dy = (y - cy) / (h * 0.54).max(1.);
            let alpha = (1. - (dx * dx + dy * dy)).max(0.) * 0.15;
            if alpha > 0.015 {
                b.fill_round_rect(Rect::xywh(x, y, 1.5, 1.5), 0.75, INK.with_alpha(alpha));
            }
            x += step;
        }
        y += step;
    }
    let brand_x = if cfg!(target_os = "macos") { 94. } else { 18. };
    art::brand(b, Rect::xywh(brand_x, 17., 19., 19.));
    text(
        b,
        "OpenPencil",
        Rect::xywh(brand_x + 22., 10., 106., 32.),
        15.,
        620,
        INK,
        false,
    );
    if w >= 1060. || state.editor_ui.welcome.history_expanded {
        text(
            b,
            "Chat history",
            Rect::xywh(28., 72., 230., 29.),
            16.,
            530,
            INK,
            false,
        );
        if !state.editor_ui.welcome.history.is_empty() {
            text(
                b,
                state.editor_ui.welcome.history_error.as_deref().unwrap_or(
                    if state.editor_ui.welcome.history_today {
                        "Today"
                    } else {
                        "Recent"
                    },
                ),
                Rect::xywh(28., 111., 250., 22.),
                12.,
                520,
                SUB,
                false,
            );
        }
    }
    surface(b, Rect::xywh(cx - 105., 8., 212., 37.), 20., DARK);
    let rect = landing_composer_rect(state, w, h, now);
    let size = (h * 0.103).clamp(46., 115.);
    let title_y = (rect.origin.y - 105.).max(110.);
    art::landing_mark(
        b,
        Rect::xywh(cx - size / 2., title_y - size - 15., size, size),
    );
    text(
        b,
        "design. build. create.",
        Rect::xywh(cx - 255., title_y, 510., 44.),
        28.,
        550,
        INK,
        true,
    );
    let doc = state
        .editor_ui
        .welcome
        .workspace_name
        .as_deref()
        .or(state.editor_ui.file_name_display.as_deref())
        .unwrap_or("Untitled");
    let name_w = (b.measure_text(doc, 13.) + 21.).clamp(75., 230.);
    let tag = Rect::xywh(cx - name_w / 2. + 8., title_y + 58., name_w, 23.);
    surface(b, tag, 7., DARK);
    text(b, doc, tag, 13., 550, INK, true);
    text(
        b,
        "in",
        Rect::xywh(tag.origin.x - 22., tag.origin.y, 18., 23.),
        12.,
        540,
        SUB,
        true,
    );
    let controls = controls(state, w, h);
    let left = controls
        .iter()
        .filter(|it| matches!(it.action, Action::WindowCommand(_)))
        .map(|it| it.rect.origin.x)
        .fold(w, f32::min);
    if left < w {
        let bar = crate::widgets::TopBar::for_editor(state);
        b.save();
        b.clip_rect(Rect::xywh(
            left - 2.,
            0.,
            w - left + 2.,
            crate::widgets::TOP_BAR_HEIGHT,
        ));
        bar.paint(
            &mut PaintCx { backend: b },
            Rect::xywh(0., 0., w, crate::widgets::TOP_BAR_HEIGHT),
        );
        b.restore();
    }
    for (idx, c) in controls.iter().enumerate() {
        if let Some(source) = &c.subtitle {
            if let Some(view) = history_viewport(w, h, state.editor_ui.welcome.history_expanded) {
                if c.rect.origin.y + c.rect.size.y <= view.origin.y
                    || c.rect.origin.y >= view.origin.y + view.size.y
                {
                    continue;
                }
                b.save();
                b.clip_rect(view);
                if state.editor_ui.welcome.hover == Some(idx) {
                    b.fill_round_rect(c.rect, 7., PANEL);
                }
                let r = c.rect;
                let title = Rect::xywh(r.origin.x + 1., r.origin.y + 2., r.size.x - 5., 23.);
                let detail = Rect::xywh(title.origin.x, r.origin.y + 23., title.size.x, 19.);
                text(b, &c.label, title, 13.5, 500, INK.with_alpha(0.76), false);
                text(b, source, detail, 11.5, 420, SUB.with_alpha(0.7), false);
                if state.editor_ui.welcome.keyboard_focus == Some(idx) {
                    b.stroke_round_rect(r, 7., BLUE, 2.);
                }
                b.restore();
            }
            continue;
        }
        if matches!(c.action, Action::Replay | Action::WindowCommand(_)) {
            if state.editor_ui.welcome.keyboard_focus == Some(idx) {
                b.stroke_round_rect(c.rect, 8., BLUE, 2.);
            }
            continue;
        }
        let hot = state.editor_ui.welcome.hover == Some(idx);
        if matches!(c.action, Action::NewChat | Action::Canvas | Action::Browser) || hot {
            surface(
                b,
                c.rect,
                if matches!(c.action, Action::NewChat | Action::Home) {
                    16.
                } else {
                    9.
                },
                if hot { BORDER } else { PANEL },
            );
        }
        let (glyph, centered) = match c.action {
            Action::Home => (Some(Icon::Home), true),
            Action::NewChat => (Some(Icon::MessageSquare), true),
            Action::Canvas => (Some(Icon::Frame), true),
            Action::Browser => (Some(Icon::Globe), true),
            Action::History(_) | Action::MoreHistory => (None, false),
            _ => (None, true),
        };
        let mut tr = c.rect;
        if let Some(symbol) = glyph {
            icon(
                b,
                symbol,
                Point2D::new(tr.origin.x + 18., center(tr).y),
                14.,
                INK,
            );
            tr.origin.x += 27.;
            tr.size.x -= 30.;
        }
        let color = if matches!(
            c.action,
            Action::Suggested(_) | Action::Replay | Action::MoreSuggestions
        ) {
            SUB.with_alpha(0.8)
        } else {
            INK
        };
        text(
            b,
            &c.label,
            tr,
            if matches!(c.action, Action::Suggested(_)) {
                12.5
            } else {
                13.5
            },
            500,
            color,
            centered,
        );
        if state.editor_ui.welcome.keyboard_focus == Some(idx) {
            b.stroke_round_rect(c.rect, 8., BLUE, 2.);
        }
    }
    let panel = AIChatPlaceholder::from_editor_at(state, now);
    panel.paint_with_model_child(&mut PaintCx { backend: b }, rect, w, h);
}
