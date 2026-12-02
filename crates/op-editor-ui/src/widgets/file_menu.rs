//! File-menu dropdown anchored under TopBar's folder+chevron button.
//!
//! The shared catalog keeps Studio, document, export and recent-file
//! operations in a bounded menu viewport. Desktop hosts
//! can insert Save As Template after Save As. Two more rows can appear
//! under Export image, each gated on a host capability flag: a whole frame set at once
//! (`EditorUiState::batch_frame_export_supported`) and, on a deck
//! document, the self-contained slideshow page
//! (`EditorUiState::deck_html_export_supported`, which gates the whole
//! deck-export family — the slideshow page and the editable PowerPoint
//! deck have the same host requirements, a save picker plus the
//! offscreen rasteriser, so one flag answers for both). Everything after
//! the export section shifts with however many of them are present. The
//! export section ends with Share…, on the same host flag.

use crate::theme::Theme;
use crate::widgets::editor_state_ext::theme_for;
use crate::widgets::export_menu_rows;
use crate::widgets::WidgetId;
use crate::{Point2D, Rect};
pub use jian_widgets::components::menu::MenuHit;
use op_editor_core::editor_ui_state::chrome::BrowserLibraryMenu;
use op_editor_core::editor_ui_state::{EditorUiState, FileAction};

/// Resolve a file-menu row label via `op-i18n`. The Rust file menu
/// deliberately omits the trailing ellipsis some `fileMenu.*` values
/// carry (a Mac-convention "..."), so the result is trimmed.
fn t(ui: &EditorUiState, key: &str) -> &'static str {
    let full = match key {
        "home" => "fileMenu.home",
        "new" => "fileMenu.newFile",
        "newFromTemplate" => "fileMenu.newFromTemplate",
        "open" => "fileMenu.openFile",
        "openBundledLibrary" => "bundledLibrary.open",
        "save" => "fileMenu.save",
        "saveAs" => "fileMenu.saveAs",
        "saveAsTemplate" => "menu.saveAsTemplate",
        "exportImage" => "fileMenu.exportImage",
        "exportAllFrames" => "fileMenu.exportAllFrames",
        "exportSlideshowHtml" => "fileMenu.exportSlideshowHtml",
        "exportPptx" => "fileMenu.exportPptx",
        "share" => "share.fileMenu",
        "linkProjectAssets" => "projectAssets.menu",
        "recentFiles" => "fileMenu.recentFiles",
        "noRecentFiles" => "fileMenu.noRecentFiles",
        "clearHistory" => "fileMenu.clearHistory",
        _ => return "",
    };
    let translated = op_i18n::translate(ui.effective_locale(), full);
    if translated == full {
        // A key that is not in the catalogue yet must not surface as
        // "fileMenu.newFromTemplate" in the menu.
        return match key {
            "newFromTemplate" if ui.effective_locale() == op_editor_core::Locale::ZhCn => {
                "从模板新建"
            }
            "newFromTemplate" => "New from template",
            _ => "",
        };
    }
    translated.trim_end_matches(['.', '…'])
}

pub const MENU_WIDTH: f32 = 208.0;
const MENU_MAX_HEIGHT: f32 = 222.0;
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 4.0;
const ROW_HEIGHT: f32 = 28.0;
const HEADER_HEIGHT: f32 = 22.0;
const DIVIDER_GAP: f32 = 4.0;
const ICON_SIZE: f32 = 16.0;
const SHORTCUT_FONT: f32 = 11.0;
const FONT_FAMILY: &str = "system-ui";
const RECENT_COLUMN_GAP: f32 = 10.0;

mod file_menu_accessibility;
mod file_menu_input;
mod product;
pub use product::ProductMenuAction;
#[path = "file_menu_paint.rs"]
mod paint;
pub(crate) use file_menu_accessibility::{available, extend_accessibility, semantic_action};
pub use file_menu_accessibility::{is_file_menu_id, FILE_MENU_ID, FILE_MENU_TRIGGER_ID};
pub use file_menu_input::close;
pub(crate) use file_menu_input::{key, scroll, FileMenuKey};

