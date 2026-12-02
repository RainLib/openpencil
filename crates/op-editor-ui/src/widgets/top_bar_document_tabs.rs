//! Native document tab geometry shared by paint, pointer and accessibility.

use super::top_bar::{TopBar, TopBarHit, ICON_BUTTON};
use super::top_bar_geometry::estimated_text_width;
use super::top_bar_title::{elide_filename_to_width, FILE_LABEL_SIZE};
use crate::{Point2D, Rect};
use jian_core::scroll::ScrollState;
use op_editor_core::editor_ui_state::{
    document_tabs::{DocumentTab, DocumentTabDragPreview, DocumentTabId},
    EditorUiState, FileAction,
};
use op_editor_core::TopBarButton as B;

const GAP: f32 = 2.0;
const TAB_MIN: f32 = 96.0;
const TAB_MAX: f32 = 200.0;
const MIN_GIT_WIDTH: f32 = 20.0;
const MAX_GIT_LABEL_WIDTH: f32 = 96.0;
const CLOSE_WIDTH: f32 = 24.0;
const LABEL_START: f32 = 27.0;
const DRAG_THRESHOLD: f32 = 4.0;

pub(crate) struct PlacedDocumentTab<'a> {
    pub document: &'a DocumentTab,
    pub active: bool,
    pub bounds: Rect,
    pub activate: Rect,
    pub close: Rect,
    pub title: Rect,
    pub(super) close_icon_bounds: Rect,
    slot_bounds: Rect,
}

pub(crate) struct DocumentTabsLayout<'a> {
    pub tabs: Vec<PlacedDocumentTab<'a>>,
    pub viewport: Rect,
    pub new_file: Option<Rect>,
    pub git: Option<Rect>,
    pub(super) floating: Option<DocumentTabId>,
    content_width: f32,
    scroll: ScrollState,
}

impl DocumentTabsLayout<'_> {
    pub(super) fn button_rect(&self, button: B) -> Option<Rect> {
        match button {
            B::ActivateDocumentTab(id) => Some(self.tab(id)?.activate),
            B::CloseDocumentTab(id) => Some(self.tab(id)?.close),
            B::NewFile => self.new_file,
            B::ToggleGitPanel => self.git,
            _ => None,
        }
        .filter(|rect| rect.size.x > 0.0)
    }

    pub(super) fn hit_test(&self, point: Point2D) -> Option<TopBarHit> {
        // Hit the floating tab first, then walk the other tabs back to
        // front. Their presented bounds can overlap during a transition.
        for tab in self.floating.and_then(|id| self.tab(id)).into_iter().chain(
            self.tabs
                .iter()
                .rev()
                .filter(|tab| Some(tab.document.id) != self.floating),
        ) {
            if tab.close.size.x > 0.0 && tab.close.contains(point) {
                return Some(TopBarHit::CloseDocumentTab(tab.document.id));
            }
            if tab.activate.size.x > 0.0 && tab.activate.contains(point) {
                return Some(TopBarHit::ActivateDocumentTab(tab.document.id));
            }
        }
        if self.new_file.is_some_and(|rect| rect.contains(point)) {
            return Some(TopBarHit::NewFile);
        }
        self.git
            .is_some_and(|rect| rect.contains(point))
            .then_some(TopBarHit::ToggleGitPanel)
    }

    fn tab(&self, id: DocumentTabId) -> Option<&PlacedDocumentTab<'_>> {
        self.tabs.iter().find(|tab| tab.document.id == id)
    }
}

impl TopBar {
    pub(super) fn document_tabs_preferred_width(&self) -> Option<f32> {
        let strip = self
            .document_tabs
            .as_ref()
            .filter(|strip| !strip.tabs.is_empty())?;
        Some(
            strip.tabs.iter().map(tab_width).sum::<f32>()
                + GAP * strip.tabs.len().saturating_sub(1) as f32,
        )
    }

