//! `TopBar::paint_chrome` — the full top-bar composition pass.
//!
//! Split out of `top_bar.rs` to keep that file under the repo's
//! 800-line cap. `impl Widget for TopBar::paint` delegates straight
//! here. The geometry / consts / button-rect helpers + the small
//! free-fn painters live in `top_bar.rs` (re-exported `pub(super)`).

use super::{
    top_bar_geometry::estimated_text_width,
    top_bar_title::{FILE_LABEL_SIZE, FILE_STATUS_SIZE},
};
use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::text_metrics;
use crate::widgets::top_bar::*;
use crate::widgets::top_bar_window_control::paint_window_control_dots;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, TextLayout};
use op_editor_core::editor_ui_state::editor_chrome_motion::{ChromeControl, ChromeHover};
use op_editor_core::{ThemeMode, TopBarButton};

impl TopBar {
    fn paint_projects_button(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let hovered = self.is_hovered(TopBarButton::Home);
        let pressed = self.is_pressed(TopBarButton::Home);
        let base = self.file_title_ink();
        let (hover_ink, hover_alpha) = match self.theme_mode {
            ThemeMode::Dark => (Color::rgb_u8(244, 244, 245), 0.10),
            ThemeMode::Light => (base, 0.05),
        };
        if hovered || pressed {
            let alpha = if pressed {
                hover_alpha * 1.8
            } else {
                hover_alpha
            };
            cx.backend
                .fill_round_rect(rect, 6.0, base.with_alpha(alpha));
        }
        draw_icon(
            cx.backend,
            Icon::LayoutGrid,
            rect.origin + (rect.size - Point2D::splat(ICON_SIZE)) * 0.5,
            ICON_SIZE,
            if hovered || pressed { hover_ink } else { base },
            1.4,
        );
    }