// The paint bodies moved to `file_menu_paint.rs` at the 800-line cap. The
// re-export keeps `file_menu::truncate_to_width` at the path its callers
// already use; the row-column geometry and the measured truncation core
// stayed here, next to the rest of the row map they belong to.
pub(crate) use paint::truncate_to_width;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMenuChoice {
    Product(ProductMenuAction),
    Home,
    NewFile,
    /// Open the Scene Template Center to start from a finished document.
    NewFromTemplate,
    OpenFile,
    OpenBundledLibrary,
    Save,
    SaveAs,
    /// Persist the current document into the desktop user's template library.
    SaveAsTemplate,
    ExportImage,
    /// Export every top-level frame of the active page (or just the
    /// selected frames) as one PNG each. Only offered by hosts that set
    /// `EditorUiState::batch_frame_export_supported`.
    ExportAllFrames,
    /// Export the deck as one self-contained slideshow `.html`. Offered
    /// only when the host sets `EditorUiState::deck_html_export_supported`
    /// AND the document is tagged as a deck.
    ExportSlideshowHtml,
    /// Export the deck as an editable PowerPoint `.pptx` — same gate as
    /// [`FileMenuChoice::ExportSlideshowHtml`], one row below it. The two
    /// answer different questions: the HTML page is for presenting as
    /// authored, the `.pptx` is for handing the deck to someone who will
    /// keep working on it.
    ExportPptx,
    /// Write the self-contained share page (every board + the `.op` with
    /// its share recipe). Offered whenever the host sets
    /// `EditorUiState::deck_html_export_supported` — any document, not
    /// only decks — as the last row of the export section.
    Share,
    LinkProjectAssets,
    OpenRecent(usize),
    ClearRecent,
}

impl FileMenuChoice {
    /// Template rows open their own UI rather than queue a host file action.
    pub fn file_action(self) -> Option<FileAction> {
        Some(match self {
            Self::Home => FileAction::Home,
            Self::NewFile => FileAction::New,
            Self::OpenFile => FileAction::Open,
            Self::OpenBundledLibrary => FileAction::OpenBundledLibrary,
            Self::LinkProjectAssets => FileAction::LinkProjectAssets,
            Self::Save => FileAction::Save,
            Self::SaveAs => FileAction::SaveAs,
            Self::ExportImage => FileAction::ExportImage,
            Self::ExportAllFrames => FileAction::ExportAllFrames,
            Self::ExportSlideshowHtml => FileAction::ExportSlideshowHtml,
            Self::ExportPptx => FileAction::ExportPptx,
            Self::Share => FileAction::Share,
            Self::OpenRecent(i) => FileAction::OpenRecent(i),
            Self::ClearRecent => FileAction::ClearRecent,
            Self::Product(_) | Self::NewFromTemplate | Self::SaveAsTemplate => return None,
        })
    }
}

pub struct FileMenu<'a> {
    pub id: WidgetId,
    pub theme: Theme,
    ui: &'a EditorUiState,
    pub recent: Vec<RecentEntry>,
    /// Top-level frames in the current selection. Cosmetic only — it
    /// picks between the row's "all frames" and "N frames" labels; the
    /// exporter re-derives the scope itself, and row geometry is the
    /// same either way, so hit-test call sites can leave it at 0.
    selected_frames: usize,
    /// Shared interaction state populated by the host on cursor-move.
    /// `hover` stores an actionable row index.
    pub menu: jian_widgets::components::menu::MenuState,
}

#[derive(Debug, Clone)]
pub struct RecentEntry {
    pub name: String,
    pub age: String,
}

#[derive(Clone, Copy)]
enum Item {
    Action(usize),
    Divider,
    Header,
    Empty,
    ClearDisabled,
}

impl Item {
    fn height(self, product: bool) -> f32 {
        match self {
            Self::Action(_) if product => 24.0,
            Self::Divider => DIVIDER_GAP * 2.0 + 1.0,
            Self::Header => HEADER_HEIGHT,
            _ => ROW_HEIGHT,
        }
    }
}

impl<'a> FileMenu<'a> {
    pub fn for_editor_ui(ui: &'a EditorUiState, recent: Vec<RecentEntry>) -> Self {
        Self {
            id: WidgetId::new(5300),
            theme: theme_for(ui),
            ui,
            recent,
            selected_frames: 0,
            menu: ui.file_menu.clone(),
        }
    }

    /// Tell the menu how many top-level frames are selected so the
    /// batch-export row can name them. Paint-time only — see
    /// [`FileMenu::selected_frames`].
    pub fn with_selected_frames(mut self, count: usize) -> Self {
        self.selected_frames = count;
        self
    }

