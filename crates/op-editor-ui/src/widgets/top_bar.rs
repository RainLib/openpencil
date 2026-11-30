//! Shared workspace header: identity, files, and commands each float on
//! their own surface. The host still owns the reserved top layout band.

#[cfg(not(target_arch = "wasm32"))]
pub use super::top_bar_document_tabs::DocumentTabDrag;
use super::top_bar_geometry::estimated_text_width;
use crate::theme::Theme;
use crate::widgets::collab_ui::CollabTopBarModel;
use crate::widgets::editor_state_ext::{theme_for, translate};
use crate::widgets::{LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Color, Point2D, Rect};
#[cfg(not(target_arch = "wasm32"))]
use op_editor_core::editor_ui_state::document_tabs::{
    DocumentTabId, DocumentTabPresentation, DocumentTabStrip,
};
use op_editor_core::{editor_ui_state::EditorUiState, EditorState, TopBarButton};

pub const TOP_BAR_HEIGHT: f32 = 52.0;
// Top-bar glyph size — 14 px (a touch smaller than the old 16 and
// matching the TS `size-[15px]` chrome). Local to the top bar; other
// widgets keep their own `ICON_SIZE`.
pub(super) const ICON_SIZE: f32 = 14.0;
pub(super) const ICON_BUTTON: f32 = 28.0;
pub(super) const BAR_INSET: f32 = 8.0;
pub(super) const BAR_TOP: f32 = 7.0;
pub(super) const BAR_HEIGHT: f32 = 38.0;
pub(super) const GIT_BUTTON_PAD_X: f32 = (ICON_BUTTON - ICON_SIZE) / 2.0;
pub(super) const PAD: f32 = 12.0;
/// Vertical separator beside the Home button.
pub(super) const DIVIDER_W: f32 = 1.0;
pub(super) const DIVIDER_H: f32 = 14.0;
/// The git button needs a desktop git backend (`op-git` via the
/// desktop host) to populate + paint the panel; the web/wasm build
/// has none, so the button is compiled out there — otherwise it would
/// toggle an invisible panel (Codex stop-time review).
pub(super) const GIT_BUTTON_AVAILABLE: bool = !cfg!(target_arch = "wasm32");
/// Preview needs a host-side jian runtime owner plus a measurement bridge that
/// matches how that host's design canvas measures text — otherwise preview's
/// hit-test layout drifts from what the canvas paints and taps miss.
///
/// Both hosts supply one now: the desktop host injects `jian_skia::SkiaMeasure`,
/// and the web host injects `canvaskit::BrowserMeasure`, which routes through
/// the same Canvas2D `measureText` path the web design canvas lays out with. So
/// the button is offered on every target rather than compiled out on wasm.
pub(super) const PREVIEW_BUTTON_AVAILABLE: bool = true;
/// Stacked agent-icon metrics — mirror TS `top-bar.tsx`
/// (`w-5 h-5 rounded-md bg-foreground/10 ring-1 ring-card` chips
/// overlapped by `-space-x-1.5`).
pub(super) const AGENT_ICON_CHIP: f32 = 20.0;
pub(super) const AGENT_ICON_LOGO: f32 = 12.0;
pub(super) const AGENT_ICON_OVERLAP: f32 = 6.0;
/// Collaboration participant chips are slightly smaller than provider
/// logos so the status stays visually secondary to the agent launcher.
pub(super) const COLLAB_AVATAR_CHIP: f32 = 18.0;
pub(super) const COLLAB_AVATAR_OVERLAP: f32 = 5.0;
/// Diameter of a macOS-style window-control dot.
pub(super) const TRAFFIC_DOT: f32 = 12.0;
/// Centre-to-centre spacing of the 3 window-control dots.
pub(super) const TRAFFIC_STEP: f32 = 20.0;
/// Horizontal span the window-control cluster reserves at the
/// TopBar's left edge before the app's own icons. macOS uses the
/// *native* traffic-light buttons — they sit at the system
/// position and end ~x=70, so reserve enough that the app icons
/// clear them with a comfortable gap. Windows / Linux paint the
/// custom dots from `PAD`, so the reservation is just the dot
/// cluster + a small gap.
pub(super) const TRAFFIC_CLUSTER_W: f32 = if cfg!(target_os = "macos") {
    66.0
} else {
    TRAFFIC_STEP * 2.0 + TRAFFIC_DOT + 16.0
};