    pub(super) fn paint_chrome(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        cx.backend.fill_rect(rect, self.theme.canvas_surface);

        let center_y = rect.origin.y + rect.size.y / 2.0;
        // ── Window-control dots ────────────────────────────────
        // macOS keeps the *native* traffic-light buttons (the
        // transparent title bar preserves them), so the custom
        // dots paint only on Windows / Linux — whose
        // `decorations(false)` window ships none. The desktop
        // runner wires custom-dot clicks via `window_control_at`.
        if self.show_traffic_controls && !cfg!(target_os = "macos") {
            paint_window_control_dots(cx, rect, self.traffic_hover);
        }
        if self.sidebar_in_header() {
            paint_icon_button(
                cx,
                &self.theme,
                self.sidebar_button_rect(rect).origin.x,
                center_y,
                Icon::PanelLeft,
                self.is_hovered(TopBarButton::ToggleSidebar),
                self.is_pressed(TopBarButton::ToggleSidebar),
            );
        }
        if self.file_controls_visible() {
            paint_compound_icon_button(
                cx,
                &self.theme,
                self.file_menu_rect_for(rect),
                Icon::FolderOpen,
                self.is_hovered(TopBarButton::ToggleFileMenu),
                self.is_pressed(TopBarButton::ToggleFileMenu),
            );
            paint_import_button(
                cx,
                &self.theme,
                self.import_button_rect(rect),
                self.is_hovered(TopBarButton::OpenImportMenu),
                self.is_pressed(TopBarButton::OpenImportMenu),
            );
            self.paint_projects_button(cx, self.home_button_rect(rect));
            cx.backend.fill_rect(
                self.title_divider_rect(rect),
                match self.theme_mode {
                    ThemeMode::Dark => Color::rgb_u8(50, 50, 53),
                    ThemeMode::Light => Color::rgb_u8(209, 209, 209),
                },
            );

            // Reserve the dirty label and optional Git button before eliding
            // the basename. Use the text runs' own family for hit parity.
            let title = self.title_layout(rect, |text, size| {
                cx.backend.measure_text_family(text, size, "system-ui")
            });
            if title.slot.size.x > 0.0 {
                cx.backend.save();
                cx.backend.clip_rect(title.slot);

                if !title.file_name.is_empty() {
                    let name = TextLayout::single_run(
                        &title.file_name,
                        "system-ui",
                        FILE_LABEL_SIZE,
                        self.file_title_ink().to_jian(),
                        Point2D::new(0.0, 0.0),
                    );
                    cx.backend
                        .draw_text(&name, Point2D::new(title.file_x, center_y + 5.0));
                }

                if let Some(edited_x) = title.edited_x {
                    let edited = TextLayout::single_run(
                        self.label_edited,
                        "system-ui",
                        FILE_STATUS_SIZE,
                        self.file_status_ink().to_jian(),
                        Point2D::new(0.0, 0.0),
                    );
                    cx.backend
                        .draw_text(&edited, Point2D::new(edited_x, center_y + 5.0));
                }

                // Git-panel button just right of the file name (TS
                // GitButton). It may collapse in an exceptionally narrow
                // window so the dirty marker remains visible.
                if let Some(git_rect) = title.git_rect {
                    let git_color = paint_hover_bg(
                        cx,
                        &self.theme,
                        git_rect,
                        self.is_hovered(TopBarButton::ToggleGitPanel),
                        self.is_pressed(TopBarButton::ToggleGitPanel),
                    );
                    draw_icon(
                        cx.backend,
                        Icon::GitBranch,
                        Point2D::new(
                            Self::git_icon_left(git_rect),
                            glyph_top(center_y, ICON_SIZE),
                        ),
                        ICON_SIZE,
                        git_color,
                        1.4,
                    );
                    if let Some(branch) = self.git_branch.as_deref() {
                        let label = TextLayout::single_run(
                            branch,
                            "system-ui",
                            11.0,
                            (git_color).to_jian(),
                            Point2D::new(0.0, 0.0),
                        );
                        cx.backend.draw_text(
                            &label,
                            Point2D::new(
                                Self::git_icon_left(git_rect) + ICON_SIZE + 6.0,
                                center_y + 4.0,
                            ),
                        );
                    }
                }

                cx.backend.restore();
            }
        }

        let theme_icon = match self.theme_mode {
            op_editor_core::ThemeMode::Dark => Icon::Sun,
            op_editor_core::ThemeMode::Light => Icon::Moon,
        };
        let preview_icon = if self.preview_active {
            Icon::Square
        } else {
            Icon::Play
        };
        for (button, icon) in [
            (TopBarButton::TogglePreview, preview_icon),
            (TopBarButton::ReplayMotion, Icon::RefreshCw),
            (TopBarButton::ToggleTheme, theme_icon),
            (TopBarButton::OpenAssetCenter, Icon::Palette),
            (TopBarButton::OpenExportMenu, Icon::Download),
            (TopBarButton::ToggleFullscreen, Icon::Maximize),
            (TopBarButton::ToggleLocale, Icon::Globe),
        ] {
            if let Some(button_rect) =
                self.button_rect_with_measure(rect, button, estimated_text_width)
            {
                let motion = match button {
                    TopBarButton::OpenAssetCenter => Some(ChromeHover::Assets),
                    TopBarButton::TogglePreview => Some(ChromeHover::Play),
                    _ => None,
                };
                if let Some(motion) = motion {
                    let amount = self.chrome_motion.hover(motion);
                    crate::widgets::button::paint_hover_amount(
                        cx.backend,
                        &self.theme,
                        button_rect,
                        6.0,
                        amount,
                        self.is_pressed(button),
                    );
                    draw_icon(
                        cx.backend,
                        icon,
                        button_rect.origin + (button_rect.size - Point2D::splat(ICON_SIZE)) * 0.5,
                        ICON_SIZE,
                        crate::widgets::button::hover_foreground(&self.theme, amount),
                        1.4,
                    );
                } else {
                    paint_icon_button(
                        cx,
                        &self.theme,
                        button_rect.origin.x + (button_rect.size.x - ICON_BUTTON) * 0.5,
                        center_y,
                        icon,
                        self.is_hovered(button),
                        self.is_pressed(button),
                    );
                }
                if button == TopBarButton::TogglePreview
                    && self.chrome_motion.keyboard_focus == Some(ChromeControl::Play)
                {
                    crate::workspace_accessibility::paint_focus(
                        cx.backend,
                        button_rect,
                        6.0,
                        &self.theme,
                    );
                }
            }
        }
        let mut rx = self.globe_rect(rect).origin.x;
        if self.account_button_visible {
            rx = self.account_button_rect(rect).origin.x;
            paint_account_button(
                cx,
                &self.theme,
                &self.account,
                rx,
                center_y,
                self.is_hovered(TopBarButton::OpenAccount),
                self.is_pressed(TopBarButton::OpenAccount),
            );
        }
        if self.collab.visible {
            let collab_rect = self.collaboration_chip_rect_estimated(rect);
            paint_collaboration_chip(
                cx,
                &self.theme,
                &self.collab,
                collab_rect,
                self.is_hovered(TopBarButton::OpenCollaboration),
                self.is_pressed(TopBarButton::OpenCollaboration),
            );
            rx = collab_rect.origin.x;
        }
        // `rx` now points at the LEFT edge of the chip's anchor —
        // the chip anchors immediately to its left (small gap).

        // Agent chip — two states:
        //   - empty (agent_count == 0): LayoutGrid icon + an
        //     "Agents and MCP" label. Affordance for "set up agents/MCP".
        //   - active (≥ 1): one brand icon per connected provider +
        //     a green dot + "N agent" text.
        // Anchored just left of the globe icon button (+small gap).
        let status_text = self.chip_status_text();
        let show_dot = status_text.is_some();
        let chip_text: &str = status_text.as_deref().unwrap_or(self.label_agents_and_mcp);
        let icons_span = self.agent_icons_span();
        let text_w = text_metrics::measure_chrome(cx.backend, chip_text, 11.0);
        let chip_rect = self.agent_chip_rect(rect, text_w);
        // Hover wash behind the whole chip (TS `hover:bg-accent`).
        let _ = crate::widgets::button::paint_ghost_button_feedback(
            cx.backend,
            &self.theme,
            chip_rect,
            self.is_hovered(TopBarButton::OpenAgentSettings),
            self.is_pressed(TopBarButton::OpenAgentSettings),
        );
        // Leading icons (no border ring — TS empty-state chip has no
        // outline). The empty state shows the single LayoutGrid
        // set-up affordance; the active chip stacks one brand logo
        // per connected provider so the user sees *which* agents
        // are on.
        let icons_y = glyph_top(center_y, ICON_SIZE);
        if self.agent_count == 0 {
            draw_icon(
                cx.backend,
                Icon::LayoutGrid,
                Point2D::new(chip_rect.origin.x + 8.0, icons_y),
                ICON_SIZE,
                self.theme.muted_foreground,
                1.4,
            );
        } else {
            // Stacked brand chips — one rounded `bg-foreground/10` square per
            // connected provider, overlapped with a card-coloured ring so each
            // stays distinct (TS `top-bar.tsx`: `-space-x-1.5 ring-1 ring-card`).
            let chip_top = center_y - AGENT_ICON_CHIP / 2.0;
            let step = AGENT_ICON_CHIP - AGENT_ICON_OVERLAP;
            let logo_inset = (AGENT_ICON_CHIP - AGENT_ICON_LOGO) / 2.0;
            let mut ix = chip_rect.origin.x + 8.0;
            for (i, provider) in op_editor_core::AgentProvider::ALL.iter().enumerate() {
                if !self.connected[i] {
                    continue;
                }
                let chip_box = Rect {
                    origin: Point2D::new(ix, chip_top),
                    size: Point2D::new(AGENT_ICON_CHIP, AGENT_ICON_CHIP),
                };
                cx.backend.fill_round_rect(
                    chip_box,
                    5.0,
                    Color {
                        a: 0.1,
                        ..self.theme.foreground
                    },
                );
                cx.backend
                    .stroke_round_rect(chip_box, 5.0, self.theme.card, 1.0);
                crate::widgets::ai_chat_model_picker::paint_provider_logo(
                    cx,
                    *provider,
                    Point2D::new(ix + logo_inset, center_y - AGENT_ICON_LOGO / 2.0),
                    AGENT_ICON_LOGO,
                    self.theme.foreground,
                );
                ix += step;
            }
        }
        let mut text_x = chip_rect.origin.x + 8.0 + icons_span;
        if show_dot {
            // emerald-500 (#10b981) — matches the TS status dot.
            let dot_color = Color {
                r: 0.063,
                g: 0.725,
                b: 0.506,
                a: 1.0,
            };
            cx.backend.fill_round_rect(
                Rect {
                    origin: Point2D::new(text_x, chip_rect.origin.y + chip_rect.size.y / 2.0 - 3.0),
                    size: Point2D::new(6.0, 6.0),
                },
                3.0,
                dot_color,
            );
            text_x += 6.0 + 6.0;
        }
        let chip_label = TextLayout::single_run(
            chip_text,
            "system-ui",
            11.0,
            (self.theme.muted_foreground).to_jian(),
            Point2D::new(0.0, 0.0),
        );
        // 11 px text centred on the bar's center line (ascent ≈ 8 px).
        cx.backend
            .draw_text(&chip_label, Point2D::new(text_x, center_y + 4.0));

        // Divider between the agent chip and the avatar button — groups
        // the status chip apart from the account/locale/theme/fullscreen
        // controls.
        paint_divider(cx, &self.theme, rx - DIVIDER_GAP - DIVIDER_W, center_y);
    }
}