    /// Convenience: build a `FileMenu` whose recents are derived
    /// from `ui.recent_files` formatted at `now_secs`. Paint + host
    /// dispatch both reach this entry point.
    pub fn from_editor_ui(ui: &'a EditorUiState, now_secs: u64) -> Self {
        let recent = ui
            .recent_files
            .iter()
            .map(|r| RecentEntry {
                name: r.file_name().to_string(),
                age: format_age(ui, now_secs.saturating_sub(r.modified_at)),
            })
            .collect();
        Self::for_editor_ui(ui, recent)
    }

    /// Whether the batch frame-export row is offered. Both export
    /// surfaces read the same predicate — see `export_menu_rows`.
    fn has_export_all_row(&self) -> bool {
        export_menu_rows::batch_frame_export_available(self.ui)
    }

    fn has_save_as_template_row(&self) -> bool {
        self.ui.scene_template_center.save_current_supported
    }

    /// Whether the deck-export rows are offered — same predicate the
    /// TopBar quick menu gates its deck rows on.
    fn has_deck_export_rows(&self) -> bool {
        export_menu_rows::deck_export_available(self.ui)
    }

    fn first_save_row(&self) -> usize {
        #[cfg(not(target_arch = "wasm32"))]
        if self.ui.document_tabs.is_some() {
            return 5;
        }
        4 + usize::from(
            self.ui.browser_library_menu == BrowserLibraryMenu::OpenInNewTab
                && self.ui.embed == op_editor_core::EmbedHost::None
                && !self.ui.host_owns_chat
                && !self.ui.collab.read_only_canvas(),
        )
    }

    fn first_export_row(&self) -> usize {
        self.first_save_row() + 2 + usize::from(self.has_save_as_template_row())
    }

    /// Whether the Share row is offered: the host can write the page.
    fn has_share_row(&self) -> bool {
        self.ui.deck_html_export_supported
    }

    /// Rows in the export section (Export image, plus the optional
    /// Export-all-frames row, the two deck-export rows and Share).
    fn export_rows(&self) -> usize {
        1 + usize::from(self.has_export_all_row())
            + 2 * usize::from(self.has_deck_export_rows())
            + usize::from(self.has_share_row())
    }

    /// Row index of the Share row — the last row of the export section.
    /// Only meaningful when [`FileMenu::has_share_row`] holds.
    fn share_row(&self) -> usize {
        self.first_export_row() + self.export_rows() - 1
    }

    /// Row index of the deck-slideshow row — directly under whichever
    /// export rows precede it. Only meaningful when
    /// [`FileMenu::has_deck_export_rows`] holds.
    fn deck_html_row(&self) -> usize {
        self.first_export_row() + 1 + usize::from(self.has_export_all_row())
    }

    /// Row index of the PowerPoint row, directly under the slideshow one.
    fn deck_pptx_row(&self) -> usize {
        self.deck_html_row() + 1
    }

    /// Row index of the first recent-file entry. Everything after the
    /// export section shifts with [`FileMenu::export_rows`].
    fn recent_row_start(&self) -> usize {
        self.first_export_row()
            + self.export_rows()
            + usize::from(self.ui.link_project_assets_supported)
    }

    /// Label for the batch-export row: naming the selected frames when
    /// the selection would narrow the scope, else "all frames".
    fn export_all_label(&self) -> String {
        if self.selected_frames >= 2 {
            op_i18n::translate(self.ui.effective_locale(), "fileMenu.exportSelectedFrames")
                .replace("{{count}}", &self.selected_frames.to_string())
                .trim_end_matches(['.', '…'])
                .to_string()
        } else {
            t(self.ui, "exportAllFrames").to_string()
        }
    }

    pub fn height(&self) -> f32 {
        self.items()
            .map(|i| i.height(self.ui.product_menu.showing_resources))
            .sum::<f32>()
            + PAD_Y * 2.0
    }

    pub fn rect_at(&self, anchor: Rect) -> Rect {
        self.rect_in(anchor, f32::MAX, f32::MAX)
    }

    /// Position the same clipped viewport for drawing, hit-testing and
    /// keyboard scroll. The larger local action catalog stays scrollable.
    pub fn rect_in(&self, anchor: Rect, w: f32, h: f32) -> Rect {
        let resources = self.ui.product_menu.showing_resources;
        let width = (w - 16.0).clamp(0.0, if resources { 216.0 } else { MENU_WIDTH });
        let x = (anchor.origin.x + 1.0).clamp(8.0, (w - width - 8.0).max(8.0));
        let y = anchor.origin.y + anchor.size.y + if resources { 1.0 } else { 9.0 };
        let height = self.height().min(MENU_MAX_HEIGHT);
        let height = if h <= 0.0 {
            height
        } else {
            height.min((h - y - 8.0).max(0.0))
        };
        Rect::xywh(x, y, width, height)
    }

