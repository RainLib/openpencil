//! File-menu paint. Use the same clipped content slots as pointer and a11y.

use crate::widgets::{draw_icon, Icon, LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Color, Point2D, Rect, TextLayout, Theme};
use std::borrow::Cow;

use super::{
    clipped, recent_row_columns, t, FileMenu, FileMenuChoice, Item, FONT_FAMILY, ICON_SIZE,
    MENU_WIDTH, PAD_X, SHORTCUT_FONT,
};

impl FileMenu<'_> {
    pub(super) fn label(&self, choice: FileMenuChoice) -> Cow<'_, str> {
        use FileMenuChoice::*;
        let key = match choice {
            Product(action) => return Cow::Borrowed(action.label(self.ui.effective_locale())),
            Home => "home",
            NewFile => "new",
            NewFromTemplate => "newFromTemplate",
            OpenFile => "open",
            OpenBundledLibrary => "openBundledLibrary",
            Save => "save",
            SaveAs => "saveAs",
            SaveAsTemplate => "saveAsTemplate",
            ExportImage => "exportImage",
            ExportAllFrames => return Cow::Owned(self.export_all_label()),
            ExportSlideshowHtml => "exportSlideshowHtml",
            ExportPptx => "exportPptx",
            Share => "share",
            LinkProjectAssets => "linkProjectAssets",
            ClearRecent => "clearHistory",
            OpenRecent(i) => return Cow::Borrowed(&self.recent[i].name),
        };
        Cow::Borrowed(t(self.ui, key))
    }
}

fn glyph(choice: FileMenuChoice) -> (Icon, &'static str) {
    use FileMenuChoice::*;
    match choice {
        Product(_) => (Icon::Menu, ""),
        Home | NewFromTemplate => (Icon::LayoutDashboard, ""),
        NewFile => (Icon::Plus, "⌘N"),
        OpenFile => (Icon::FolderOpen, "⌘O"),
        OpenBundledLibrary => (Icon::Package, ""),
        Save => (Icon::Save, "⌘S"),
        SaveAs => (Icon::Save, "⌘⇧S"),
        SaveAsTemplate => (Icon::Package, ""),
        ExportImage => (Icon::Download, "⌘⇧P"),
        ExportAllFrames => (Icon::LayoutGrid, ""),
        ExportSlideshowHtml => (Icon::Play, ""),
        ExportPptx | OpenRecent(_) => (Icon::FileText, ""),
        Share => (Icon::Share, ""),
        LinkProjectAssets => (Icon::FolderOpen, ""),
        ClearRecent => (Icon::Trash, ""),
    }
}