    pub(crate) fn document_tabs_layout(&self, top: Rect) -> Option<DocumentTabsLayout<'_>> {
        let strip = self.document_tabs.as_ref()?;
        if strip.tabs.is_empty() || !self.file_controls_visible() {
            return None;
        }
        let slot = self.file_title_slot(top, 4.0);
        let new_width = if self.new_file_visible() && slot.size.x >= ICON_BUTTON + GAP {
            ICON_BUTTON
        } else {
            0.0
        };
        let available = slot.size.x - span(new_width);
        let widths: Vec<_> = strip.tabs.iter().map(tab_width).collect();
        // Sum at higher precision so reordering cannot shift the aperture or
        // the fixed file actions through f32 summation order.
        let content_width = (widths.iter().map(|&width| f64::from(width)).sum::<f64>()
            + f64::from(GAP) * widths.len().saturating_sub(1) as f64)
            as f32;
        // The project Git action belongs to OpenPencil. Preserve it when at
        // least one tab still fits, but never let it occupy the scroll strip.
        let git_label = self.git_branch.as_deref().map_or(0.0, |label| {
            (6.0 + estimated_text_width(label, 11.0)).min(MAX_GIT_LABEL_WIDTH)
        });
        let git_detail = (available - content_width - span(ICON_BUTTON)).clamp(0.0, git_label);
        let git_width = (ICON_BUTTON + git_detail).min(available - TAB_MIN - GAP);
        let git_width = if git_width >= MIN_GIT_WIDTH {
            git_width
        } else {
            0.0
        };
        let viewport_width = (available - span(git_width)).min(content_width).max(0.0);
        let viewport = Self::centered_button(slot, slot.origin.x, viewport_width);
        let mut scroll = ScrollState {
            offset: self.document_tab_scroll_x,
        };
        scroll.clamp(content_width, viewport_width);
        let mut x = slot.origin.x - scroll.offset;
        let presentation = self.document_tab_presentation.as_ref();
        let tabs = strip
            .tabs
            .iter()
            .zip(widths)
            .map(|(document, width)| {
                let slot_bounds = Self::centered_button(slot, x, width);
                let presented_x = x + presentation
                    .and_then(|motion| motion.offsets.iter().find(|(id, _)| *id == document.id))
                    .map_or(0.0, |(_, offset)| *offset);
                let bounds = Self::centered_button(slot, presented_x, width);
                let activate = Self::centered_button(slot, presented_x, width - CLOSE_WIDTH);
                let close = Self::centered_button(slot, end(activate), CLOSE_WIDTH);
                let title = Self::centered_button(
                    slot,
                    presented_x + LABEL_START,
                    width - LABEL_START - CLOSE_WIDTH,
                );
                x += width + GAP;
                PlacedDocumentTab {
                    document,
                    active: strip.active == document.id,
                    bounds,
                    activate: clip(activate, viewport),
                    close: clip(close, viewport),
                    title,
                    close_icon_bounds: close,
                    slot_bounds,
                }
            })
            .collect();
        let mut x = end(viewport);
        let new_file = (new_width > 0.0).then(|| place_action(slot, new_width, &mut x));
        let git = (git_width > 0.0).then(|| place_action(slot, git_width, &mut x));
        Some(DocumentTabsLayout {
            tabs,
            viewport,
            new_file,
            git,
            floating: presentation.map(|motion| motion.floating),
            content_width,
            scroll,
        })
    }

    /// The rail owns the wheel as long as the pointer is over its aperture,
    /// even at the ends. Native wheel axes are normalized by the window host.
    pub fn scroll_document_tabs(&self, top: Rect, point: Point2D, delta: f32) -> Option<f32> {
        let layout = self.document_tabs_layout(top)?;
        if layout.viewport.size.x == 0.0 || !layout.viewport.contains(point) {
            return None;
        }
        let mut scroll = layout.scroll;
        if delta.is_finite() {
            scroll.scroll_by(delta, layout.content_width, layout.viewport.size.x);
        }
        Some(scroll.offset)
    }

    pub fn document_tab_scroll_target(&self, top: Rect, id: DocumentTabId) -> Option<f32> {
        self.document_tab_button_scroll_target(top, B::ActivateDocumentTab(id))
    }

    pub fn document_tab_button_scroll_target(&self, top: Rect, button: B) -> Option<f32> {
        let layout = self.document_tabs_layout(top)?;
        let width = layout.viewport.size.x;
        let bounds = match button {
            B::ActivateDocumentTab(id) => layout.tab(id)?.bounds,
            B::CloseDocumentTab(id) => {
                let tab = layout.tab(id)?;
                if tab.bounds.size.x <= width {
                    tab.bounds
                } else {
                    tab.close_icon_bounds
                }
            }
            _ => return None,
        };
        let start = bounds.origin.x - layout.viewport.origin.x + layout.scroll.offset;
        let mut scroll = layout.scroll;
        if bounds.size.x > width {
            scroll.offset = start;
        } else {
            scroll.reveal(start, start + bounds.size.x, width);
        }
        scroll.clamp(layout.content_width, width);
        Some(scroll.offset)
    }

    pub fn begin_document_tab_drag(
        &self,
        top: Rect,
        id: DocumentTabId,
        x: f32,
    ) -> Option<DocumentTabDrag> {
        let layout = self.document_tabs_layout(top)?;
        if layout.floating.is_some() || layout.viewport.size.x <= 0.0 {
            return None;
        }
        let from = layout.tabs.iter().position(|tab| tab.document.id == id)?;
        let gap = layout.tabs.get(1).map_or(0.0, |second| {
            second.slot_bounds.origin.x - end(layout.tabs[0].slot_bounds)
        });
        Some(DocumentTabDrag {
            from,
            start_x: x,
            start_scroll: layout.scroll.offset,
            viewport: layout.viewport,
            gap,
            items: layout
                .tabs
                .iter()
                .map(|tab| {
                    (
                        tab.document.id,
                        tab.slot_bounds.origin.x,
                        tab.slot_bounds.size.x,
                    )
                })
                .collect(),
            dragging: false,
        })
    }

    /// Scrolling translates the whole row and does not invalidate the captured
    /// slots. An aperture, order or measured width change does.
    pub fn document_tab_drag_scroll(&self, top: Rect, drag: &DocumentTabDrag) -> Option<f32> {
        let layout = self.document_tabs_layout(top)?;
        (layout.viewport == drag.viewport
            && layout
                .tabs
                .iter()
                .map(|tab| (tab.document.id, tab.slot_bounds.size.x))
                .eq(drag.items.iter().map(|&(id, _, width)| (id, width))))
        .then_some(layout.scroll.offset)
    }
}

