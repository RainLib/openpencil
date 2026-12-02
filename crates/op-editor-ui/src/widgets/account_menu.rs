//! Account dropdown shared by the workspace, Home and web account surfaces.

use crate::theme::Theme;
use crate::widgets::editor_state_ext::{theme_for, translate};
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::{menu_paint, text_metrics, top_bar_commands, top_bar_tooltip};
use crate::widgets::{LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Color, Point2D, Rect, TextLayout};
use op_editor_core::{
    AccountMenuRow as Row, AccountState, EditorState, EditorUiState, TopBarButton,
};

pub const MENU_WIDTH: f32 = 220.0;
const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 5.0;
const HEADER_HEIGHT: f32 = 52.0;
const DIVIDER_GAP: f32 = 4.0;
const ICON_SIZE: f32 = 15.0;

#[cfg(not(target_arch = "wasm32"))]
#[path = "account_menu_accessibility.rs"]
pub mod accessibility;

pub struct AccountMenu<'a> {
    pub id: WidgetId,
    pub theme: Theme,
    ui: &'a EditorUiState,
    workspace: bool,
    collaboration: bool,
}

impl<'a> AccountMenu<'a> {
    /// The workspace menu is also the desktop utility entry for guests and
    /// offline builds. Other hosts retain the signed-in profile menu.
    pub fn for_editor(state: &'a EditorState) -> Option<Self> {
        let ui = &state.editor_ui;
        if top_bar_commands::desktop_style(ui) {
            return Some(Self::new(
                ui,
                true,
                top_bar_commands::collaboration_visible(state),
            ));
        }
        Self::for_editor_ui(ui)
    }

    pub fn for_editor_ui(ui: &'a EditorUiState) -> Option<Self> {
        ui.account
            .is_signed_in()
            .then(|| Self::new(ui, false, false))
    }

    fn new(ui: &'a EditorUiState, workspace: bool, collaboration: bool) -> Self {
        Self {
            id: WidgetId::new(5600),
            theme: theme_for(ui),
            ui,
            workspace,
            collaboration,
        }
    }

    pub fn is_open(ui: &EditorUiState) -> bool {
        ui.account_menu_open
            && (top_bar_commands::desktop_style(ui)
                || (ui.account_ui_available && ui.account.is_signed_in()))
    }

    fn signed_in(&self) -> bool {
        self.ui.account_ui_available && self.ui.account.is_signed_in()
    }