impl Widget for FileMenu<'_> {
    fn id(&self) -> WidgetId {
        self.id
    }

    fn layout(&self, _cx: &LayoutCx) -> LayoutBox {
        LayoutBox {
            rect: Rect::xywh(0.0, 0.0, MENU_WIDTH, self.height()),
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, panel: Rect) {
        if panel.size.x <= 0.0 || panel.size.y <= 0.0 {
            return;
        }
        let fill = if self.theme.background.r < 0.5 {
            if self.ui.product_menu.showing_resources {
                Color::rgb_u8(26, 28, 32)
            } else {
                Color::rgb_u8(39, 39, 42)
            }
        } else {
            self.theme.popover
        };
        cx.backend.fill_drop_shadow(
            Rect {
                origin: panel.origin + Point2D::new(0.0, 4.0),
                ..panel
            },
            8.0,
            12.0,
            Color::BLACK.with_alpha(0.20),
        );
        let radius = if self.ui.product_menu.showing_resources {
            12.0
        } else {
            8.0
        };
        cx.backend.fill_round_rect(panel, radius, fill);
        cx.backend
            .stroke_round_rect(panel, radius, self.theme.border, 1.0);
        cx.backend.save();
        cx.backend.clip_round_rect(panel, radius);
        for (item, rect) in self.slots(panel) {
            if clipped(panel, rect).is_none() {
                continue;
            }
            match item {
                Item::Action(index) => {
                    let Some(choice) = self.choice_for_row(index) else {
                        continue;
                    };
                    if let FileMenuChoice::Product(action) = choice {
                        let hot = self.menu.hover == Some(index);
                        if hot {
                            cx.backend
                                .fill_round_rect(rect, 6.0, Color::rgb_u8(29, 81, 166));
                        }
                        let ink = if hot {
                            Color::WHITE
                        } else {
                            self.theme.foreground
                        };
                        let label = self.label(choice);
                        write_text(cx, &label, rect.origin.x + 10.0, rect, 13.0, ink);
                        if action == super::ProductMenuAction::ToggleUi {
                            write_text(
                                cx,
                                "⌘\\",
                                rect.origin.x + rect.size.x - 25.0,
                                rect,
                                12.0,
                                ink,
                            );
                        }
                        continue;
                    }
                    let (icon, hint) = glyph(choice);
                    let label = self.label(choice);
                    let hint = match choice {
                        FileMenuChoice::OpenRecent(i) => self.recent[i].age.as_str(),
                        _ => hint,
                    };
                    if self.menu.hover == Some(index) {
                        cx.backend
                            .fill_round_rect(rect, 5.0, self.theme.button_hover);
                    }
                    paint_row(cx, &self.theme, panel, rect, icon, &label, hint, true);
                }
                Item::Divider => cx.backend.fill_rect(
                    Rect::xywh(
                        rect.origin.x,
                        rect.origin.y + rect.size.y * 0.5,
                        rect.size.x,
                        1.0,
                    ),
                    self.theme.border,
                ),
                Item::ClearDisabled => paint_row(
                    cx,
                    &self.theme,
                    panel,
                    rect,
                    Icon::Trash,
                    t(self.ui, "clearHistory"),
                    "",
                    false,
                ),
                Item::Header | Item::Empty => {
                    let label = if matches!(item, Item::Header) {
                        "recentFiles"
                    } else {
                        "noRecentFiles"
                    };
                    let value =
                        truncate_to_width(cx, t(self.ui, label), 11.0, rect.size.x - 2.0 * PAD_X);
                    write_text(
                        cx,
                        &value,
                        rect.origin.x + PAD_X,
                        rect,
                        11.0,
                        self.theme.muted_foreground,
                    );
                }
            }
        }
        let cap = self.max_scroll(panel);
        let offset = self.offset(panel);
        if cap > 0.0 {
            let height = (panel.size.y * panel.size.y / self.height())
                .max(12.0)
                .min(panel.size.y);
            let y = panel.origin.y + (panel.size.y - height) * offset / cap;
            cx.backend.fill_round_rect(
                Rect::xywh(panel.origin.x + panel.size.x - 3.0, y, 2.0, height),
                1.0,
                self.theme
                    .muted_foreground
                    .with_alpha(if offset > 0.0 { 0.55 } else { 0.26 }),
            );
        }
        cx.backend.restore();
    }

    fn access_node(&self) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Menu);
        node.set_label(op_i18n::translate(
            self.ui.effective_locale(),
            "a11y.fileMenu",
        ));
        node
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_row(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    panel: Rect,
    rect: Rect,
    icon: Icon,
    label: &str,
    hint: &str,
    enabled: bool,
) {
    let ink = if enabled {
        theme.foreground
    } else {
        theme.muted_foreground.with_alpha(0.55)
    };
    draw_icon(
        cx.backend,
        icon,
        Point2D::new(
            panel.origin.x + PAD_X,
            rect.origin.y + (rect.size.y - ICON_SIZE) * 0.5,
        ),
        ICON_SIZE,
        ink,
        1.35,
    );
    let badge_w = cx
        .backend
        .measure_text_family(hint, SHORTCUT_FONT, FONT_FAMILY);
    let visible_hint = if badge_w < panel.size.x * 0.43 {
        hint
    } else {
        ""
    };
    let (x, budget, badge_x) = recent_row_columns(
        panel,
        if visible_hint.is_empty() {
            0.0
        } else {
            badge_w
        },
    );
    let label = truncate_to_width(cx, label, 12.0, budget);
    write_text(cx, &label, x, rect, 12.0, ink);
    if !visible_hint.is_empty() {
        write_text(
            cx,
            visible_hint,
            badge_x,
            rect,
            SHORTCUT_FONT,
            theme.muted_foreground,
        );
    }
}

fn write_text(cx: &mut PaintCx<'_>, value: &str, x: f32, row: Rect, size: f32, color: Color) {
    let layout = TextLayout::single_run(value, FONT_FAMILY, size, color.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(
        &layout,
        Point2D::new(x, jian_widgets::centered_text_baseline_y(row, size)),
    );
}

/// Retained for the screen switcher.
pub(crate) fn truncate_to_width(
    cx: &mut PaintCx<'_>,
    s: &str,
    font_size: f32,
    max_w: f32,
) -> String {
    super::truncate_to_width_measured(s, max_w, |text| {
        cx.backend.measure_text_family(text, font_size, FONT_FAMILY)
    })
}