    fn items(&self) -> impl Iterator<Item = Item> {
        if self.ui.product_menu.showing_resources {
            return vec![
                Item::Action(0),
                Item::Action(1),
                Item::Action(2),
                Item::Action(3),
                Item::Divider,
                Item::Action(4),
                Item::Action(5),
                Item::Divider,
                Item::Action(6),
            ]
            .into_iter();
        }
        if self.ui.browser_library_menu == BrowserLibraryMenu::DownloadCopy {
            return vec![Item::Action(0)].into_iter();
        }
        let first_save = self.first_save_row();
        let after_save = self.first_export_row();
        let recent = self.recent_row_start();
        let mut items = Vec::with_capacity(recent + self.recent.len() + 9);
        items.extend((0..first_save).map(Item::Action));
        items.push(Item::Divider);
        items.extend((first_save..after_save).map(Item::Action));
        items.push(Item::Divider);
        items.extend((after_save..recent).map(Item::Action));
        items.extend([Item::Divider, Item::Header]);
        if self.recent.is_empty() {
            items.extend([Item::Empty, Item::Divider, Item::ClearDisabled]);
        } else {
            items.extend((recent..recent + self.recent.len()).map(Item::Action));
            items.extend([Item::Divider, Item::Action(recent + self.recent.len())]);
        }
        items.into_iter()
    }

    fn offset(&self, panel: Rect) -> f32 {
        self.ui.file_menu_scroll.clamp(0.0, self.max_scroll(panel))
    }

    fn max_scroll(&self, panel: Rect) -> f32 {
        (self.height() - panel.size.y).max(0.0)
    }

    fn slots(&self, panel: Rect) -> impl Iterator<Item = (Item, Rect)> {
        let mut y = panel.origin.y + PAD_Y - self.offset(panel);
        let product = self.ui.product_menu.showing_resources;
        self.items().map(move |item| {
            let rect = Rect::xywh(
                panel.origin.x + PAD_Y,
                y,
                (panel.size.x - PAD_Y * 2.0).max(0.0),
                item.height(product),
            );
            y += item.height(product);
            (item, rect)
        })
    }

    fn row_rect(&self, panel: Rect, index: usize) -> Option<Rect> {
        self.slots(panel)
            .find_map(|(item, rect)| matches!(item, Item::Action(i) if i == index).then_some(rect))
    }

    pub fn scroll_to_row(&self, panel: Rect, index: usize) -> f32 {
        let offset = self.offset(panel);
        let Some(rect) = self.row_rect(panel, index) else {
            return offset;
        };
        let above = (rect.origin.y - panel.origin.y - PAD_Y).min(0.0);
        let below = (rect.origin.y + rect.size.y - panel.origin.y - panel.size.y + PAD_Y).max(0.0);
        (offset + above + below).clamp(0.0, self.max_scroll(panel))
    }

    pub fn visible_row_rect(&self, panel: Rect, index: usize) -> Option<Rect> {
        clipped(panel, self.row_rect(panel, index)?)
    }

    /// Convenience alias: `hit_test` is reused for hover dispatch
    /// (same row geometry, no separate code path needed).
    pub fn hovered_at(&self, panel: Rect, point: Point2D) -> Option<usize> {
        match self.hit(panel, point) {
            MenuHit::Row(idx) => Some(idx),
            MenuHit::Inside | MenuHit::Outside => None,
        }
    }

