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

#[path = "layer_context_rail_paint.rs"]
mod rail_paint;

pub const LAYER_CONTEXT_MENU_WIDTH: f32 = 168.0;
const ROW_HEIGHT: f32 = 32.0;
const PAD_Y: f32 = 6.0;
const ROW_FONT: f32 = 13.0;
const ICON_SIZE: f32 = 14.0;
const RAIL_WIDTH: f32 = 176.4375;
const CANVAS_WIDTH: f32 = 160.0;
const RAIL_ROW: f32 = 28.0;
const RAIL_PAD: f32 = 4.0;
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
    FlipHorizontal,
    FlipVertical,
    Delete,
    GroupSelection,
    FrameSelection,
    AddFlexLayout,
    DistributeHorizontal,
    DistributeVertical,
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
    LayerTools,
    Settings,
    // Blank canvas only.
    PasteHere,
    // Page-row actions
    RenamePage,
    DuplicatePage,
    MovePageUp,
    MovePageDown,
    DeletePage,
}

impl LayerContextAction {
    pub fn restores_context_focus(self) -> bool {
        matches!(
            self,
            Self::Copy
                | Self::Paste
                | Self::PasteHere
                | Self::PasteToReplace
                | Self::FrameSelection
                | Self::AddFlexLayout
                | Self::DistributeHorizontal
                | Self::DistributeVertical
                | Self::BringToFront
                | Self::SendToBack
                | Self::FlipHorizontal
                | Self::FlipVertical
                | Self::ToggleLock
                | Self::ToggleVisibility
        )
    }

    pub(super) fn disclosure(self) -> bool {
        matches!(self, Self::CopyAs | Self::LayerTools | Self::Settings)
    }

    pub(super) fn shortcut(self) -> Option<(&'static str, &'static str)> {
        // Front/Back do not have the stepwise bracket commands' semantics.
        // No shortcuts have been registered for the new flip/replace rows.
        match self {
            Self::Copy => Some(("⌘C", "Meta+C Control+C")),
            Self::Delete => Some(("⌫", "Backspace Delete")),
            Self::AddFlexLayout => Some(("⇧A", "Shift+A")),
            _ => None,
        }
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

impl Row {
    fn label(self, locale: op_editor_core::Locale) -> &'static str {
        use super::property_panel::shape_style::control_text;
        match self.action {
            LayerContextAction::DistributeHorizontal => {
                control_text(locale, "Distribute horizontally", "水平分布")
            }
            LayerContextAction::DistributeVertical => {
                control_text(locale, "Distribute vertically", "垂直分布")
            }
            _ => op_i18n::translate(locale, self.label_key),
        }
    }
}

const SETTINGS_ROW: Row = Row {
    icon: Icon::ChevronRight,
    action: LayerContextAction::Settings,
    label_key: "settings.title",
    destructive: false,
};

const PASTE_HERE_ROW: Row = Row {
    icon: Icon::Copy,
    action: LayerContextAction::PasteHere,
    label_key: "layerMenu.pasteHere",
    destructive: false,
};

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
        icon: Icon::ArrowUp,
        action: LayerContextAction::FlipHorizontal,
        label_key: "layerMenu.flipHorizontal",
        destructive: false,
    },
    Row {
        icon: Icon::ArrowDown,
        action: LayerContextAction::FlipVertical,
        label_key: "layerMenu.flipVertical",
        destructive: false,
    },
    Row {
        icon: Icon::Component,
        action: LayerContextAction::GroupSelection,
        label_key: "layerMenu.groupSelection",
        destructive: false,
    },
    Row {
        icon: Icon::Frame,
        action: LayerContextAction::FrameSelection,
        label_key: "layerMenu.frameSelection",
        destructive: false,
    },
    Row {
        icon: Icon::Frame,
        action: LayerContextAction::AddFlexLayout,
        label_key: "layerMenu.addFlexLayout",
        destructive: false,
    },
    Row {
        icon: Icon::DistributeH,
        action: LayerContextAction::DistributeHorizontal,
        label_key: "",
        destructive: false,
    },
    Row {
        icon: Icon::DistributeV,
        action: LayerContextAction::DistributeVertical,
        label_key: "",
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
    Row {
        icon: Icon::ChevronRight,
        action: LayerContextAction::LayerTools,
        label_key: "layerMenu.tools",
        destructive: false,
    },
    SETTINGS_ROW,
];

fn rail_group(action: LayerContextAction) -> u8 {
    use LayerContextAction as A;
    match action {
        A::Copy | A::CopyAs | A::Paste | A::PasteHere | A::PasteToReplace => 0,
        A::BringToFront | A::SendToBack => 1,
        A::GroupSelection
        | A::FrameSelection
        | A::AddFlexLayout
        | A::DistributeHorizontal
        | A::DistributeVertical
        | A::BooleanUnion
        | A::BooleanSubtract
        | A::BooleanIntersect
        | A::BooleanExclude => 2,
        A::CreateComponent | A::DetachComponent | A::DetachInstance => 3,
        A::FlipHorizontal | A::FlipVertical => 4,
        A::Delete => 5,
        A::LayerTools | A::Settings => 6,
        _ => unreachable!("non-rail action in a Layers menu"),
    }
}

