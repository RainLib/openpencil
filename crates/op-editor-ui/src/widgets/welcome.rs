//! First-run pages and New Chat landing. Paint, pointer input and accessibility
//! share the same rectangles in logical window coordinates.
mod art;
mod landing;
mod pages;

use super::icons::{draw_icon, Icon};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};
pub use landing::{history_viewport, landing_composer_rect, max_history_scroll, SUGGESTIONS};
use op_editor_core::agent_settings_builtin_presets::BuiltinAgentPresetKey;
use op_editor_core::editor_ui_state::onboarding::STEPS;
use op_editor_core::{AgentProvider, AgentSettingsTab, EditorState, McpCli};
pub use pages::community_url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Back,
    Next,
    Close,
    CancelClose,
    Postpone,
    ReplayIntro,
    Mute,
    Step(usize),
    Connect(AgentProvider),
    Preset(BuiltinAgentPresetKey),
    Settings(AgentSettingsTab),
    Mcp(McpCli),
    ShowConfig,
    CloseConfig,
    CopyConfig,
    Community(usize),
    Home,
    NewChat,
    Canvas,
    Browser,
    History(op_editor_core::editor_ui_state::onboarding::HistoryTarget),
    MoreHistory,
    Suggested(usize),
    MoreSuggestions,
    Replay,
    WindowCommand(crate::widgets::TopBarHit),
}

#[derive(Clone, Debug)]
pub struct Control {
    pub action: Action,
    pub rect: Rect,
    pub label: String,
    pub subtitle: Option<String>,
}

#[derive(Clone, Copy)]
struct Layout {
    w: f32,
    h: f32,
    s: f32,
    scroll: f32,
}
impl Layout {
    fn new(w: f32, h: f32, scroll: f32) -> Self {
        let s = ((w - 44.) / 1200.).min((h - 112.) / 830.).clamp(0.60, 1.);
        Self { w, h, s, scroll }
    }
    // Reference canvas units: horizontal offsets from the window centre.
    fn body(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::xywh(
            self.w * 0.5 + x * self.s,
            52. + (y - 52.) * self.s - self.scroll,
            w * self.s,
            h * self.s,
        )
    }
    fn body_height(self, end: f32) -> f32 {
        self.body(0., end, 0., 0.).origin.y + self.scroll
    }
}

pub fn max_scroll(state: &EditorState, w: f32, h: f32) -> f32 {
    let l = Layout::new(w, h, 0.);
    let end = match state.editor_ui.welcome.step {
        Some(1) => 690.,
        Some(2) if state.editor_ui.welcome.config_expanded => 900.,
        Some(2) => 750.,
        Some(3) => 905.,
        Some(4..=6) => 825.,
        _ => 0.,
    };
    (l.body_height(end) - (h - 84.)).max(0.)
}

const INK: Color = Color::rgb_u8(239, 240, 242);
const SUB: Color = Color::rgb_u8(166, 176, 186);
const PANEL: Color = Color::rgb_u8(39, 39, 42);
const BORDER: Color = Color::rgb_u8(60, 60, 65);
const BLUE: Color = Color::rgb_u8(64, 150, 255);
const DARK: Color = Color::rgb_u8(25, 25, 28);