fn paint_collaboration_chip(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    model: &crate::widgets::collab_ui::CollabTopBarModel,
    rect: Rect,
    hovered: bool,
    pressed: bool,
) {
    let foreground = crate::widgets::button::paint_ghost_button_feedback(
        cx.backend, theme, rect, hovered, pressed,
    );
    let tone = match model.tone {
        crate::widgets::collab_ui::CollabTopBarTone::Neutral => theme.muted_foreground,
        crate::widgets::collab_ui::CollabTopBarTone::Progress => theme.primary,
        crate::widgets::collab_ui::CollabTopBarTone::Connected => Color {
            r: 0.063,
            g: 0.725,
            b: 0.506,
            a: 1.0,
        },
        crate::widgets::collab_ui::CollabTopBarTone::Warning => Color {
            r: 0.961,
            g: 0.62,
            b: 0.043,
            a: 1.0,
        },
        crate::widgets::collab_ui::CollabTopBarTone::ReadOnly => theme.muted_foreground,
        crate::widgets::collab_ui::CollabTopBarTone::Ended => Color {
            r: 0.937,
            g: 0.267,
            b: 0.267,
            a: 1.0,
        },
    };
    let center_y = rect.origin.y + rect.size.y / 2.0;
    let mut x = rect.origin.x + 9.0;
    if model.avatars.is_empty() {
        draw_icon(
            cx.backend,
            Icon::Users,
            Point2D::new(x, center_y - ICON_SIZE / 2.0),
            ICON_SIZE,
            tone,
            1.4,
        );
        x += ICON_SIZE + 6.0;
    } else {
        for avatar in &model.avatars {
            let chip = Rect::xywh(
                x,
                center_y - COLLAB_AVATAR_CHIP / 2.0,
                COLLAB_AVATAR_CHIP,
                COLLAB_AVATAR_CHIP,
            );
            crate::widgets::collab_avatar_paint::paint_collab_avatar(
                cx,
                avatar,
                chip,
                8.0,
                chip.origin.y + 12.0,
            );
            cx.backend
                .stroke_round_rect(chip, COLLAB_AVATAR_CHIP / 2.0, theme.card, 1.0);
            x += COLLAB_AVATAR_CHIP - COLLAB_AVATAR_OVERLAP;
        }
        x += COLLAB_AVATAR_OVERLAP;
        if model.participant_overflow > 0 {
            let overflow = format!("+{}", model.participant_overflow);
            let overflow_layout = TextLayout::single_run(
                &overflow,
                "system-ui",
                9.0,
                theme.muted_foreground.to_jian(),
                Point2D::ZERO,
            );
            cx.backend
                .draw_text(&overflow_layout, Point2D::new(x, center_y + 3.0));
            x += text_metrics::measure_chrome(cx.backend, &overflow, 9.0) + 4.0;
        }
        x += 6.0;
    }

    cx.backend
        .fill_round_rect(Rect::xywh(x, center_y - 3.0, 6.0, 6.0), 3.0, tone);
    x += 10.0;
    cx.backend.save();
    cx.backend.clip_rect(rect);
    // The pill's width comes from `estimated_text_width` (a 0.68-em ASCII
    // guess made before a painter exists, so hit-test and paint agree on one
    // rect). That guess is narrower than the `system-ui` face this label is
    // drawn in, so the clip above would shear the last glyph. Fit the label
    // to what the pill actually leaves for it and let it ellipsize instead.
    let label_max_w = (rect.origin.x + rect.size.x - 9.0 - x).max(0.0);
    let label_text = text_metrics::fit_chrome(cx.backend, &model.label, label_max_w, 11.0);
    let label = TextLayout::single_run(
        &label_text,
        "system-ui",
        11.0,
        foreground.to_jian(),
        Point2D::ZERO,
    );
    cx.backend
        .draw_text(&label, Point2D::new(x, center_y + 4.0));
    cx.backend.restore();
}