/// What a click in the top bar resolved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopBarHit {
    /// PanelLeft icon — toggle sidebar (LayerPanel) visibility.
    ToggleSidebar,
    /// Toggle the file menu dropdown from the OpenPencil identity.
    ToggleFileMenu,
    /// Open the import menu.
    OpenImportMenu,
    /// House icon — open the existing workspace Dashboard.
    Home,
    /// Hoverable, non-switching title of the single live document.
    FileTitle,
    #[cfg(not(target_arch = "wasm32"))]
    ActivateDocumentTab(DocumentTabId),
    #[cfg(not(target_arch = "wasm32"))]
    CloseDocumentTab(DocumentTabId),
    /// Run the host's New File action.
    NewFile,
    /// Sun icon — flip theme dark↔light.
    ToggleTheme,
    /// Open the language picker.
    ToggleLocale,
    /// Download icon — toggle the scenario-aware export quick menu.
    OpenExportMenu,
    /// Gift icon — open the Asset Center (Goodies).
    OpenAssetCenter,
    /// Agents and MCP chip — open the agent settings modal.
    OpenAgentSettings,
    /// Collaboration status / participant chip — open the collaboration
    /// panel. The chip is absent when this build has no collaboration
    /// runtime.
    Collaboration,
    /// Git-branch button next to the file name — toggle the git panel.
    ToggleGitPanel,
    /// Maximize icon (rightmost of the right cluster) — toggle window
    /// fullscreen.
    ToggleFullscreen,
    /// Play / Stop icon — enter / exit canvas Preview (Play) mode.
    TogglePreview,
    /// Toggle a host Browser sidebar, even without a selected layer.
    BrowserSidebar,
    /// Replay the current screen's authored motion.
    ReplayMotion,
    /// User-avatar button — open the sign-in modal (signed out) or the
    /// account dropdown (signed in).
    Account,
}