    pub fn choice_for_row(&self, row: usize) -> Option<FileMenuChoice> {
        if self.ui.product_menu.showing_resources {
            return ProductMenuAction::ROWS
                .get(row)
                .copied()
                .map(FileMenuChoice::Product);
        }
        if self.ui.browser_library_menu == BrowserLibraryMenu::DownloadCopy {
            return (row == 0).then_some(FileMenuChoice::SaveAs);
        }
        let recent_start = self.recent_row_start();
        let first_save = self.first_save_row();
        let first_export = self.first_export_row();
        match row {
            0 => Some(FileMenuChoice::Home),
            1 => Some(FileMenuChoice::NewFile),
            2 => Some(FileMenuChoice::NewFromTemplate),
            3 => Some(FileMenuChoice::OpenFile),
            4 if first_save == 5 => Some(FileMenuChoice::OpenBundledLibrary),
            row if row == first_save => Some(FileMenuChoice::Save),
            row if row == first_save + 1 => Some(FileMenuChoice::SaveAs),
            row if self.has_save_as_template_row() && row == first_save + 2 => {
                Some(FileMenuChoice::SaveAsTemplate)
            }
            row if row == first_export => Some(FileMenuChoice::ExportImage),
            row if self.has_export_all_row() && row == first_export + 1 => {
                Some(FileMenuChoice::ExportAllFrames)
            }
            row if self.has_deck_export_rows() && row == self.deck_html_row() => {
                Some(FileMenuChoice::ExportSlideshowHtml)
            }
            row if self.has_deck_export_rows() && row == self.deck_pptx_row() => {
                Some(FileMenuChoice::ExportPptx)
            }
            row if self.has_share_row() && row == self.share_row() => Some(FileMenuChoice::Share),
            row if self.ui.link_project_assets_supported && row + 1 == recent_start => {
                Some(FileMenuChoice::LinkProjectAssets)
            }
            row if row >= recent_start && row < recent_start + self.recent.len() => {
                Some(FileMenuChoice::OpenRecent(row - recent_start))
            }
            row if !self.recent.is_empty() && row == recent_start + self.recent.len() => {
                Some(FileMenuChoice::ClearRecent)
            }
            _ => None,
        }
    }

    pub fn hit(&self, panel: Rect, point: Point2D) -> MenuHit {
        if !panel.contains(point) {
            return MenuHit::Outside;
        }
        for (item, rect) in self.slots(panel) {
            if let Item::Action(row) = item {
                if rect.contains(point) {
                    return MenuHit::Row(row);
                }
            }
        }
        MenuHit::Inside
    }

    /// `point` is in screen space; return the activated row, or None
    /// for clicks on dividers / headers / outside the menu.
    pub fn hit_test(&self, panel: Rect, point: Point2D) -> Option<FileMenuChoice> {
        match self.hit(panel, point) {
            MenuHit::Row(idx) => self.choice_for_row(idx),
            MenuHit::Inside | MenuHit::Outside => None,
        }
    }
}

fn clipped(panel: Rect, rect: Rect) -> Option<Rect> {
    let origin = panel.origin.max(rect.origin);
    let end = (panel.origin + panel.size).min(rect.origin + rect.size);
    let size = end - origin;
    (size.x > 0.0 && size.y > 0.0).then_some(Rect { origin, size })
}

fn recent_row_columns(panel: Rect, age_width: f32) -> (f32, f32, f32) {
    let name_x = panel.origin.x + PAD_X + ICON_SIZE + 8.0;
    let content_right = panel.origin.x + panel.size.x - PAD_X;
    let name_right = content_right - age_width - RECENT_COLUMN_GAP;
    let name_budget = (name_right - name_x).max(0.0);
    let age_x = content_right - age_width;
    (name_x, name_budget, age_x)
}

/// `pub(crate)` so widgets that ellipsize into a fixed-width slot can
/// test their budget against an injected advance model — the backend
/// measurer is not reachable from a widget's pure tests.
pub(crate) fn truncate_to_width_measured(
    s: &str,
    max_w: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> String {
    if max_w <= 0.0 {
        return String::new();
    }
    if measure(s) <= max_w {
        return s.to_string();
    }
    let ellipsis_w = measure("…");
    if ellipsis_w > max_w {
        return String::new();
    }
    let budget = (max_w - ellipsis_w).max(0.0);
    let mut kept = String::new();
    for ch in s.chars() {
        let mut probe = kept.clone();
        probe.push(ch);
        let w = measure(&probe);
        if w > budget {
            break;
        }
        kept = probe;
    }
    if kept.is_empty() {
        "…".to_string()
    } else {
        format!("{}…", kept)
    }
}

fn format_age(ui: &EditorUiState, elapsed_secs: u64) -> String {
    let locale = ui.effective_locale();
    if elapsed_secs < 60 {
        op_i18n::translate(locale, "fileMenu.justNow").to_string()
    } else if elapsed_secs < 3600 {
        op_i18n::translate(locale, "fileMenu.minutesAgo")
            .replace("{{count}}", &(elapsed_secs / 60).to_string())
    } else if elapsed_secs < 86400 {
        op_i18n::translate(locale, "fileMenu.hoursAgo")
            .replace("{{count}}", &(elapsed_secs / 3600).to_string())
    } else {
        op_i18n::translate(locale, "fileMenu.daysAgo")
            .replace("{{count}}", &(elapsed_secs / 86400).to_string())
    }
}

#[cfg(test)]
#[path = "file_menu_tests.rs"]
mod tests;