/// User-avatar button: a generic outline glyph when signed out, or a
/// profile image with an initial-letter fallback when signed in. Shares the
/// same hover/press ghost background as its icon-button siblings (Sun /
/// Globe / Maximize) so it reads consistently in the chrome row.
pub(crate) fn paint_account_button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    account: &op_editor_core::AccountState,
    x: f32,
    center_y: f32,
    hovered: bool,
    pressed: bool,
) {
    let button_rect = Rect {
        origin: Point2D::new(x, center_y - ICON_BUTTON / 2.0),
        size: Point2D::new(ICON_BUTTON, ICON_BUTTON),
    };
    let color = paint_hover_bg(cx, theme, button_rect, hovered, pressed);
    match account {
        op_editor_core::AccountState::Anonymous => {
            draw_icon(
                cx.backend,
                Icon::User,
                Point2D::new(
                    x + (ICON_BUTTON - ICON_SIZE) / 2.0,
                    glyph_top(center_y, ICON_SIZE),
                ),
                ICON_SIZE,
                color,
                1.4,
            );
        }
        op_editor_core::AccountState::SignedIn { .. } => {
            const AVATAR: f32 = 20.0;
            let avatar_rect = Rect {
                origin: Point2D::new(x + (ICON_BUTTON - AVATAR) / 2.0, center_y - AVATAR / 2.0),
                size: Point2D::new(AVATAR, AVATAR),
            };
            cx.backend.fill_oval(avatar_rect, theme.primary);
            let letter = account.initial().to_string();
            let letter_w = text_metrics::measure_chrome(cx.backend, &letter, 11.0);
            let label = TextLayout::single_run(
                &letter,
                "system-ui",
                11.0,
                (theme.primary_foreground).to_jian(),
                Point2D::new(0.0, 0.0),
            );
            cx.backend.draw_text(
                &label,
                Point2D::new(
                    avatar_rect.origin.x + (AVATAR - letter_w) / 2.0,
                    center_y + 4.0,
                ),
            );
            crate::widgets::account_avatar_paint::paint_account_avatar_image(
                cx,
                account,
                avatar_rect,
            );
        }
    }
}

/// An icon button with hover/pressed background + foreground glyph.
/// (Lives here, next to its only caller `paint_chrome`, to keep
/// `top_bar.rs` under the 800-line cap.)
pub(super) fn paint_icon_button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    x: f32,
    center_y: f32,
    icon: Icon,
    hovered: bool,
    pressed: bool,
) {
    let button_rect = Rect {
        origin: Point2D::new(x, center_y - ICON_BUTTON / 2.0),
        size: Point2D::new(ICON_BUTTON, ICON_BUTTON),
    };
    jian_widgets::components::icon_button::IconButton {
        icon_paths: icon.paths(),
        hovered,
        pressed,
        active: false,
        enabled: true,
        icon_size: ICON_SIZE,
        stroke_width: 1.4,
    }
    .paint(
        cx.backend,
        button_rect,
        &crate::widgets::button::tokens_from_theme(theme),
    );
}