pub struct TopBar {
    pub id: WidgetId,
    /// Left-anchored display basename of the active document.
    pub file_name: String,
    /// Whether to paint the unsaved-edit label next to the file name.
    pub edited: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) document_tabs: Option<DocumentTabStrip>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) document_tab_scroll_x: f32,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) document_tab_presentation: Option<DocumentTabPresentation>,
    pub agent_count: u32,
    /// Per-provider connect state, indexed by `AgentProvider::ALL`.
    /// The active chip paints one brand icon per connected provider.
    pub connected: [bool; 8],
    /// Number of enabled MCP CLI integrations — the `· N MCP` half
    /// of the chip status.
    pub mcp_count: u32,
    /// Sanitized collaboration status and epoch-local participant avatars.
    pub collab: CollabTopBarModel,
    pub theme: Theme,
    pub label_home: &'static str,
    pub label_edited: &'static str,
    pub label_agents_and_mcp: &'static str,
    pub label_agent_singular: &'static str,
    pub label_agent_plural: &'static str,
    /// Cursor is over the window-control cluster — the 3 dots paint
    /// their close / minimise / maximise glyphs.
    pub traffic_hover: bool,
    /// Whether this host shows window controls in the top bar. Desktop
    /// hosts keep the reservation / custom dots; the web host has no
    /// window controls and starts app chrome at the left padding.
    pub show_traffic_controls: bool,
    /// Window is fullscreen — drops the left-edge window-control
    /// reservation on macOS (native traffic lights hide then).
    pub fullscreen: bool,
    /// Active theme mode — drives the toggle icon: a Sun glyph in
    /// Dark mode (click to go light), a Moon glyph in Light mode
    /// (click to go dark).
    pub theme_mode: op_editor_core::ThemeMode,
    /// Current git branch when the open document is in a repo — shown
    /// beside the file name. `None` = no branch (the button still
    /// paints, icon-only, as a toggle for the git panel).
    pub git_branch: Option<String>,
    /// Whether the canvas is in Preview (Play) mode — drives the
    /// Play/Stop toggle glyph (Square when active, Play when idle).
    pub preview_active: bool,
    pub(super) browser_available: bool,
    pub(super) browser_enabled: bool,
    pub(super) new_file_available: bool,
    /// Which chrome button the cursor is over — drives the per-button
    /// `theme.button_hover` wash. `None` = no hover.
    pub hover: Option<op_editor_core::TopBarButton>,
    /// Which chrome button is held by the primary pointer.
    pub pressed: Option<op_editor_core::TopBarButton>,
    pub(super) chrome_motion:
        op_editor_core::editor_ui_state::editor_chrome_motion::EditorChromeMotion,
    /// Host-measured width (px) of the chip's status text at the paint
    /// font size (11). The desktop host fills this via its `text_measure`
    /// backend so the agent-chip hit area matches the painted chip
    /// exactly. `None` (the wasm build, or before a measure pass) →
    /// `hit_test` falls back to a char-count estimate.
    pub chip_text_w: Option<f32>,
    /// Sign-in state — drives the avatar button's glyph (generic user
    /// outline when signed out, profile image with an initial fallback when
    /// signed in).
    pub account: op_editor_core::AccountState,
    /// Whether the avatar button paints at all. Follows the host-set
    /// runtime release gate (`EditorUiState::account_ui_available`):
    /// desktop enables it when an auth backend is linked, web when the
    /// serving daemon reports one over `/api/auth/status`.
    pub account_button_visible: bool,
    pub(super) desktop_commands: bool,
    pub(super) desktop_sign_in_label: &'static str,
    pub(super) desktop_share_label: Option<&'static str>,
    pub(super) asset_trigger_focused: bool,
    /// Which embedding container the chrome renders inside. `VsCode` hides
    /// the file-scoped chrome (open menu, Figma import, file
    /// name/edited/git cluster) and the Maximize button — the host
    /// workbench already owns those affordances.
    pub embed: op_editor_core::EmbedHost,
}

impl TopBar {
    pub fn new(file_name: impl Into<String>) -> Self {
        Self {
            id: WidgetId::new(5000),
            file_name: file_name.into(),
            edited: false,
            #[cfg(not(target_arch = "wasm32"))]
            document_tabs: None,
            #[cfg(not(target_arch = "wasm32"))]
            document_tab_scroll_x: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            document_tab_presentation: None,
            agent_count: 1,
            connected: [false; 8],
            mcp_count: 0,
            collab: CollabTopBarModel::default(),
            theme: Theme::dark(),
            label_home: "Home",
            label_edited: "",
            label_agents_and_mcp: "Agents & MCP",
            label_agent_singular: "agent",
            label_agent_plural: "agents",
            traffic_hover: false,
            show_traffic_controls: true,
            fullscreen: false,
            theme_mode: op_editor_core::ThemeMode::Dark,
            git_branch: None,
            preview_active: false,
            browser_available: false,
            browser_enabled: false,
            new_file_available: true,
            hover: None,
            pressed: None,
            chrome_motion: Default::default(),
            chip_text_w: None,
            account: op_editor_core::AccountState::Anonymous,
            account_button_visible: false,
            desktop_commands: false,
            desktop_sign_in_label: "Sign in",
            desktop_share_label: None,
            asset_trigger_focused: false,
            embed: op_editor_core::EmbedHost::None,
        }
    }

