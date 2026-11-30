//! Paint the same floating bounds and actions used by TopBar hit testing.

use super::{
    editor_workspace::{capsule_colors, paint_capsule},
    top_bar_geometry::COMMAND_BUTTONS,
    top_bar_title::{FILE_LABEL_SIZE, FILE_STATUS_SIZE},
};
use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, draw_import_icon, Icon};
use crate::widgets::text_metrics;
use crate::widgets::top_bar::*;
use crate::widgets::top_bar_window_control::paint_window_control_dots;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, TextLayout};
#[cfg(not(target_arch = "wasm32"))]
use op_editor_core::editor_ui_state::document_tabs::DocumentTabId;
use op_editor_core::editor_ui_state::editor_chrome_motion::{ChromeControl, ChromeHover};
use op_editor_core::{ThemeMode, TopBarButton as B};

const GIFT_PATH: &str = "M4 11h16v10H4z M3 7h18v4H3z M12 7v14 M12 7H7.5a2.5 2.5 0 1 1 2.5-2.5L12 7z M12 7h4.5A2.5 2.5 0 1 0 14 4.5L12 7z";

impl TopBar {
    pub(super) fn paint_chrome(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let bars = self.workspace_bars(rect);
        let (surface, line) = capsule_colors(&self.theme);
        let tab = match self.theme_mode {
            ThemeMode::Dark => Color::rgb_u8(42, 42, 46),
            ThemeMode::Light => self.theme.row_selected,
        };
        for panel in [bars.identity, bars.files, bars.commands] {
            paint_capsule(cx.backend, panel, surface, line);
        }
        // macOS draws its real traffic lights over this surface. Only the
        // borderless Windows/Linux hosts paint their functioning replacements.
        if self.show_traffic_controls && !cfg!(target_os = "macos") {
            paint_window_control_dots(cx, rect, self.traffic_hover);
        }
        if let Some(sidebar) = self.button_rect(rect, B::ToggleSidebar) {
            self.paint_action(cx, sidebar, B::ToggleSidebar, Icon::PanelLeft);
        }
        if let Some(identity) = self.button_rect(rect, B::ToggleFileMenu) {
            self.paint_identity(cx, identity);
        }
        if let Some(home) = self.button_rect(rect, B::Home) {
            let ink = self.button_ink(cx, home, B::Home);
            let icon = Rect::xywh(home.origin.x, home.origin.y, ICON_BUTTON, home.size.y);
            draw_icon(
                cx.backend,
                Icon::Home,
                icon_origin(icon, ICON_SIZE),
                ICON_SIZE,
                ink,
                1.4,
            );
            let width = (home.size.x - ICON_BUTTON - 2.0).max(0.0);
            let label = text_metrics::fit_chrome(cx.backend, self.label_home, width, 12.0);
            paint_label(cx, home, &label, home.origin.x + ICON_BUTTON, 12.0, ink);
            let divider = self.title_divider_rect(rect);
            if bars.files.contains(divider.origin + divider.size / 2.0) {
                cx.backend.fill_rect(divider, line);
            }
        }
        if let Some(import) = self.button_rect(rect, B::OpenImportMenu) {
            let ink = self.button_ink(cx, import, B::OpenImportMenu);
            draw_import_icon(cx.backend, icon_origin(import, ICON_SIZE), ICON_SIZE, ink);
        }
        if self.file_controls_visible() {
            self.paint_file_strip(cx, rect, tab);
        }

        for button in COMMAND_BUTTONS {
            let Some(bounds) = self.button_rect_with_measure(rect, button, |text, size| {
                text_metrics::measure_chrome(cx.backend, text, size)
            }) else {
                continue;
            };
            self.paint_command_action(cx, button, bounds, line);
        }
    }