    pub fn rows(&self) -> impl Iterator<Item = Row> + '_ {
        Row::ALL.into_iter().filter(|row| match row {
            Row::SignIn => self.workspace && self.ui.account_ui_available && !self.signed_in(),
            Row::Account => self.workspace && self.signed_in(),
            Row::Settings => true,
            Row::Fonts | Row::Export | Row::Theme | Row::Language => self.workspace,
            Row::Collaboration => self.collaboration,
            Row::Fullscreen => {
                self.workspace && (!cfg!(target_os = "macos") || self.ui.window_fullscreen)
            }
            Row::McpToken => cfg!(target_arch = "wasm32") && self.ui.account_mcp_tokens_entry,
            Row::SignOut => !self.workspace || self.signed_in(),
        })
    }

    fn profile(&self) -> Option<(&str, &str)> {
        match &self.ui.account {
            AccountState::SignedIn {
                display_name,
                username,
            } if !self.workspace || self.signed_in() => Some((display_name, username)),
            _ => None,
        }
    }

    fn row_height(&self) -> f32 {
        if self.workspace {
            30.0
        } else {
            34.0
        }
    }

    fn rows_top(&self) -> f32 {
        if self.profile().is_some() {
            HEADER_HEIGHT + 2.0 * DIVIDER_GAP + 1.0
        } else {
            PAD_Y
        }
    }

    fn height(&self) -> f32 {
        self.rows_top() + self.row_height() * self.rows().count() as f32 + PAD_Y
    }

    /// Right-aligned to the account trigger; the caller clamps to the viewport.
    pub fn rect_at(&self, anchor: Rect) -> Rect {
        Rect::xywh(
            anchor.origin.x + anchor.size.x - MENU_WIDTH,
            anchor.origin.y + anchor.size.y + 6.0,
            MENU_WIDTH,
            self.height(),
        )
    }

    pub fn placed_rows(&self, panel: Rect) -> impl Iterator<Item = (Row, Rect)> + '_ {
        let row_height = self.row_height();
        let top = panel.origin.y + self.rows_top();
        self.rows().enumerate().map(move |(index, row)| {
            let y = top + index as f32 * row_height;
            (row, Rect::xywh(panel.origin.x, y, panel.size.x, row_height))
        })
    }

    pub fn row_at(&self, panel: Rect, point: Point2D) -> Option<Row> {
        if !panel.contains(point) {
            return None;
        }
        self.placed_rows(panel).find_map(|(row, rect)| {
            (rect.contains(point) && point.y < rect.origin.y + rect.size.y).then_some(row)
        })
    }

    pub fn hit_test(&self, panel: Rect, point: Point2D) -> Option<Row> {
        self.row_at(panel, point)
    }

    fn label(&self, row: Row) -> &'static str {
        let key = match row {
            Row::SignIn => "settings.account.signIn",
            Row::Account => "settings.tab.account",
            Row::Settings if self.workspace => "settings.title",
            Row::Settings => "account.settings",
            Row::Fonts => "settings.tab.fonts",
            Row::Export => "export.title",
            Row::Language => "tooltip.topbar.language",
            Row::Collaboration => "tooltip.topbar.collaboration",
            Row::McpToken => "account.mcpToken",
            Row::SignOut => "account.signOut",
            Row::Theme => {
                return top_bar_tooltip::tooltip_for(self.ui, TopBarButton::ToggleTheme).label
            }
            Row::Fullscreen => {
                return top_bar_tooltip::tooltip_for(self.ui, TopBarButton::ToggleFullscreen).label;
            }
        };
        translate(self.ui, key)
    }

    fn icon(&self, row: Row) -> Icon {
        match row {
            Row::SignIn | Row::Account => Icon::User,
            Row::Settings => Icon::Settings,
            Row::Fonts => Icon::Type,
            Row::Language => Icon::Globe,
            Row::Export => Icon::Download,
            Row::Theme if self.ui.effective_theme_mode() == op_editor_core::ThemeMode::Light => {
                Icon::Moon
            }
            Row::Theme => Icon::Sun,
            Row::Collaboration => Icon::Users,
            Row::Fullscreen => Icon::Maximize,
            Row::McpToken => Icon::Key,
            Row::SignOut => Icon::LogOut,
        }
    }

    fn paint_profile(&self, cx: &mut PaintCx<'_>, rect: Rect, name: &str, username: &str) {
        let mut x = rect.origin.x + PAD_X;
        if self.workspace {
            super::top_bar_paint::paint_account_button(
                cx,
                &self.theme,
                &self.ui.account,
                x - 4.0,
                rect.origin.y + HEADER_HEIGHT * 0.5,
                false,
                false,
            );
            x += 28.0;
        }
        let width = (rect.origin.x + rect.size.x - x - PAD_X).max(0.0);
        paint_text(
            cx,
            name,
            x,
            rect.origin.y + 22.0,
            width,
            13.0,
            self.theme.foreground,
        );
        paint_text(
            cx,
            &format!("@{username}"),
            x,
            rect.origin.y + 39.0,
            width,
            11.0,
            self.theme.muted_foreground,
        );
        menu_paint::paint_divider(
            cx,
            &self.theme,
            rect,
            rect.origin.y + HEADER_HEIGHT,
            rect.size.x,
            PAD_X,
            DIVIDER_GAP,
        );
    }

    fn paint_row(&self, cx: &mut PaintCx<'_>, row: Row, rect: Rect) {
        let focused = self.ui.account_menu_focus == Some(row);
        if self.ui.account_menu_hover == Some(row) || focused {
            menu_paint::paint_row_tint(
                cx,
                &self.theme,
                rect.origin.x,
                rect.origin.y,
                rect.size.x,
                rect.size.y,
            );
        }
        if focused {
            crate::workspace_accessibility::paint_focus(
                cx.backend,
                Rect {
                    origin: rect.origin + Point2D::new(4.0, 1.0),
                    size: rect.size - Point2D::new(8.0, 2.0),
                },
                6.0,
                &self.theme,
            );
        }
        draw_icon(
            cx.backend,
            self.icon(row),
            Point2D::new(
                rect.origin.x + PAD_X,
                rect.origin.y + (rect.size.y - ICON_SIZE) / 2.0,
            ),
            ICON_SIZE,
            self.theme.muted_foreground,
            1.4,
        );
        let label_x = rect.origin.x + PAD_X + ICON_SIZE + 10.0;
        paint_text(
            cx,
            self.label(row),
            label_x,
            jian_widgets::centered_text_baseline_y(rect, 13.0),
            rect.origin.x + rect.size.x - PAD_X - label_x,
            13.0,
            self.theme.foreground,
        );
    }
}

impl Widget for AccountMenu<'_> {
    fn id(&self) -> WidgetId {
        self.id
    }

    fn layout(&self, _cx: &LayoutCx) -> LayoutBox {
        LayoutBox {
            rect: Rect::xywh(0.0, 0.0, MENU_WIDTH, self.height()),
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        cx.backend.fill_round_rect(rect, 10.0, self.theme.card);
        cx.backend
            .stroke_round_rect(rect, 10.0, self.theme.border, 1.0);
        cx.backend.save();
        cx.backend.clip_rect(rect);
        if let Some((name, username)) = self.profile() {
            self.paint_profile(cx, rect, name, username);
        }
        for (row, bounds) in self.placed_rows(rect) {
            self.paint_row(cx, row, bounds);
        }
        cx.backend.restore();
    }

    fn access_node(&self) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Menu);
        node.set_label(translate(self.ui, "tooltip.topbar.account"));
        node
    }
}

fn paint_text(
    cx: &mut PaintCx<'_>,
    value: &str,
    x: f32,
    y: f32,
    width: f32,
    size: f32,
    ink: Color,
) {
    let label = text_metrics::fit_chrome(cx.backend, value, width, size);
    let text = TextLayout::single_run(&label, "system-ui", size, ink.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(&text, Point2D::new(x, y));
}

#[cfg(test)]
#[path = "account_menu_tests.rs"]
mod tests;
