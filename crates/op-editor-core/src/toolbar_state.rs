//! Transient state shared by the editor rail and its search surfaces.

use crate::tool::Tool;
use jian_core::text_input::TextInputState;

#[path = "zoom_menu_motion.rs"]
mod zoom_menu_motion;
pub use zoom_menu_motion::{ZoomMenuMotion, ZoomMenuSample};

/// One-shot action a toolbar button can dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    Undo,
    Redo,
    ToggleVariablesPanel,
    ToggleDesignPanel,
    ToggleComments,
    ToggleSidebar,
    FindLayers,
    CommandPalette,
}

/// Which toolbar item the cursor is over. `None` on
/// `EditorUiState.toolbar_hover` = no hover wash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarHover {
    Tool(Tool),
    Action(ToolbarAction),
    /// The chevron below the last-used primitive.
    ShapeSlot,
    /// The chevron below the current selection tool.
    MoveTools,
}

/// Mutually exclusive navigation surfaces in the professional editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorNavigationView {
    Commands,
    Layers,
    Zoom,
}

#[derive(Debug, Default, Clone)]
enum PalettePhase {
    #[default]
    None,
    Entering(Option<u64>),
    Leaving {
        started: Option<u64>,
        from: f32,
    },
}

#[derive(Debug, Default, Clone)]
pub struct EditorNavigationState {
    pub view: Option<EditorNavigationView>,
    pub input: TextInputState,
    /// Index of the keyboard or pointer-highlighted result.
    pub active: usize,
    /// First displayed result (keyboard navigation keeps `active` visible).
    pub first: usize,
    /// Pixel scroll for the grouped Command Palette list.
    pub palette_scroll: f32,
    pub zoom_menu: ZoomMenuMotion,
    palette: PalettePhase,
}

impl EditorNavigationState {
    pub const PALETTE_MOTION_MS: u64 = 100;

    pub fn close(&mut self) {
        *self = Self::default();
    }

    pub fn toggle(&mut self, view: EditorNavigationView) {
        let already_open = self.view == Some(view);
        self.close();
        if !already_open {
            self.view = Some(view);
            if view == EditorNavigationView::Commands {
                self.palette = PalettePhase::Entering(None);
            } else if view == EditorNavigationView::Zoom {
                self.zoom_menu.open();
                self.active = usize::MAX;
            }
        }
    }

    pub fn reset_results(&mut self) {
        self.active = 0;
        self.first = 0;
        self.palette_scroll = 0.0;
    }

    /// End keyboard ownership immediately while the Palette or Zoom exits.
    /// Find Layers closes without a transition.
    pub fn dismiss(&mut self, now: u64, reduced: bool) {
        if self.view == Some(EditorNavigationView::Zoom) {
            self.view = None;
            self.zoom_menu.close(now, reduced);
            return;
        }
        if self.view == Some(EditorNavigationView::Commands) && !reduced {
            if let Some(from) = self
                .palette_opacity(now, false)
                .filter(|alpha| *alpha > 0.0)
            {
                self.view = None;
                self.palette = PalettePhase::Leaving {
                    started: None,
                    from,
                };
                return;
            }
        }
        self.close();
    }

    /// Start on the first frame, not on the input event. A delayed native or
    /// browser paint should not spend the visible ease before it mounts.
    pub fn begin_palette_frame(&mut self, now: u64, reduced: bool) {
        match &mut self.palette {
            PalettePhase::Entering(started) => {
                started.get_or_insert(now);
            }
            PalettePhase::Leaving { started, .. } => {
                let elapsed = now.saturating_sub(*started.get_or_insert(now));
                if reduced || elapsed >= Self::PALETTE_MOTION_MS {
                    self.close();
                }
            }
            PalettePhase::None => {}
        }
    }

    pub fn palette_opacity(&self, now: u64, reduced: bool) -> Option<f32> {
        let elapsed = |start: Option<u64>| now.saturating_sub(start.unwrap_or(now));
        match self.palette {
            PalettePhase::None => None,
            PalettePhase::Entering(_) if reduced => Some(1.0),
            PalettePhase::Entering(start) => Some(palette_ease(elapsed(start))),
            PalettePhase::Leaving { started, from } => {
                let elapsed = elapsed(started);
                (!reduced && elapsed < Self::PALETTE_MOTION_MS)
                    .then(|| from * (1.0 - palette_ease(elapsed)))
            }
        }
    }

    pub fn palette_deadline(&self, now: u64, reduced: bool) -> Option<u64> {
        let start = match self.palette {
            PalettePhase::None => return None,
            PalettePhase::Entering(start) | PalettePhase::Leaving { started: start, .. } => start,
        };
        let end = start.unwrap_or(now).saturating_add(Self::PALETTE_MOTION_MS);
        (!reduced && now < end).then(|| now.saturating_add(16).min(end))
    }
}

fn palette_ease(elapsed: u64) -> f32 {
    use jian_core::{action::services::Easing, motion::ease};
    let t = elapsed.min(EditorNavigationState::PALETTE_MOTION_MS) as f32
        / EditorNavigationState::PALETTE_MOTION_MS as f32;
    if t == 0.0 || t == 1.0 {
        t
    } else {
        ease(Easing::CubicBezier(0.0, 0.0, 0.2, 1.0), t)
    }
}

impl crate::editor_ui_state::EditorUiState {
    pub fn inspector_suppressed_by_chrome(&self) -> bool {
        !self.touch_chrome()
            && (self.property_panel_collapsed
                || self.editor_navigation.view == Some(EditorNavigationView::Layers))
    }
}