    pub fn for_editor_ui(ui: &EditorUiState) -> Self {
        let file_name = ui
            .file_name_display
            .clone()
            .unwrap_or_else(|| translate(ui, "common.untitled").to_string());
        // The chip reflects what the user set up in Settings: one
        // brand icon per connected provider, plus the enabled-MCP
        // count. All-zero paints the "Agents & MCP" set-up
        // affordance instead. Built-in (API-key) agents count too —
        // a ready MiniMax/GLM entry is as much an agent as a
        // connected CLI provider (icons stay per-CLI-provider; the
        // count is the honest total).
        let connected = ui.agent_settings.verified_connected_mask();
        let builtin_ready = ui
            .agent_settings
            .builtin_agents
            .iter()
            .filter(|agent| agent.ready())
            .count() as u32;
        let agent_count = connected.iter().filter(|&&c| c).count() as u32 + builtin_ready;
        let mcp_count = ui
            .agent_settings
            .mcp_cli_enabled
            .iter()
            .filter(|&&e| e)
            .count() as u32;
        Self {
            id: WidgetId::new(5000),
            file_name,
            edited: ui.document_dirty,
            #[cfg(not(target_arch = "wasm32"))]
            document_tabs: if ui.touch_chrome() || ui.embed != op_editor_core::EmbedHost::None {
                None
            } else {
                ui.document_tabs.clone()
            },
            #[cfg(not(target_arch = "wasm32"))]
            document_tab_scroll_x: ui.document_tab_scroll_x,
            #[cfg(not(target_arch = "wasm32"))]
            document_tab_presentation: ui.document_tab_presentation.clone(),
            agent_count,
            connected,
            mcp_count,
            collab: CollabTopBarModel::for_editor_ui(ui),
            theme: theme_for(ui),
            label_home: translate(ui, "topbar.home"),
            label_edited: translate(ui, "topbar.edited"),
            label_agents_and_mcp: if ui.embed == op_editor_core::EmbedHost::VsCode {
                translate(ui, "topbar.mcp")
            } else {
                translate(ui, "topbar.agentsAndMcp")
            },
            label_agent_singular: translate(ui, "topbar.agentSingular"),
            label_agent_plural: translate(ui, "topbar.agentPlural"),
            traffic_hover: ui.topbar_traffic_hover,
            show_traffic_controls: !cfg!(target_arch = "wasm32"),
            fullscreen: ui.window_fullscreen,
            theme_mode: ui.effective_theme_mode(),
            git_branch: ui.git_panel.branch.clone(),
            preview_active: ui.preview.mode,
            browser_available: ui.embed == op_editor_core::EmbedHost::None
                && ui.editor_navigation.browser_presentation.sidebar_available,
            browser_enabled: false,
            // Keep the quick action out of a live collaboration session and
            // do not add an unguarded replacement shortcut for dirty Web files.
            new_file_available: ui.collab.phase == op_editor_core::CollabConnectionPhase::Idle
                && (!cfg!(target_arch = "wasm32") || !ui.document_dirty),
            hover: ui.topbar_button_hover,
            pressed: match ui.pressed_button {
                Some(op_editor_core::ButtonPressTarget::TopBar(button)) => Some(button),
                _ => None,
            },
            chrome_motion: ui.editor_chrome_motion,
            chip_text_w: None,
            account: ui.account.clone(),
            account_button_visible: ui.account_ui_available,
            desktop_commands: super::top_bar_commands::desktop_style(ui),
            desktop_sign_in_label: translate(ui, "settings.account.signIn"),
            desktop_share_label: None,
            asset_trigger_focused: ui.scene_template_center.chrome_focus
                == op_editor_core::editor_ui_state::AssetCenterFocus::Trigger,
            embed: ui.embed,
        }
    }

    pub fn for_editor(state: &EditorState) -> Self {
        let mut bar = Self::for_editor_ui(&state.editor_ui);
        bar.browser_enabled = op_editor_core::browser_layer::can_toggle_sidebar(state);
        if bar.desktop_commands {
            bar.collab.visible &= super::top_bar_commands::collaboration_visible(state);
            if super::top_bar_commands::can_share_live(state) {
                bar.desktop_share_label = Some(translate(&state.editor_ui, "share.button"));
            }
        }
        bar
    }

    pub fn with_traffic_controls(mut self, show: bool) -> Self {
        self.show_traffic_controls = show;
        if !show {
            self.traffic_hover = false;
        }
        self
    }