fn center(r: Rect) -> Point2D {
    Point2D::new(r.origin.x + r.size.x * 0.5, r.origin.y + r.size.y * 0.5)
}
fn text(
    b: &mut dyn RenderBackend,
    value: &str,
    r: Rect,
    size: f32,
    weight: u16,
    color: Color,
    centered: bool,
) {
    if r.size.x <= 1. || r.size.y <= 0. || value.is_empty() {
        return;
    }
    let fitted = super::text_metrics::fit_chrome(b, value, r.size.x, size);
    let width = b.measure_text_weighted(&fitted, size, weight);
    let x = if centered {
        center(r).x - width / 2.
    } else {
        r.origin.x
    };
    let y = jian_widgets::centered_text_baseline_y(r, size);
    let layout = TextLayout::single_run(&fitted, "system-ui", size, color.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    b.save();
    b.clip_rect(r);
    b.draw_text(&layout, Point2D::new(x, y));
    b.restore();
}
fn surface(b: &mut dyn RenderBackend, r: Rect, rad: f32, bg: Color) {
    b.fill_round_rect(r, rad, bg);
    b.stroke_round_rect(r, rad, BORDER, 1.);
}
fn icon(b: &mut dyn RenderBackend, kind: Icon, c: Point2D, size: f32, color: Color) {
    draw_icon(
        b,
        kind,
        Point2D::new(c.x - size / 2., c.y - size / 2.),
        size,
        color,
        1.5,
    );
}
fn add(items: &mut Vec<Control>, action: Action, rect: Rect, label: impl Into<String>) {
    items.push(Control {
        action,
        rect,
        label: label.into(),
        subtitle: None,
    });
}
fn is_body(a: Action) -> bool {
    matches!(
        a,
        Action::Connect(_)
            | Action::Preset(_)
            | Action::Settings(_)
            | Action::Mcp(_)
            | Action::ShowConfig
            | Action::CopyConfig
            | Action::Community(_)
    )
}
pub fn controls(state: &EditorState, w: f32, h: f32) -> Vec<Control> {
    control_list(state, w, h, true)
}
fn control_list(state: &EditorState, w: f32, h: f32, overlays: bool) -> Vec<Control> {
    let ui = &state.editor_ui.welcome;
    let Some(step) = ui.step else {
        return if ui.landing {
            landing::controls(state, w, h)
        } else {
            vec![]
        };
    };
    let l = Layout::new(w, h, ui.scroll);
    let mut items = Vec::new();
    if overlays && ui.close_confirm {
        let panel = modal(w, h, 410., 176.);
        add(
            &mut items,
            Action::CancelClose,
            Rect::xywh(
                panel.origin.x + panel.size.x - 237.,
                panel.origin.y + panel.size.y - 55.,
                85.,
                33.,
            ),
            "Cancel",
        );
        add(
            &mut items,
            Action::Postpone,
            Rect::xywh(
                panel.origin.x + panel.size.x - 141.,
                panel.origin.y + panel.size.y - 55.,
                120.,
                33.,
            ),
            "Continue Later",
        );
        return items;
    }
    if overlays && ui.config_expanded {
        let panel = modal(w, h, 565., 290.);
        add(
            &mut items,
            Action::CopyConfig,
            Rect::xywh(
                panel.origin.x + panel.size.x - 108.,
                panel.origin.y + panel.size.y - 51.,
                82.,
                31.,
            ),
            "Copy",
        );
        add(
            &mut items,
            Action::CloseConfig,
            Rect::xywh(
                panel.origin.x + panel.size.x - 50.,
                panel.origin.y + 9.,
                40.,
                34.,
            ),
            "Close",
        );
        return items;
    }
    if step == 0 {
        add(
            &mut items,
            Action::ReplayIntro,
            Rect::xywh(w / 2. - 80., h * 0.465 - 76., 160., 158.),
            "Replay welcome video",
        );
    }
    let back = Rect::xywh(w / 2. - 117., h - 72., 110., 42.);
    let next = Rect::xywh(
        if step == 0 { w / 2. - 68. } else { w / 2. + 3. },
        h - 72.,
        136.,
        42.,
    );
    add(
        &mut items,
        Action::Next,
        next,
        if step == 6 {
            "Start designing"
        } else {
            "Continue"
        },
    );
    if step > 0 {
        add(&mut items, Action::Back, back, "Back");
    }
    add(
        &mut items,
        Action::Close,
        Rect::xywh(w - 52., 12., 40., 38.),
        "Close tour",
    );
    if step == 0 {
        add(
            &mut items,
            Action::Mute,
            Rect::xywh(15., h - 67., 44., 38.),
            if ui.muted {
                "Enable sound"
            } else {
                "Mute sound"
            },
        );
    }
    let width = 6. * 26. + 33.;
    let mut x = (w - width) * 0.5;
    for (i, name) in STEPS.iter().enumerate() {
        let dot = if i == step { 33. } else { 7. };
        add(
            &mut items,
            Action::Step(i),
            Rect::xywh(x - 8., 14., dot + 16., 33.),
            *name,
        );
        x += dot + 19.;
    }
    pages::controls(state, l, step, &mut items);
    items
}
pub fn hit(state: &EditorState, w: f32, h: f32, p: Point2D) -> Option<(usize, Control)> {
    controls(state, w, h)
        .into_iter()
        .enumerate()
        .find(|(_, item)| {
            if matches!(item.action, Action::History(_))
                && !landing::history_viewport(w, h, state.editor_ui.welcome.history_expanded)
                    .is_some_and(|rect| rect.contains(p))
            {
                return false;
            }
            (!is_body(item.action) || (p.y >= 58. && p.y < h - 84.)) && item.rect.contains(p)
        })
}

fn modal(w: f32, h: f32, width: f32, height: f32) -> Rect {
    let width = width.min(w - 24.);
    let height = height.min(h - 24.);
    Rect::xywh((w - width) / 2., (h - height) / 2., width, height)
}

pub fn paint(b: &mut dyn RenderBackend, state: &EditorState, w: f32, h: f32, now: u64) {
    let ui = &state.editor_ui.welcome;
    let Some(step) = ui.step else {
        if ui.landing {
            landing::paint(b, state, w, h, now);
        }
        return;
    };
    let intro = step == 0;
    let bg = if intro {
        Color::rgb_u8(218, 223, 229)
    } else {
        DARK
    };
    b.fill_round_rect_linear_gradient(
        Rect::xywh(0., 0., w, h),
        0.,
        &[
            (0., bg),
            (
                1.,
                if intro {
                    Color::rgb_u8(229, 233, 238)
                } else {
                    Color::rgb_u8(40, 40, 44)
                },
            ),
        ],
        180.,
        1.,
    );
    let motion = if state.editor_ui.reduced_motion {
        1.
    } else {
        ((now.saturating_sub(ui.entered_ms) as f32) / 220.).clamp(0., 1.)
    };
    let l = Layout::new(w, h, ui.scroll);
    b.save();
    b.clip_rect(Rect::xywh(0., 58., w, (h - 142.).max(0.)));
    b.translate(Point2D::new(0., (1. - motion).powi(2) * 12.));
    if intro {
        art::intro(
            b,
            w,
            h,
            now.saturating_sub(ui.entered_ms),
            state.editor_ui.reduced_motion,
        );
    } else {
        pages::paint(b, l, step);
    }
    let page_controls = control_list(state, w, h, false);
    for (i, item) in page_controls
        .iter()
        .enumerate()
        .filter(|(_, control)| is_body(control.action))
    {
        paint_control(b, state, item, i, l);
    }
    b.restore();
    let c = if intro {
        Color::rgb_u8(43, 49, 57)
    } else {
        INK
    };
    let logo_x = if cfg!(target_os = "macos") { 94. } else { 17. };
    art::brand(b, Rect::xywh(logo_x, 20., 20., 20.));
    text(
        b,
        "OpenPencil",
        Rect::xywh(logo_x + 21., 13., 100., 36.),
        15.,
        630,
        c,
        false,
    );
    for (i, item) in page_controls
        .iter()
        .enumerate()
        .filter(|(_, control)| !is_body(control.action))
    {
        paint_control(b, state, item, i, l);
    }
    if ui.close_confirm || ui.config_expanded {
        b.fill_rect(Rect::xywh(0., 0., w, h), Color::BLACK.with_alpha(0.62));
        let (r, heading, desc) = if ui.close_confirm {
            (
                modal(w, h, 410., 176.),
                "Do you want to close the onboarding?",
                "You can continue from this step the next time you open OpenPencil.",
            )
        } else {
            (
                modal(w, h, 565., 290.),
                "MCP configuration",
                "Paste this into your tool’s MCP server settings to connect it to OpenPencil.",
            )
        };
        surface(b, r, 14., PANEL);
        text(
            b,
            heading,
            Rect::xywh(r.origin.x + 20., r.origin.y + 16., r.size.x - 57., 31.),
            17.,
            630,
            INK,
            false,
        );
        text(
            b,
            desc,
            Rect::xywh(r.origin.x + 20., r.origin.y + 51., r.size.x - 40., 34.),
            12.,
            450,
            SUB,
            false,
        );
        if ui.config_expanded {
            let code = Rect::xywh(r.origin.x + 20., r.origin.y + 92., r.size.x - 40., 139.);
            b.fill_round_rect(code, 7., DARK);
            for (i, line) in state
                .editor_ui
                .agent_settings
                .mcp_client_config_display_text()
                .lines()
                .take(7)
                .enumerate()
            {
                text(
                    b,
                    line,
                    Rect::xywh(
                        code.origin.x + 11.,
                        code.origin.y + 9. + i as f32 * 17.,
                        code.size.x - 22.,
                        18.,
                    ),
                    12.,
                    450,
                    INK,
                    false,
                );
            }
        }
    }
    for (i, item) in controls(state, w, h)
        .iter()
        .enumerate()
        .filter(|_| ui.close_confirm || ui.config_expanded)
    {
        paint_control(b, state, item, i, l);
    }
}

fn paint_control(
    b: &mut dyn RenderBackend,
    state: &EditorState,
    it: &Control,
    index: usize,
    l: Layout,
) {
    let ui = &state.editor_ui.welcome;
    let r = it.rect;
    let c = center(r);
    let s = l.s;
    let intro = ui.step == Some(0);
    let ink = if intro {
        Color::rgb_u8(49, 54, 61)
    } else {
        INK
    };
    let hot = ui.hover == Some(index);
    match it.action {
        Action::Step(i) => {
            let width = if ui.step == Some(i) { 32. } else { 7. };
            b.fill_round_rect(
                Rect::xywh(c.x - width / 2., c.y - 3.5, width, 7.),
                4.,
                if ui.step == Some(i) {
                    ink
                } else {
                    Color::rgb_u8(90, 94, 100)
                },
            );
        }
        Action::Next | Action::Back => {
            let primary = it.action == Action::Next;
            let fill = if primary {
                if intro {
                    Color::rgb_u8(41, 46, 51)
                } else {
                    Color::rgb_u8(229, 234, 240)
                }
            } else {
                PANEL
            };
            surface(
                b,
                r,
                8.,
                if hot {
                    if primary {
                        Color::rgb_u8(184, 198, 213)
                    } else {
                        BORDER
                    }
                } else {
                    fill
                },
            );
            let color = if primary && !intro { DARK } else { INK };
            let (label, dir) = if primary {
                (
                    Rect::xywh(r.origin.x + 7., r.origin.y, r.size.x - 35., r.size.y),
                    1.,
                )
            } else {
                (
                    Rect::xywh(r.origin.x + 29., r.origin.y, r.size.x - 33., r.size.y),
                    -1.,
                )
            };
            text(b, &it.label, label, 14., 600, color, true);
            art::arrow(
                b,
                Point2D::new(
                    if primary {
                        r.origin.x + r.size.x - 29.
                    } else {
                        r.origin.x + 33.
                    },
                    c.y,
                ),
                dir,
                color,
            );
        }
        Action::ReplayIntro => {}
        Action::Close | Action::CloseConfig => icon(b, Icon::Close, c, 16., SUB),
        Action::Mute => art::speaker(b, c, ui.muted, ink),
        Action::Connect(provider) => {
            let connected = state
                .editor_ui
                .agent_settings
                .provider_verified_connected(provider);
            surface(b, r, 14. * s, if hot { BORDER } else { PANEL });
            super::ai_chat_model_picker::paint_provider_logo(
                &mut super::PaintCx { backend: b },
                provider,
                Point2D::new(c.x - 19. * s, r.origin.y + 24. * s),
                38. * s,
                INK,
            );
            text(
                b,
                provider.name(),
                Rect::xywh(r.origin.x, r.origin.y + 69. * s, r.size.x, 27. * s),
                18. * s,
                620,
                INK,
                true,
            );
            let phase = state.editor_ui.agent_settings.provider_connection[provider.index()].phase;
            let label = if connected {
                "Connected"
            } else if phase == op_editor_core::agent_settings::ProviderConnectPhase::Probing {
                "Connecting…"
            } else if phase == op_editor_core::agent_settings::ProviderConnectPhase::Error {
                "Connection details"
            } else {
                "Connect"
            };
            let chip = Rect::xywh(
                c.x - 60. * s,
                r.origin.y + r.size.y - 42. * s,
                120. * s,
                27. * s,
            );
            b.fill_round_rect(
                chip,
                7. * s,
                if connected {
                    Color::rgb_u8(55, 92, 66)
                } else {
                    BORDER
                },
            );
            text(b, label, chip, 13. * s, 550, INK, true);
        }
        Action::Mcp(cli) => {
            art::client(b, cli, Point2D::new(c.x, r.origin.y + 26. * s), 36. * s);
            text(
                b,
                &it.label,
                Rect::xywh(r.origin.x, r.origin.y + 62. * s, r.size.x, 30. * s),
                15. * s,
                540,
                INK,
                true,
            );
            let on = state
                .editor_ui
                .agent_settings
                .mcp_cli_enabled
                .get(cli.index())
                .copied()
                .unwrap_or(false);
            let t = Rect::xywh(c.x - 17. * s, r.origin.y + 100. * s, 34. * s, 20. * s);
            b.fill_round_rect(
                t,
                11. * s,
                if on { Color::rgb_u8(116, 201, 94) } else { SUB },
            );
            b.fill_round_rect(
                Rect::xywh(
                    t.origin.x + if on { 17. * s } else { 3. * s },
                    t.origin.y + 3. * s,
                    14. * s,
                    14. * s,
                ),
                8. * s,
                INK,
            );
        }
        Action::Community(idx) => {
            art::community(b, r, idx, &it.label, s, hot);
        }
        _ => {
            surface(b, r, 7. * s, if hot { BORDER } else { PANEL });
            text(b, &it.label, r, 12.5 * s, 520, INK, true);
        }
    }
    if ui.keyboard_focus == Some(index) {
        b.stroke_round_rect(r, 7., BLUE, 2.);
    }
}
