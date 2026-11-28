//! Right-click context menu for LayerPanel rows. Two row sets:
//! layer rows (Duplicate / Delete / Create component / Toggle lock /
//! Toggle visibility) and page rows (Rename / Duplicate / Move up /
//! Move down / Delete).
//!
//! Deliberate divergence from the TS menu
//! (`apps/web/src/components/panels/layer-context-menu.tsx:30-78`):
//! a Rename row is added for layer rows (TS renames via row
//! double-click; the native shell routes both through the same
//! `start_rename_layer` draft). The four boolean-op rows mirror the
//! TS `requireBoolean` gating (`canBooleanOp` — ≥ 2 selected, all
//! boolean-able shapes) and dispatch to the host's skia-backed
//! `apply_boolean_op`.

use super::editor_menu_popup::MenuFrame;
use crate::theme::Theme;
use crate::widgets::editor_state_ext::theme_for;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::{LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Color, Point2D, Rect, TextLayout};
pub use jian_widgets::components::menu::MenuHit;
use op_editor_core::editor_ui_state::editor_menus::MenuKind;
use op_editor_core::editor_ui_state::{LayerContextMenuState, LayerContextTarget};
use op_editor_core::EditorState;

pub const LAYER_CONTEXT_MENU_WIDTH: f32 = 168.0;
const ROW_HEIGHT: f32 = 32.0;
const PAD_Y: f32 = 6.0;
const ROW_FONT: f32 = 13.0;
const ICON_SIZE: f32 = 14.0;
const RAIL_WIDTH: f32 = 176.4375;
const RAIL_ROW: f32 = 28.0;
const RAIL_PAD: f32 = 5.0;
const GROUP_GAP: f32 = 9.0;

/// All actions either menu can emit. Host dispatches each on click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerContextAction {
    // Layer-row actions
    RenameLayer,
    Copy,
    CopyAs,
    Paste,
    PasteToReplace,
    Duplicate,
    BringToFront,
    SendToBack,
    Delete,
    GroupSelection,
    /// Boolean path ops — TS `boolean-union` etc. rows
    /// (`layer-context-menu.tsx:35-57`), shown only when
    /// `canBooleanOp` passes.
    BooleanUnion,
    BooleanSubtract,
    BooleanIntersect,
    BooleanExclude,
    CreateComponent,
    /// Shown instead of CreateComponent when the target is a reusable
    /// component — sheds the `reusable` flag (TS detach case 1).
    DetachComponent,
    /// Shown instead of CreateComponent when the target is a `Ref`
    /// instance — materializes it into an independent subtree.
    DetachInstance,
    ToggleLock,
    ToggleVisibility,
    // Page-row actions
    RenamePage,
    DuplicatePage,
    MovePageUp,
    MovePageDown,
    DeletePage,
}

