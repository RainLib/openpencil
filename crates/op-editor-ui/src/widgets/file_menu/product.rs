//! Resources and canvas controls anchored to the editor's product mark.

use op_editor_core::{EditorState, EditorUiState, Locale};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProductMenuAction {
    Website,
    Community,
    Issues,
    Files,
    ToggleTheme,
    ToggleUi,
    Cli,
}

impl ProductMenuAction {
    pub(super) const ROWS: [Self; 7] = [
        Self::Website,
        Self::Community,
        Self::Issues,
        Self::Files,
        Self::ToggleTheme,
        Self::ToggleUi,
        Self::Cli,
    ];

    pub(super) fn label(self, locale: Locale) -> &'static str {
        let labels = match self {
            Self::Website => [
                "Open OpenPencil website",
                "OpenPencil 官网",
                "OpenPencil 官網",
            ],
            Self::Community => [
                "Get support on Discord",
                "Discord 社区支持",
                "Discord 社群支援",
            ],
            Self::Issues => ["Report an issue", "报告问题", "回報問題"],
            Self::Files => ["Files…", "文件…", "檔案…"],
            Self::ToggleTheme => [
                "Toggle Light/Dark mode",
                "切换浅色 / 深色",
                "切換淺色 / 深色",
            ],
            Self::ToggleUi => ["Show/Hide UI", "显示 / 隐藏界面", "顯示 / 隱藏介面"],
            Self::Cli => ["'op' CLI docs", "op CLI 文档", "op CLI 文件"],
        };
        labels[match locale {
            Locale::ZhCn => 1,
            Locale::ZhTw => 2,
            _ => 0,
        }]
    }

    pub fn activate(self, ui: &mut EditorUiState) -> Option<&'static str> {
        match self {
            Self::Website => Some("https://github.com/ZSeven-W/openpencil"),
            Self::Community => Some("https://discord.gg/h9Fmyy6pVh"),
            Self::Issues => Some("https://github.com/ZSeven-W/openpencil/issues"),
            Self::Cli => {
                Some("https://github.com/ZSeven-W/openpencil/blob/main/crates/op-cli/src/usage.txt")
            }
            Self::Files => {
                ui.file_menu_open = true;
                ui.product_menu.showing_resources = false;
                ui.file_menu.hover = None;
                ui.file_menu_scroll = 0.0;
                None
            }
            Self::ToggleTheme => {
                ui.theme_mode = ui.theme_mode.flipped();
                None
            }
            Self::ToggleUi => {
                ui.product_menu.canvas_only ^= true;
                None
            }
        }
    }

    pub(crate) fn handle_canvas_shortcut(
        state: &mut EditorState,
        key: &str,
        code: &str,
        modifiers: (bool, bool, bool),
    ) -> bool {
        let ui = &mut state.editor_ui;
        if !ui.professional_canvas_visible()
            || ui.agent_settings_open
            || ui.scene_template_center.open
            || ui.login_modal_open
            || ui.figma_import_open
        {
            return false;
        }
        let shortcut = modifiers == (true, false, false) && (key == "\\" || code == "Backslash");
        let restore =
            ui.product_menu.canvas_only && modifiers == (false, false, false) && key == "Escape";
        if !shortcut && !restore {
            return false;
        }
        super::close(ui, false);
        Self::ToggleUi.activate(ui);
        true
    }
}