    /// True when the cursor is resting on `button` — drives the
    /// per-button hover wash in `paint_chrome`.
    pub(super) fn is_hovered(&self, button: op_editor_core::TopBarButton) -> bool {
        self.hover == Some(button)
    }

    pub(super) fn is_pressed(&self, button: op_editor_core::TopBarButton) -> bool {
        self.pressed == Some(button)
    }

    /// Width of the chip's leading-icon cluster: the single
    /// `LayoutGrid` glyph in the empty state, or one brand chip per
    /// connected provider (overlapped by `AGENT_ICON_OVERLAP`) in the
    /// active state. Paint + hit-test both size the chip off this.
    pub(super) fn agent_icons_width(&self) -> f32 {
        if self.agent_count == 0 {
            return ICON_SIZE;
        }
        // Only CONNECTED CLI providers paint a brand chip — built-in
        // (API-key) agents count toward the label but have no logo. Sizing
        // off `agent_count` reserved a blank icon cluster whenever builtins
        // outnumbered CLI providers (measured: "4 agents · 2 MCP" with zero
        // CLI providers painted a chip half-full of empty space).
        let painted = self.connected.iter().filter(|&&c| c).count();
        if painted == 0 {
            return 0.0;
        }
        let n = painted as f32;
        AGENT_ICON_CHIP + (n - 1.0) * (AGENT_ICON_CHIP - AGENT_ICON_OVERLAP)
    }

    /// The icon cluster plus its trailing 6px gap — 0 when no icon paints,
    /// so the chip hugs `[pad][dot][text][pad]` with no phantom hole. Paint
    /// and hit-test both walk the chip off this single span.
    pub(super) fn agent_icons_span(&self) -> f32 {
        let icons = self.agent_icons_width();
        if icons <= 0.0 {
            0.0
        } else {
            icons + 6.0
        }
    }

    /// The chip's status text — `"{N} agent[s] · {M} MCP"`, each
    /// half present only when its count is non-zero (TS
    /// `top-bar.tsx` parity). `None` when nothing is set up, in
    /// which case the caller paints the `Agents & MCP` label.
    pub(super) fn chip_status_text(&self) -> Option<String> {
        if self.agent_count == 0 && self.mcp_count == 0 {
            return None;
        }
        let mut parts: Vec<String> = Vec::new();
        if self.agent_count > 0 {
            let word = if self.agent_count == 1 {
                self.label_agent_singular
            } else {
                self.label_agent_plural
            };
            parts.push(format!("{} {}", self.agent_count, word));
        }
        if self.mcp_count > 0 {
            parts.push(format!("{} MCP", self.mcp_count));
        }
        Some(parts.join(" · "))
    }

    /// The exact text the chip paints — the status string when set up,
    /// else the empty-state `Agents & MCP` label. The desktop host
    /// measures this with its text backend and feeds the width back via
    /// [`Self::chip_text_w`] so the hit area can't drift from the paint.
    pub fn chip_text(&self) -> String {
        self.chip_status_text()
            .unwrap_or_else(|| self.label_agents_and_mcp.to_string())
    }

    /// Hit-test actual title-bar controls, including only the visible tabs.
    /// A standalone title on a single-file host only anchors its tooltip.
    pub fn hit_test(&self, rect: Rect, point: Point2D) -> Option<TopBarHit> {
        self.hit_test_with_measure(rect, point, estimated_text_width)
    }