/// Capture the horizontal tab slots at press, before activation can swap the
/// visible document. Widths and gap are from the same layout as the paint,
/// before clipping, and expressed in the pointer's press-time coordinate space.
pub struct DocumentTabDrag {
    from: usize,
    start_x: f32,
    start_scroll: f32,
    viewport: Rect,
    gap: f32,
    items: Vec<(DocumentTabId, f32, f32)>,
    dragging: bool,
}

impl DocumentTabDrag {
    pub fn id(&self) -> DocumentTabId {
        self.items[self.from].0
    }

    pub fn matches(&self, ids: impl Iterator<Item = DocumentTabId>) -> bool {
        self.items.iter().map(|item| item.0).eq(ids)
    }

    pub fn update(&mut self, x: f32, scroll_x: f32) -> Option<DocumentTabDragPreview> {
        let (id, left, width) = self.items[self.from];
        let pointer_delta = x - self.start_x;
        if !pointer_delta.is_finite() || (!self.dragging && pointer_delta.abs() < DRAG_THRESHOLD) {
            return None;
        }
        self.dragging = true;
        let &(_, last_x, last_width) = self.items.last()?;
        let delta_x = (pointer_delta + scroll_x - self.start_scroll)
            .clamp(self.items[0].1 - left, last_x + last_width - left - width);
        let target_index = self
            .items
            .iter()
            .enumerate()
            .filter(|(i, (_, x, w))| {
                let middle = x + w / 2.0;
                (*i < self.from && middle < left + delta_x)
                    || (*i > self.from && middle <= left + delta_x + width)
            })
            .count();
        Some(DocumentTabDragPreview {
            id,
            target_index,
            delta_x,
        })
    }

    /// Displacement from each original slot to its position in the candidate
    /// order. In particular the dragged item moves by the widths of the
    /// crossed neighbors, not by a fixed tab width or its clipped visible span.
    pub fn target_offsets(&self, to: usize) -> impl Iterator<Item = (DocumentTabId, f32)> + '_ {
        let (_, left, width) = self.items[self.from];
        let (_, target_left, target_width) = self.items[to];
        let dragged_offset = if to > self.from {
            target_left + target_width - width - left
        } else {
            target_left - left
        };
        let neighbor_offset = width + self.gap;
        self.items.iter().enumerate().map(move |(i, &(id, _, _))| {
            let dx = if i == self.from {
                dragged_offset
            } else if self.from < i && i <= to {
                -neighbor_offset
            } else if to <= i && i < self.from {
                neighbor_offset
            } else {
                0.0
            };
            (id, dx)
        })
    }
}

fn tab_width(tab: &DocumentTab) -> f32 {
    (estimated_text_width(&tab.title, FILE_LABEL_SIZE) + LABEL_START + CLOSE_WIDTH - 8.0)
        .clamp(TAB_MIN, TAB_MAX)
}

fn end(rect: Rect) -> f32 {
    rect.origin.x + rect.size.x
}

fn clip(rect: Rect, viewport: Rect) -> Rect {
    let start = rect.origin.x.clamp(viewport.origin.x, end(viewport));
    let end = end(rect).clamp(viewport.origin.x, end(viewport));
    Rect::xywh(start, rect.origin.y, end - start, rect.size.y)
}

fn span(width: f32) -> f32 {
    if width > 0.0 {
        width + GAP
    } else {
        0.0
    }
}

fn place_action(slot: Rect, width: f32, x: &mut f32) -> Rect {
    *x += GAP;
    let rect = TopBar::centered_button(slot, *x, width);
    *x += width;
    rect
}

pub(super) fn caption(title: &str, width: f32, mut measure: impl FnMut(&str) -> f32) -> String {
    let elided = elide_filename_to_width(title, width, &mut measure);
    if elided.starts_with('…') && !title.starts_with('…') {
        crate::util::ellipsize_to_width(title, width, measure)
    } else {
        elided
    }
}

pub(super) fn apply_hit(ui: &mut EditorUiState, hit: TopBarHit) {
    match hit {
        TopBarHit::ActivateDocumentTab(id) => {
            if ui.home.dashboard.interactive() {
                ui.home.dashboard.leave_for_action();
            }
            ui.pending_file_action = Some(FileAction::ActivateDocumentTab(id));
        }
        TopBarHit::CloseDocumentTab(id) => {
            ui.pending_file_action = Some(FileAction::CloseDocumentTab(id));
        }
        _ => unreachable!("not a document tab hit"),
    }
}
