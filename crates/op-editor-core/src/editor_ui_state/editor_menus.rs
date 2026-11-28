//! Transient state of the professional rail Primitives and Layers-row menus.

use super::editor_chrome_motion::bezier;
use super::EditorUiState;
use crate::{NodeId, Tool, ToolbarAction};

#[path = "layer_copy_menu.rs"]
mod copy_menu;
pub use copy_menu::{
    CopyAsFormat, CopyAsMenu, CopyAsPointer, LayerSubmenu, LayerSubmenuPointer,
    PendingLayerPngCopy, PendingLayerTextCopy, LAYER_PNG_COPY_SCALE,
};

pub const MENU_DURATION_MS: u64 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Primitives,
    Layer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuFocus {
    Primitives,
    MainShape,
    RailTool(Tool),
    RailAction(ToolbarAction),
    LayerRow(NodeId),
    Eye(NodeId),
}

#[derive(Debug, Clone, Copy)]
struct Transition {
    started: u64,
    from: f32,
    to: f32,
}

impl Transition {
    fn done(self, now: u64) -> bool {
        now.saturating_sub(self.started) >= MENU_DURATION_MS || self.from == self.to
    }

    fn amount(self, now: u64, reduced: bool) -> f32 {
        if reduced || self.done(now) {
            return self.to;
        }
        let t = now.saturating_sub(self.started) as f32 / MENU_DURATION_MS as f32;
        self.from + (self.to - self.from) * bezier(t, 0.4, 0.0, 0.2, 1.0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct EditorMenus {
    shape: Option<Transition>,
    layer: Option<Transition>,
    pub shape_shelf: bool,
    /// Only the Layers panel row entry has the R8 appearance and return target.
    pub layer_row: Option<NodeId>,
    // A document action may remove or hide the invoking row. Keep the
    // original rail anchor through exit, but return focus to a live row.
    layer_return_row: Option<NodeId>,
    pub copy_as: CopyAsMenu,
    pub layer_tools: LayerSubmenu<usize>,
    /// Set by a host with a real, supported PNG clipboard destination.
    pub layer_png_copy_available: bool,
    pub pending_layer_png_copy: Option<PendingLayerPngCopy>,
    pub pending_layer_text_copy: Option<PendingLayerTextCopy>,
    pub copy_feedback: super::layer_copy_feedback::CopyFeedback,
    pub row_focus: Option<usize>,
    pub shape_first: usize,
    pub returned_focus: Option<MenuFocus>,
    restore: bool,
}

impl EditorMenus {
    fn motion(&self, kind: MenuKind) -> Option<Transition> {
        match kind {
            MenuKind::Primitives => self.shape,
            MenuKind::Layer => self.layer,
        }
    }

    pub fn amount(&self, kind: MenuKind, now: u64, reduced: bool) -> f32 {
        self.motion(kind)
            .map_or(1.0, |track| track.amount(now, reduced))
    }

    pub fn closing(&self, kind: MenuKind) -> bool {
        self.motion(kind).is_some_and(|track| track.to == 0.0)
    }

    /// The existing paint scheduler supplies the clock for both roots.
    pub fn deadline(&self, now: u64) -> Option<u64> {
        self.shape
            .into_iter()
            .chain(self.layer)
            .map(|track| {
                track
                    .started
                    .saturating_add(MENU_DURATION_MS)
                    .min(now.saturating_add(16))
                    .max(now.saturating_add(1))
            })
            .chain(self.copy_as.deadline(now))
            .chain(self.layer_tools.deadline(now))
            .min()
    }

    fn set_motion(&mut self, kind: MenuKind, track: Option<Transition>) {
        match kind {
            MenuKind::Primitives => self.shape = track,
            MenuKind::Layer => self.layer = track,
        }
    }

    pub fn begin(&mut self, kind: MenuKind, now: u64, reduced: bool) {
        self.returned_focus = None;
        self.row_focus = None;
        self.restore = false;
        if kind == MenuKind::Primitives {
            self.shape_shelf = true;
            self.shape_first = 0;
        } else {
            self.copy_as = CopyAsMenu::default();
            self.layer_tools = LayerSubmenu::default();
            self.layer_return_row = None;
        }
        self.set_motion(
            kind,
            (!reduced).then_some(Transition {
                started: now,
                from: 0.0,
                to: 1.0,
            }),
        );
    }

    pub fn return_to_layer_row_on_dismissal(&mut self, id: NodeId) {
        self.layer_return_row = Some(id);
    }
}

/// Close only a covered R8 root. Legacy touch, page and canvas menus retain
/// their existing dismissal and no invented return target.
pub fn dismiss(ui: &mut EditorUiState, kind: MenuKind, restore: bool, now: u64) -> bool {
    let present = match kind {
        MenuKind::Primitives => {
            ui.shape_picker.open && ui.editor_menus.shape_shelf && !ui.touch_chrome()
        }
        MenuKind::Layer => ui.layer_context_menu.is_some() && ui.editor_menus.layer_row.is_some(),
    };
    if !present {
        return false;
    }
    let menus = &mut ui.editor_menus;
    if kind == MenuKind::Layer {
        menus.copy_as.close(now, ui.reduced_motion);
        menus.layer_tools.close(now, ui.reduced_motion);
    }
    if !menus.closing(kind) {
        let from = menus.amount(kind, now, ui.reduced_motion);
        menus.restore = restore;
        menus.set_motion(
            kind,
            Some(Transition {
                started: now,
                from,
                to: 0.0,
            }),
        );
    }
    tick(ui, now);
    true
}

pub fn tick(ui: &mut EditorUiState, now: u64) {
    let menus = &mut ui.editor_menus;
    menus.copy_feedback.tick(now, ui.reduced_motion);
    if !ui.shape_picker.open {
        menus.shape = None;
        menus.shape_shelf = false;
    }
    if ui.layer_context_menu.is_none() {
        menus.layer = None;
        menus.layer_row = None;
        menus.layer_return_row = None;
    }
    if menus.layer_row.is_none() || ui.layer_context_menu.is_none() {
        menus.copy_as = CopyAsMenu::default();
        menus.layer_tools = LayerSubmenu::default();
    } else {
        let copy_left = menus.copy_as.tick(now, ui.reduced_motion);
        let tools_left = menus.layer_tools.tick(now, ui.reduced_motion);
        if (copy_left || tools_left)
            && !menus.copy_as.open
            && !menus.layer_tools.open
            && !menus.copy_as.hovering_opener()
            && !menus.layer_tools.hovering_opener()
            && ui
                .layer_context_menu
                .as_ref()
                .is_none_or(|menu| menu.menu.hover.is_none())
        {
            menus.row_focus = None;
        }
    }
    for kind in [MenuKind::Primitives, MenuKind::Layer] {
        let Some(track) = menus
            .motion(kind)
            .filter(|t| ui.reduced_motion || t.done(now))
        else {
            continue;
        };
        menus.set_motion(kind, None);
        if track.to != 0.0 {
            continue;
        }
        let target = match kind {
            MenuKind::Primitives => {
                ui.shape_picker.open = false;
                menus.shape_shelf = false;
                ui.shape_picker.hover = None;
                ui.shape_picker.pressed = None;
                Some(MenuFocus::Primitives)
            }
            MenuKind::Layer => {
                ui.layer_context_menu = None;
                menus.copy_as = CopyAsMenu::default();
                menus.layer_tools = LayerSubmenu::default();
                menus
                    .layer_return_row
                    .take()
                    .or(menus.layer_row.take())
                    .map(MenuFocus::LayerRow)
            }
        };
        menus.row_focus = None;
        menus.returned_focus = if menus.restore { target } else { None };
        menus.restore = false;
    }
}