    pub fn hit_test_with_measure(
        &self,
        rect: Rect,
        point: Point2D,
        mut measure: impl FnMut(&str, f32) -> f32,
    ) -> Option<TopBarHit> {
        if !rect.contains(point) {
            return None;
        }
        let panels = self.workspace_bars(rect);
        use TopBarButton as B;
        let candidates: &[B] = if panels.identity.contains(point) {
            &[B::ToggleSidebar, B::ToggleFileMenu]
        } else if panels.files.size.x > 0.0 && panels.files.contains(point) {
            let buttons: &[B] = &[
                B::Home,
                B::OpenImportMenu,
                B::NewFile,
                B::ToggleGitPanel,
                B::FileTitle,
            ];
            #[cfg(not(target_arch = "wasm32"))]
            let buttons: &[B] = if let Some(tabs) = self.document_tabs_layout(rect) {
                if let Some(hit) = tabs.hit_test(point) {
                    return Some(hit);
                }
                &[B::Home, B::OpenImportMenu]
            } else {
                buttons
            };
            buttons
        } else if panels.commands.contains(point) {
            self.command_order()
        } else {
            return None;
        };
        for &button in candidates {
            if button == B::BrowserSidebar && !self.browser_enabled {
                continue;
            }
            if self
                .button_rect_with_measure(rect, button, &mut measure)
                .is_some_and(|r| r.contains(point))
            {
                return Some(match button {
                    B::ToggleSidebar => TopBarHit::ToggleSidebar,
                    B::ToggleFileMenu => TopBarHit::ToggleFileMenu,
                    B::OpenImportMenu => TopBarHit::OpenImportMenu,
                    B::Home => TopBarHit::Home,
                    B::FileTitle => TopBarHit::FileTitle,
                    #[cfg(not(target_arch = "wasm32"))]
                    B::ActivateDocumentTab(_) | B::CloseDocumentTab(_) => {
                        unreachable!("document tabs are hit-tested by their strip layout")
                    }
                    B::NewFile => TopBarHit::NewFile,
                    B::ToggleGitPanel => TopBarHit::ToggleGitPanel,
                    B::TogglePreview => TopBarHit::TogglePreview,
                    B::BrowserSidebar => TopBarHit::BrowserSidebar,
                    B::ReplayMotion => TopBarHit::ReplayMotion,
                    B::ToggleFullscreen => TopBarHit::ToggleFullscreen,
                    B::OpenExportMenu => TopBarHit::OpenExportMenu,
                    B::OpenAssetCenter => TopBarHit::OpenAssetCenter,
                    B::ToggleTheme => TopBarHit::ToggleTheme,
                    B::ToggleLocale => TopBarHit::ToggleLocale,
                    B::OpenAccount => TopBarHit::Account,
                    B::OpenCollaboration => TopBarHit::Collaboration,
                    B::OpenAgentSettings => TopBarHit::OpenAgentSettings,
                });
            }
        }
        None
    }

    /// The blank header band is a native window drag/double-click region,
    /// including the visible gaps. Never delegate a control's press there.
    pub fn window_drag_at(
        &self,
        rect: Rect,
        point: Point2D,
        measure: impl FnMut(&str, f32) -> f32,
    ) -> bool {
        rect.contains(point)
            && self.show_traffic_controls
            && (self.left_inset() == 0.0 || point.x >= self.sidebar_button_rect(rect).origin.x)
            && !self
                .button_rect(rect, TopBarButton::BrowserSidebar)
                .is_some_and(|r| r.contains(point))
            && self.hit_test_with_measure(rect, point, measure).is_none()
    }
}

impl Widget for TopBar {
    fn id(&self) -> WidgetId {
        self.id
    }

    fn layout(&self, cx: &LayoutCx) -> LayoutBox {
        LayoutBox {
            rect: Rect {
                origin: Point2D::new(0.0, 0.0),
                size: Point2D::new(cx.available_width, TOP_BAR_HEIGHT),
            },
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        // Full composition lives in the `top_bar_paint` sibling (split
        // for the 800-line cap).
        self.paint_chrome(cx, rect);
    }

    fn access_node(&self) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Header);
        node.set_label("Title bar");
        node
    }
}

/// Paint shared ghost-button feedback behind a chrome button and return
/// the glyph color to use.
pub(super) fn paint_hover_bg(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    hovered: bool,
    pressed: bool,
) -> Color {
    crate::widgets::button::paint_ghost_button_feedback(cx.backend, theme, rect, hovered, pressed)
}

/// Top-left y for a glyph of `size` vertically centred on `center_y`.
/// Every top-bar glyph routes through this so the whole bar shares
/// one center line.
pub(super) fn glyph_top(center_y: f32, size: f32) -> f32 {
    center_y - size / 2.0
}