pub(super) fn layer_tool_label(
    action: LayerContextAction,
    locale: op_editor_core::Locale,
) -> &'static str {
    let row = LAYER_ROWS
        .iter()
        .find(|row| row.action == action)
        .expect("existing Layers command");
    row.label(locale)
}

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
    can_frame: bool,
    can_add_flex: bool,
    key_row: Option<usize>,
    can_copy: bool,
    can_copy_as: bool,
    can_paste: bool,
    can_replace: bool,
    can_flip: bool,
    can_delete: bool,
    copy_item_focused: bool,
    tool_item_focused: bool,
    settings_item_focused: bool,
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
        let rail = ui.editor_menus.owns_context(&menu.target);
        let can_group = if rail {
            super::layer_context_flow::can_group_root_layers(state)
        } else {
            state.selection_count() > 1
        };
        let boolean_ok = super::align_toolbar::can_boolean_op(state);
        let distribute = matches!(&menu.target, LayerContextTarget::Layer(id) if state.selection.contains(id))
            && super::property_panel::move_alignment::distribution_available(state);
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
                    | LayerContextAction::PasteToReplace
                    | LayerContextAction::FlipHorizontal
                    | LayerContextAction::FlipVertical
                    | LayerContextAction::FrameSelection
                    | LayerContextAction::AddFlexLayout
                    | LayerContextAction::Settings
                    | LayerContextAction::LayerTools => rail,
                    LayerContextAction::RenameLayer
                    | LayerContextAction::Duplicate
                    | LayerContextAction::ToggleLock
                    | LayerContextAction::ToggleVisibility => !rail,
                    LayerContextAction::BringToFront | LayerContextAction::SendToBack => can_stack,
                    LayerContextAction::GroupSelection => rail || can_group,
                    LayerContextAction::DistributeHorizontal
                    | LayerContextAction::DistributeVertical => distribute,
                    // TS `requireBoolean` rows (`layer-context-menu.tsx:35-57`).
                    LayerContextAction::BooleanUnion
                    | LayerContextAction::BooleanSubtract
                    | LayerContextAction::BooleanIntersect
                    | LayerContextAction::BooleanExclude => boolean_ok,
                    _ => true,
                })
                .collect(),
            LayerContextTarget::Page(_) => PAGE_ROWS.to_vec(),
            LayerContextTarget::Canvas => vec![PASTE_HERE_ROW, SETTINGS_ROW],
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
        if rail {
            rows.sort_by_key(|row| rail_group(row.action));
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
        let can_frame = rail
            && matches!(&menu.target, LayerContextTarget::Layer(id) if state.can_frame_layer_selection(id));
        let can_add_flex = rail
            && matches!(&menu.target, LayerContextTarget::Layer(id) if super::layer_context_flow::can_add_flex(state, id));
        let can_flip = rail
            && matches!(&menu.target, LayerContextTarget::Layer(id) if super::layer_context_flow::can_flip_layer(state, id));
        let can_delete = !rail || super::layer_context_flow::can_delete_layers(state);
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
            can_frame,
            can_add_flex,
            can_copy,
            can_copy_as,
            can_paste,
            can_replace,
            can_flip,
            can_delete,
            copy_item_focused: ui.editor_menus.copy_as.item_focused.is_some(),
            tool_item_focused: ui.editor_menus.layer_tools.item_focused.is_some(),
            settings_item_focused: ui.editor_menus.context_settings.item_focused.is_some(),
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

    fn gap_before(&self, index: usize) -> f32 {
        if self.rail
            && index > 0
            && rail_group(self.rows[index - 1].action) != rail_group(self.rows[index].action)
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
            + (0..=index).map(|i| self.gap_before(i)).sum::<f32>();
        let inset = if self.rail { RAIL_PAD } else { 0.0 };
        Rect::xywh(panel.origin.x + inset, y, panel.size.x - 2.0 * inset, h)
    }

    pub(super) fn rows(
        &self,
    ) -> impl Iterator<Item = (LayerContextAction, &'static str, bool)> + '_ {
        self.rows
            .iter()
            .map(|row| (row.action, row.label(self.locale), self.enabled(row.action)))
    }

    fn enabled(&self, action: LayerContextAction) -> bool {
        match action {
            LayerContextAction::Copy => self.can_copy,
            LayerContextAction::CopyAs => self.can_copy_as,
            LayerContextAction::Paste => self.can_paste,
            LayerContextAction::PasteToReplace => self.can_replace,
            LayerContextAction::FlipHorizontal | LayerContextAction::FlipVertical => self.can_flip,
            LayerContextAction::Delete => self.can_delete,
            LayerContextAction::GroupSelection => !self.rail || self.can_group,
            LayerContextAction::FrameSelection => self.can_frame,
            LayerContextAction::AddFlexLayout => self.can_add_flex,
            _ => true,
        }
    }

    pub(super) fn copy_opener(&self) -> Option<usize> {
        self.opener(LayerContextAction::CopyAs)
    }

    pub(super) fn opener(&self, action: LayerContextAction) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.action == action && self.enabled(action))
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
                if self.state.target == LayerContextTarget::Canvas {
                    CANVAS_WIDTH
                } else if self.rail {
                    RAIL_WIDTH
                } else {
                    LAYER_CONTEXT_MENU_WIDTH
                },
                self.pad() * 2.0
                    + self.rows.len() as f32 * self.height()
                    + (0..self.rows.len())
                        .map(|i| self.gap_before(i))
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
            self.frame().paint_with_outset(cx.backend, 26.0, |backend| {
                rail_paint::paint(self, &mut PaintCx { backend }, rect)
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
                row.label(self.locale),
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