impl LayerContextAction {
    pub fn restores_layer_row(self) -> bool {
        matches!(
            self,
            Self::Copy | Self::Paste | Self::PasteToReplace | Self::BringToFront | Self::SendToBack
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct Row {
    icon: Icon,
    action: LayerContextAction,
    /// `op-i18n` key for the row label — resolved against the active
    /// locale at paint time.
    label_key: &'static str,
    /// True for the destructive `Delete` rows — paints the label
    /// in a red accent so the user sees the irreversible action.
    destructive: bool,
}

const LAYER_ROWS: &[Row] = &[
    Row {
        icon: Icon::Pencil,
        action: LayerContextAction::RenameLayer,
        label_key: "common.rename",
        destructive: false,
    },
    Row {
        icon: Icon::Copy,
        action: LayerContextAction::Copy,
        label_key: "menu.copy",
        destructive: false,
    },
    Row {
        icon: Icon::ChevronRight,
        action: LayerContextAction::CopyAs,
        label_key: "layerMenu.copyAs",
        destructive: false,
    },
    Row {
        icon: Icon::Copy,
        action: LayerContextAction::Paste,
        label_key: "menu.paste",
        destructive: false,
    },
    Row {
        icon: Icon::Copy,
        action: LayerContextAction::PasteToReplace,
        label_key: "layerMenu.pasteToReplace",
        destructive: false,
    },
    Row {
        icon: Icon::Copy,
        action: LayerContextAction::Duplicate,
        label_key: "common.duplicate",
        destructive: false,
    },
    Row {
        icon: Icon::ArrowUp,
        action: LayerContextAction::BringToFront,
        label_key: "layerMenu.bringToFront",
        destructive: false,
    },
    Row {
        icon: Icon::ArrowDown,
        action: LayerContextAction::SendToBack,
        label_key: "layerMenu.sendToBack",
        destructive: false,
    },
    Row {
        icon: Icon::Component,
        action: LayerContextAction::GroupSelection,
        label_key: "layerMenu.groupSelection",
        destructive: false,
    },
    Row {
        icon: Icon::SquaresUnite,
        action: LayerContextAction::BooleanUnion,
        label_key: "layerMenu.booleanUnion",
        destructive: false,
    },
    Row {
        icon: Icon::SquaresSubtract,
        action: LayerContextAction::BooleanSubtract,
        label_key: "layerMenu.booleanSubtract",
        destructive: false,
    },
    Row {
        icon: Icon::SquaresIntersect,
        action: LayerContextAction::BooleanIntersect,
        label_key: "layerMenu.booleanIntersect",
        destructive: false,
    },
    Row {
        icon: Icon::SquaresExclude,
        action: LayerContextAction::BooleanExclude,
        label_key: "layerMenu.booleanExclude",
        destructive: false,
    },
    Row {
        icon: Icon::Component,
        action: LayerContextAction::CreateComponent,
        label_key: "layerMenu.createComponent",
        destructive: false,
    },
    Row {
        icon: Icon::Lock,
        action: LayerContextAction::ToggleLock,
        label_key: "layerMenu.toggleLock",
        destructive: false,
    },
    Row {
        icon: Icon::EyeOff,
        action: LayerContextAction::ToggleVisibility,
        label_key: "layerMenu.toggleVisibility",
        destructive: false,
    },
    Row {
        icon: Icon::Trash,
        action: LayerContextAction::Delete,
        label_key: "common.delete",
        destructive: true,
    },
];

const PAGE_ROWS: &[Row] = &[
    Row {
        icon: Icon::Pencil,
        action: LayerContextAction::RenamePage,
        label_key: "common.rename",
        destructive: false,
    },
    Row {
        icon: Icon::Copy,
        action: LayerContextAction::DuplicatePage,
        label_key: "common.duplicate",
        destructive: false,
    },
    Row {
        icon: Icon::ArrowUp,
        action: LayerContextAction::MovePageUp,
        label_key: "pages.moveUp",
        destructive: false,
    },
    Row {
        icon: Icon::ArrowDown,
        action: LayerContextAction::MovePageDown,
        label_key: "pages.moveDown",
        destructive: false,
    },
    Row {
        icon: Icon::Trash,
        action: LayerContextAction::DeletePage,
        label_key: "common.delete",
        destructive: true,
    },
];

pub struct LayerContextMenu {
    pub id: WidgetId,
    pub theme: Theme,
    pub state: LayerContextMenuState,
    rows: Vec<Row>,
    rail: bool,
    can_group: bool,
    key_row: Option<usize>,
    can_copy: bool,
    can_copy_as: bool,
    can_paste: bool,
    can_replace: bool,
    copy_open: bool,
    copy_item_focused: bool,
    alpha: f32,
    /// Active UI locale — drives row-label translation in `paint`.
    locale: op_editor_core::Locale,
}

impl LayerContextMenu {
    pub fn for_state(state: &EditorState, menu: LayerContextMenuState) -> Self {
        Self::for_state_at(state, menu, None)
    }

    pub fn for_state_at(
        state: &EditorState,
        menu: LayerContextMenuState,
        now: Option<u64>,
    ) -> Self {
        let ui = &state.editor_ui;
        let rail = matches!(&menu.target, LayerContextTarget::Layer(id) if ui.editor_menus.layer_row.as_ref() == Some(id));
        let can_group = state.selection_count() > 1;
        let boolean_ok = super::align_toolbar::can_boolean_op(state);
        let can_stack = rail
            && matches!(&menu.target, LayerContextTarget::Layer(id)
                if super::layer_context_flow::can_stack_layer(state, id));
        let mut rows = match &menu.target {
            LayerContextTarget::Layer(_) => LAYER_ROWS
                .iter()
                .copied()
                .filter(|row| match row.action {
                    LayerContextAction::Copy
                    | LayerContextAction::CopyAs
                    | LayerContextAction::Paste
                    | LayerContextAction::PasteToReplace => rail,
                    LayerContextAction::BringToFront | LayerContextAction::SendToBack => can_stack,
                    LayerContextAction::GroupSelection => rail || can_group,
                    // TS `requireBoolean` rows (`layer-context-menu.tsx:35-57`).
                    LayerContextAction::BooleanUnion
                    | LayerContextAction::BooleanSubtract
                    | LayerContextAction::BooleanIntersect
                    | LayerContextAction::BooleanExclude => boolean_ok,
                    _ => true,
                })
                .collect(),
            LayerContextTarget::Page(_) => PAGE_ROWS.to_vec(),
        };
        // Stateful component slot — a reusable component / Ref
        // instance swaps "Create component" for the matching detach
        // row (TS layer menu parity, gated on the actual node).
        if let LayerContextTarget::Layer(id) = &menu.target {
            use jian_ops_schema::node::PenNode;
            let detach = match op_editor_core::walkers::find_node(state.active_children(), id) {
                Some(PenNode::Frame(f)) if f.reusable == Some(true) => Some(Row {
                    icon: Icon::Diamond,
                    action: LayerContextAction::DetachComponent,
                    label_key: "layerMenu.detachComponent",
                    destructive: false,
                }),
                Some(PenNode::Ref(_)) => Some(Row {
                    icon: Icon::Diamond,
                    action: LayerContextAction::DetachInstance,
                    label_key: "layerMenu.detachInstance",
                    destructive: false,
                }),
                _ => None,
            };
            if let Some(detach) = detach {
                if let Some(pos) = rows
                    .iter()
                    .position(|r| r.action == LayerContextAction::CreateComponent)
                {
                    rows[pos] = detach;
                }
            }
        }
        let theme = theme_for(ui);
        let can_copy = rail
            && matches!(&menu.target, LayerContextTarget::Layer(id)
                if super::layer_context_flow::can_copy_layer(state, id));
        let can_copy_as = rail
            && matches!(&menu.target, LayerContextTarget::Layer(id)
            if super::editor_menus::can_copy_layer_svg(state, id));
        let can_paste = can_copy
            && matches!(&menu.target, LayerContextTarget::Layer(id) if state.can_paste_layer_clipboard(id));
        let can_replace = can_copy
            && matches!(&menu.target, LayerContextTarget::Layer(id) if state.can_replace_layer_from_clipboard(id));
        Self {
            id: WidgetId::new(3000),
            theme: if rail {
                super::editor_menu_popup::palette(theme)
            } else {
                theme
            },
            state: menu,
            rows,
            rail,
            can_group,
            can_copy,
            can_copy_as,
            can_paste,
            can_replace,
            copy_open: ui.editor_menus.copy_as.open,
            copy_item_focused: ui.editor_menus.copy_as.item_focused.is_some(),
            key_row: if rail {
                ui.editor_menus.row_focus
            } else {
                None
            },
            alpha: now.filter(|_| rail).map_or(1.0, |now| {
                ui.editor_menus
                    .amount(MenuKind::Layer, now, ui.reduced_motion)
            }),
            locale: ui.effective_locale(),
        }
    }

    fn gap_before(&self, row: Row) -> f32 {
        if self.rail
            && matches!(
                row.action,
                LayerContextAction::BringToFront
                    | LayerContextAction::GroupSelection
                    | LayerContextAction::ToggleLock
                    | LayerContextAction::Delete
            )
        {
            GROUP_GAP
        } else {
            0.0
        }
    }

    fn height(&self) -> f32 {
        if self.rail {
            RAIL_ROW
        } else {
            ROW_HEIGHT
        }
    }

    fn pad(&self) -> f32 {
        if self.rail {
            RAIL_PAD
        } else {
            PAD_Y
        }
    }

    pub(super) fn row_rect(&self, index: usize) -> Rect {
        let panel = self.rect();
        let h = self.height();
        let y = panel.origin.y
            + self.pad()
            + index as f32 * h
            + self
                .rows
                .iter()
                .take(index + 1)
                .copied()
                .map(|row| self.gap_before(row))
                .sum::<f32>();
        Rect::xywh(panel.origin.x, y, panel.size.x, h)
    }

    pub(super) fn rows(
        &self,
    ) -> impl Iterator<Item = (LayerContextAction, &'static str, bool)> + '_ {
        self.rows.iter().map(|row| {
            (
                row.action,
                op_i18n::translate(self.locale, row.label_key),
                self.enabled(row.action),
            )
        })
    }

    fn enabled(&self, action: LayerContextAction) -> bool {
        match action {
            LayerContextAction::Copy => self.can_copy,
            LayerContextAction::CopyAs => self.can_copy_as,
            LayerContextAction::Paste => self.can_paste,
            LayerContextAction::PasteToReplace => self.can_replace,
            LayerContextAction::GroupSelection => !self.rail || self.can_group,
            _ => true,
        }
    }

    pub(super) fn copy_opener(&self) -> Option<usize> {
        self.can_copy_as
            .then(|| {
                self.rows
                    .iter()
                    .position(|row| row.action == LayerContextAction::CopyAs)
            })
            .flatten()
    }

    pub fn frame(&self) -> MenuFrame {
        let rect = self.rect();
        MenuFrame {
            rect,
            pivot: rect.origin + Point2D::new(0.0, if self.rail { 5.0 } else { 0.0 }),
            alpha: self.alpha,
        }
    }

    pub fn painted_rect(&self) -> Rect {
        self.frame().project(self.rect())
    }

    /// Row index the cursor is currently over. Returns None when
    /// outside the menu's interior. Same geometry as `hit_test`,
    /// kept separate so the host can wire it from `cursor_move`
    /// without committing an action.
    pub fn hovered_row_at(&self, point: Point2D) -> Option<usize> {
        match self.hit(point) {
            MenuHit::Row(index) if self.enabled(self.rows[index].action) => Some(index),
            _ => None,
        }
    }

    pub fn rect(&self) -> Rect {
        Rect {
            origin: Point2D::new(self.state.anchor_x, self.state.anchor_y),
            size: Point2D::new(
                if self.rail {
                    RAIL_WIDTH
                } else {
                    LAYER_CONTEXT_MENU_WIDTH
                },
                self.pad() * 2.0
                    + self.rows.len() as f32 * self.height()
                    + self
                        .rows
                        .iter()
                        .copied()
                        .map(|row| self.gap_before(row))
                        .sum::<f32>(),
            ),
        }
    }

    /// Hit-test the menu. None when the cursor's outside the menu
    /// (caller closes the menu silently).
    pub fn hit_test(&self, point: Point2D) -> Option<LayerContextAction> {
        match self.hit(point) {
            MenuHit::Row(idx) => self
                .rows
                .get(idx)
                .filter(|row| self.enabled(row.action))
                .map(|r| r.action),
            MenuHit::Inside | MenuHit::Outside => None,
        }
    }

    pub fn hit(&self, point: Point2D) -> MenuHit {
        let rect = self.rect();
        let point = self.frame().inverse(point);
        if !rect.contains(point) {
            return MenuHit::Outside;
        }
        (0..self.rows.len())
            .find(|&index| self.row_rect(index).contains(point))
            .map_or(MenuHit::Inside, MenuHit::Row)
    }

    fn paint_rail(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        cx.backend.fill_round_rect(rect, 8.0, self.theme.popover);
        cx.backend
            .stroke_round_rect(rect, 8.0, self.theme.border, 1.0);
        for (index, row) in self.rows.iter().copied().enumerate() {
            let slot = self.row_rect(index);
            if self.gap_before(row) != 0.0 {
                let y = slot.origin.y - GROUP_GAP * 0.5;
                cx.backend.stroke_line(
                    Point2D::new(rect.origin.x + 4.0, y),
                    Point2D::new(rect.origin.x + rect.size.x - 4.0, y),
                    self.theme.border,
                    1.0,
                );
            }
            let disclosure = row.action == LayerContextAction::CopyAs;
            let selected = !(disclosure && self.copy_item_focused)
                && (self.state.menu.hover == Some(index)
                    || self.key_row == Some(index)
                    || (disclosure && self.copy_open));
            if selected && self.enabled(row.action) {
                cx.backend.fill_round_rect(
                    Rect::xywh(
                        slot.origin.x + 4.0,
                        slot.origin.y,
                        slot.size.x - 8.0,
                        slot.size.y,
                    ),
                    if disclosure { 6.0 } else { 4.0 },
                    if disclosure {
                        self.theme.primary
                    } else {
                        self.theme.button_hover.with_alpha(0.12)
                    },
                );
            }
            let color = if row.destructive {
                self.theme.destructive
            } else if !self.enabled(row.action) {
                self.theme.muted_foreground.with_alpha(0.65)
            } else if disclosure && selected {
                self.theme.primary_foreground
            } else {
                self.theme.foreground
            };
            let name = op_i18n::translate(self.locale, row.label_key);
            let label = super::ai_chat_panel_footer::fit_footer_label(
                cx.backend,
                name,
                12.0,
                slot.size.x - if disclosure { 34.0 } else { 24.0 },
            );
            super::ai_chat_panel_controls::draw_label(
                cx,
                &label,
                12.0,
                color,
                slot.origin.x + 12.0,
                slot.origin.y + 18.0,
            );
            if disclosure {
                draw_icon(
                    cx.backend,
                    row.icon,
                    Point2D::new(slot.origin.x + slot.size.x - 26.0, slot.origin.y + 7.0),
                    14.0,
                    if selected && self.enabled(row.action) {
                        self.theme.primary_foreground.with_alpha(0.7)
                    } else {
                        self.theme.muted_foreground
                    },
                    1.5,
                );
            }
        }
    }
}

impl Widget for LayerContextMenu {
    fn id(&self) -> WidgetId {
        self.id
    }
    fn layout(&self, _cx: &LayoutCx) -> LayoutBox {
        LayoutBox { rect: self.rect() }
    }
    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        if self.rail {
            self.frame().paint(cx.backend, |backend| {
                self.paint_rail(&mut PaintCx { backend }, rect)
            });
            return;
        }
        cx.backend.fill_round_rect(rect, 8.0, self.theme.card);
        cx.backend
            .stroke_round_rect(rect, 8.0, self.theme.border, 1.0);
        let destructive_color = Color {
            r: 0.94,
            g: 0.32,
            b: 0.32,
            a: 1.0,
        };
        let mut y = rect.origin.y + PAD_Y;
        for (i, row) in self.rows.iter().enumerate() {
            let row_rect = Rect {
                origin: Point2D::new(rect.origin.x, y),
                size: Point2D::new(rect.size.x, ROW_HEIGHT),
            };
            if self.state.menu.hover == Some(i) {
                let hover_rect = Rect {
                    origin: Point2D::new(rect.origin.x + 4.0, y + 2.0),
                    size: Point2D::new(rect.size.x - 8.0, ROW_HEIGHT - 4.0),
                };
                cx.backend
                    .fill_round_rect(hover_rect, 4.0, self.theme.row_selected);
            }
            let fg = if row.destructive {
                destructive_color
            } else {
                self.theme.foreground
            };
            draw_icon(
                cx.backend,
                row.icon,
                Point2D::new(row_rect.origin.x + 14.0, row_rect.origin.y + 9.0),
                ICON_SIZE,
                fg,
                1.4,
            );
            let label = TextLayout::single_run(
                op_i18n::translate(self.locale, row.label_key),
                "system-ui",
                ROW_FONT,
                (fg).to_jian(),
                Point2D::new(0.0, 0.0),
            );
            cx.backend.draw_text(
                &label,
                Point2D::new(row_rect.origin.x + 40.0, row_rect.origin.y + 21.0),
            );
            y += ROW_HEIGHT;
        }
    }
    fn access_node(&self) -> accesskit::Node {
        let mut n = accesskit::Node::new(accesskit::Role::Menu);
        n.set_label(op_i18n::translate(self.locale, "a11y.layerContextMenu"));
        n
    }
}