    fn paint_identity(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let ink = self.button_ink(cx, rect, B::ToggleFileMenu);
        let mark = Rect::xywh(rect.origin.x + 2.0, rect.origin.y + 5.0, 18.0, 18.0);
        cx.backend.save();
        cx.backend.clip_rect(rect);
        if !super::login_modal::paint_brand_logo_png(cx.backend, mark) {
            draw_icon(
                cx.backend,
                Icon::Pencil,
                icon_origin(mark, ICON_SIZE),
                ICON_SIZE,
                ink,
                1.4,
            );
        }
        let x = mark.origin.x + mark.size.x + 3.0;
        let width = (rect.origin.x + rect.size.x - x - 2.0).max(0.0);
        let natural = text_metrics::measure_chrome(cx.backend, crate::PRODUCT_NAME, 11.5);
        let size = (11.5 * (width - 0.5) / natural.max(1.0)).clamp(9.5, 11.5);
        let name = text_metrics::fit_chrome(cx.backend, crate::PRODUCT_NAME, width, size);
        paint_label(cx, rect, &name, x, size, self.theme.foreground);
        cx.backend.restore();
    }

    fn paint_file_strip(&self, cx: &mut PaintCx<'_>, rect: Rect, tab: Color) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(documents) = self.document_tabs_layout(rect) {
            self.paint_document_tabs(cx, &documents, tab);
            self.paint_file_actions(cx, documents.new_file, documents.git);
            return;
        }
        let title = self.title_layout(rect, |text, size| {
            cx.backend.measure_text_family(text, size, "system-ui")
        });
        if title.slot.size.x <= 0.0 {
            return;
        }
        if let Some(file) = title.file_rect {
            cx.backend.fill_round_rect(file, 7.0, tab);
            cx.backend.save();
            cx.backend.clip_rect(file);
            let baseline = jian_widgets::centered_text_baseline_y(file, FILE_LABEL_SIZE);
            paint_label_at(
                cx,
                &title.file_name,
                title.file_x,
                baseline,
                FILE_LABEL_SIZE,
                self.file_title_ink(),
            );
            if let Some(x) = title.edited_x {
                let label = text_metrics::fit_chrome(
                    cx.backend,
                    self.label_edited,
                    title.edited_width,
                    FILE_STATUS_SIZE,
                );
                paint_label_at(
                    cx,
                    &label,
                    x,
                    baseline,
                    FILE_STATUS_SIZE,
                    self.file_status_ink(),
                );
            }
            cx.backend.restore();
        }
        self.paint_file_actions(cx, title.new_file_rect, title.git_rect);
    }

    fn paint_file_actions(&self, cx: &mut PaintCx<'_>, new_file: Option<Rect>, git: Option<Rect>) {
        if let Some(new_file) = new_file {
            self.paint_action(cx, new_file, B::NewFile, Icon::Plus);
        }
        if let Some(git) = git {
            let ink = self.button_ink(cx, git, B::ToggleGitPanel);
            let icon_x = Self::git_icon_left(git);
            let center_y = git.origin.y + git.size.y / 2.0;
            draw_icon(
                cx.backend,
                Icon::GitBranch,
                Point2D::new(icon_x, glyph_top(center_y, ICON_SIZE)),
                ICON_SIZE,
                ink,
                1.4,
            );
            if let Some(branch) = self.git_branch.as_deref() {
                let text = text_metrics::fit_chrome(
                    cx.backend,
                    branch,
                    (git.size.x - ICON_BUTTON - 6.0).max(0.0),
                    11.0,
                );
                paint_label(cx, git, &text, icon_x + ICON_SIZE + 6.0, 11.0, ink);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn paint_document_tabs(
        &self,
        cx: &mut PaintCx<'_>,
        layout: &super::top_bar_document_tabs::DocumentTabsLayout<'_>,
        active_fill: Color,
    ) {
        use super::top_bar_document_tabs::GAP;

        let drag = self.document_tab_drag.and_then(|drag| {
            let from = layout
                .tabs
                .iter()
                .position(|tab| tab.document.id == drag.id)?;
            Some((drag, from, layout.tabs[from].bounds.size.x + GAP))
        });
        cx.backend.save();
        cx.backend.clip_rect(layout.viewport);
        for (index, tab) in layout.tabs.iter().enumerate() {
            let shift = if let Some((drag, from, width)) = drag {
                if index == from {
                    continue; // Paint the floating tab above its neighbors.
                } else if from < index && index <= drag.target_index {
                    -width
                } else if drag.target_index <= index && index < from {
                    width
                } else {
                    0.0
                }
            } else {
                if let Some(prev) = index.checked_sub(1).map(|i| &layout.tabs[i]) {
                    if !tab.active
                        && !prev.active
                        && !self.document_tab_hovered(tab.document.id)
                        && !self.document_tab_hovered(prev.document.id)
                    {
                        cx.backend.fill_rect(
                            Rect::xywh(
                                tab.bounds.origin.x - 1.5,
                                tab.bounds.origin.y + 6.0,
                                1.0,
                                16.0,
                            ),
                            self.theme.border,
                        );
                    }
                }
                0.0
            };
            self.paint_document_tab(cx, tab, layout.viewport, shift, active_fill, false);
        }
        if let Some((drag, from, _)) = drag {
            self.paint_document_tab(
                cx,
                &layout.tabs[from],
                layout.viewport,
                drag.delta_x,
                active_fill,
                true,
            );
        }
        cx.backend.restore();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn document_tab_hovered(&self, id: DocumentTabId) -> bool {
        [B::ActivateDocumentTab(id), B::CloseDocumentTab(id)]
            .into_iter()
            .any(|button| self.is_hovered(button) || self.is_pressed(button))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn paint_document_tab(
        &self,
        cx: &mut PaintCx<'_>,
        tab: &super::top_bar_document_tabs::PlacedDocumentTab<'_>,
        viewport: Rect,
        shift: f32,
        active_fill: Color,
        floating: bool,
    ) {
        use super::top_bar_document_tabs::caption;
        let left = tab.bounds.origin.x + shift;
        if left + tab.bounds.size.x <= viewport.origin.x
            || left >= viewport.origin.x + viewport.size.x
        {
            return;
        }
        cx.backend.save();
        if shift != 0.0 {
            cx.backend.translate(Point2D::new(shift, 0.0));
        }
        let id = tab.document.id;
        let body = B::ActivateDocumentTab(id);
        let close = B::CloseDocumentTab(id);
        let focused = self
            .chrome_motion
            .keyboard_focus
            .and_then(|focus| match focus {
                ChromeControl::TopBar(focused) if focused == body || focused == close => {
                    Some(focused)
                }
                _ => None,
            });
        let hovered = self.document_tab_hovered(id);
        if tab.active || floating {
            cx.backend.fill_round_rect(tab.bounds, 14.0, active_fill);
        } else if hovered {
            cx.backend
                .fill_round_rect(tab.bounds, 14.0, self.theme.button_hover);
        }
        let ink = if tab.active || hovered {
            self.file_title_ink()
        } else {
            self.file_status_ink()
        };
        let mark = Rect::xywh(
            tab.bounds.origin.x + 2.0,
            tab.bounds.origin.y,
            24.0,
            tab.bounds.size.y,
        );
        draw_icon(
            cx.backend,
            Icon::FileText,
            icon_origin(mark, 13.0),
            13.0,
            ink,
            1.35,
        );
        let label = caption(&tab.document.title, tab.title.size.x, |text| {
            text_metrics::measure_chrome(cx.backend, text, FILE_LABEL_SIZE)
        });
        cx.backend.save();
        cx.backend.clip_rect(tab.title);
        paint_label(
            cx,
            tab.title,
            &label,
            tab.title.origin.x,
            FILE_LABEL_SIZE,
            ink,
        );
        cx.backend.restore();
        let close_bounds = tab.close_icon_bounds;
        if (hovered || focused.is_some()) && !floating {
            let ink = self.button_ink(cx, close_bounds, close);
            draw_icon(
                cx.backend,
                Icon::Close,
                icon_origin(close_bounds, 12.0),
                12.0,
                ink,
                1.4,
            );
        } else if tab.document.edited {
            let center = close_bounds.origin + close_bounds.size * 0.5;
            cx.backend.fill_round_rect(
                Rect::xywh(center.x - 2.0, center.y - 2.0, 4.0, 4.0),
                2.0,
                self.theme.primary,
            );
        }
        if let Some(focus) = focused {
            crate::workspace_accessibility::paint_focus(
                cx.backend,
                if focus == close {
                    close_bounds
                } else {
                    tab.bounds
                },
                14.0,
                &self.theme,
            );
        }
        cx.backend.restore();
    }

    fn paint_command_action(&self, cx: &mut PaintCx<'_>, button: B, rect: Rect, line: Color) {
        let icon = match button {
            B::TogglePreview if self.preview_active => Icon::Square,
            B::TogglePreview => Icon::Play,
            B::ReplayMotion => Icon::RefreshCw,
            B::ToggleTheme if self.theme_mode == ThemeMode::Light => Icon::Moon,
            B::ToggleTheme => Icon::Sun,
            B::OpenExportMenu => Icon::Download,
            B::ToggleFullscreen => Icon::Maximize,
            B::ToggleLocale => Icon::Type,
            B::BrowserSidebar => Icon::Globe,
            B::OpenAccount => {
                paint_account_in_rect(
                    cx,
                    &self.theme,
                    &self.account,
                    rect,
                    self.is_hovered(button),
                    self.is_pressed(button),
                );
                return;
            }
            B::OpenCollaboration if rect.size.x > ICON_BUTTON => {
                paint_collaboration_chip(
                    cx,
                    &self.theme,
                    &self.collab,
                    rect,
                    self.is_hovered(button),
                    self.is_pressed(button),
                );
                return;
            }
            B::OpenCollaboration => Icon::Users,
            B::OpenAgentSettings if rect.size.x > ICON_BUTTON => {
                self.paint_agent_chip(cx, rect);
                return;
            }
            B::OpenAgentSettings => Icon::Settings,
            B::OpenAssetCenter => {
                let center_y = rect.origin.y + rect.size.y / 2.0;
                cx.backend.fill_rect(
                    Rect::xywh(rect.origin.x - 3.0, center_y - 8.0, 1.0, 16.0),
                    line,
                );
                let amount = self.chrome_motion.hover(ChromeHover::Assets);
                crate::widgets::button::paint_hover_amount(
                    cx.backend,
                    &self.theme,
                    rect,
                    6.0,
                    amount,
                    self.is_pressed(button),
                );
                cx.backend.stroke_svg_path(
                    GIFT_PATH,
                    icon_origin(rect, ICON_SIZE),
                    ICON_SIZE,
                    crate::widgets::button::hover_foreground(&self.theme, amount),
                    1.4,
                );
                return;
            }
            _ => return,
        };
        if button == B::TogglePreview {
            let amount = self.chrome_motion.hover(ChromeHover::Play);
            crate::widgets::button::paint_hover_amount(
                cx.backend,
                &self.theme,
                rect,
                6.0,
                amount,
                self.is_pressed(button),
            );
            draw_icon(
                cx.backend,
                icon,
                icon_origin(rect, ICON_SIZE),
                ICON_SIZE,
                crate::widgets::button::hover_foreground(&self.theme, amount),
                1.4,
            );
            if self.chrome_motion.keyboard_focus == Some(ChromeControl::Play) {
                crate::workspace_accessibility::paint_focus(cx.backend, rect, 6.0, &self.theme);
            }
        } else if button == B::BrowserSidebar && !self.browser_enabled {
            draw_icon(
                cx.backend,
                icon,
                icon_origin(rect, ICON_SIZE),
                ICON_SIZE,
                self.theme.muted_foreground.with_alpha(0.4),
                1.4,
            );
        } else {
            self.paint_action(cx, rect, button, icon);
        }
    }

    fn button_ink(&self, cx: &mut PaintCx<'_>, rect: Rect, button: B) -> Color {
        paint_hover_bg(
            cx,
            &self.theme,
            rect,
            self.is_hovered(button),
            self.is_pressed(button),
        )
    }

    fn paint_action(&self, cx: &mut PaintCx<'_>, rect: Rect, button: B, icon: Icon) {
        let ink = self.button_ink(cx, rect, button);
        draw_icon(
            cx.backend,
            icon,
            icon_origin(rect, ICON_SIZE),
            ICON_SIZE,
            ink,
            1.4,
        );
        if self.chrome_motion.keyboard_focus == Some(ChromeControl::TopBar(button)) {
            crate::workspace_accessibility::paint_focus(cx.backend, rect, 6.0, &self.theme);
        }
    }

    fn paint_agent_chip(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        self.button_ink(cx, rect, B::OpenAgentSettings);
        let center_y = rect.origin.y + rect.size.y / 2.0;
        let mut x = rect.origin.x + 8.0;
        if self.agent_count == 0 {
            draw_icon(
                cx.backend,
                Icon::LayoutGrid,
                Point2D::new(x, glyph_top(center_y, ICON_SIZE)),
                ICON_SIZE,
                self.theme.muted_foreground,
                1.4,
            );
        } else {
            for (i, provider) in op_editor_core::AgentProvider::ALL.iter().enumerate() {
                if !self.connected[i] {
                    continue;
                }
                let icon = Rect::xywh(
                    x,
                    center_y - AGENT_ICON_CHIP / 2.0,
                    AGENT_ICON_CHIP,
                    AGENT_ICON_CHIP,
                );
                cx.backend
                    .fill_round_rect(icon, 5.0, self.theme.foreground.with_alpha(0.1));
                cx.backend
                    .stroke_round_rect(icon, 5.0, self.theme.card, 1.0);
                crate::widgets::ai_chat_model_picker::paint_provider_logo(
                    cx,
                    *provider,
                    icon_origin(icon, AGENT_ICON_LOGO),
                    AGENT_ICON_LOGO,
                    self.theme.foreground,
                );
                x += AGENT_ICON_CHIP - AGENT_ICON_OVERLAP;
            }
        }
        let mut x = rect.origin.x + 8.0 + self.agent_icons_span();
        if self.chip_status_text().is_some() {
            cx.backend.fill_oval(
                Rect::xywh(x, center_y - 3.0, 6.0, 6.0),
                self.theme.status_success,
            );
            x += 12.0;
        }
        let text = text_metrics::fit_chrome(
            cx.backend,
            &self.chip_text(),
            (rect.origin.x + rect.size.x - 8.0 - x).max(0.0),
            11.0,
        );
        paint_label(cx, rect, &text, x, 11.0, self.theme.muted_foreground);
    }
}

fn icon_origin(rect: Rect, size: f32) -> Point2D {
    rect.origin + (rect.size - Point2D::splat(size)) * 0.5
}

fn paint_label(cx: &mut PaintCx<'_>, rect: Rect, text: &str, x: f32, size: f32, ink: Color) {
    paint_label_at(
        cx,
        text,
        x,
        jian_widgets::centered_text_baseline_y(rect, size),
        size,
        ink,
    );
}

fn paint_label_at(cx: &mut PaintCx<'_>, text: &str, x: f32, baseline: f32, size: f32, ink: Color) {
    if !text.is_empty() {
        let run = TextLayout::single_run(text, "system-ui", size, ink.to_jian(), Point2D::ZERO);
        cx.backend.draw_text(&run, Point2D::new(x, baseline));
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
    paint_account_in_rect(
        cx,
        theme,
        account,
        Rect::xywh(x, center_y - ICON_BUTTON / 2.0, ICON_BUTTON, ICON_BUTTON),
        hovered,
        pressed,
    );
}

fn paint_account_in_rect(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    account: &op_editor_core::AccountState,
    button_rect: Rect,
    hovered: bool,
    pressed: bool,
) {
    let center_y = button_rect.origin.y + button_rect.size.y / 2.0;
    let center_x = button_rect.origin.x + button_rect.size.x / 2.0;
    let color = paint_hover_bg(cx, theme, button_rect, hovered, pressed);
    match account {
        op_editor_core::AccountState::Anonymous => {
            draw_icon(
                cx.backend,
                Icon::User,
                Point2D::new(center_x - ICON_SIZE / 2.0, glyph_top(center_y, ICON_SIZE)),
                ICON_SIZE,
                color,
                1.4,
            );
        }
        op_editor_core::AccountState::SignedIn { .. } => {
            let avatar = button_rect.size.x.min(20.0);
            let avatar_rect = Rect {
                origin: Point2D::new(center_x - avatar / 2.0, center_y - avatar / 2.0),
                size: Point2D::new(avatar, avatar),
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
                    avatar_rect.origin.x + (avatar - letter_w) / 2.0,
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
