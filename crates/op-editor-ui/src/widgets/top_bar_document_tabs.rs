//! Stable desktop document-strip geometry. Text is fit inside these bounds
//! at paint time, so native pointer, window drag, and AX use the same targets.

use super::top_bar::{DocumentTabOverflow, TopBar, TopBarHit, ICON_BUTTON};
use super::top_bar_geometry::estimated_text_width;
use super::top_bar_title::{elide_filename_to_width, FILE_LABEL_SIZE};
use crate::{Point2D, Rect};
use op_editor_core::editor_ui_state::{
    document_tabs::{DocumentTab, DocumentTabId, DocumentTabStrip},
    EditorUiState, FileAction,
};
use op_editor_core::TopBarButton as B;

const GAP: f32 = 3.0;
const MIN_TAB_WIDTH: f32 = 60.0;
const MAX_TAB_WIDTH: f32 = 220.0;
const MIN_GIT_WIDTH: f32 = 20.0;
const MAX_GIT_LABEL_WIDTH: f32 = 96.0;
const TAB_WIDTH_BEFORE_GIT_LABEL: f32 = 108.0;
const MORE_WIDTH: f32 = 22.0;
const CLOSE_WIDTH: f32 = 19.0;
pub(super) const TITLE_PAD: f32 = 6.0;
const DIRTY_SPAN: f32 = 7.0;

pub(crate) struct PlacedDocumentTab<'a> {
    pub document: &'a DocumentTab,
    pub active: bool,
    pub bounds: Rect,
    pub activate: Rect,
    pub close: Rect,
    pub title: Rect,
}

pub(crate) struct DocumentTabsLayout<'a> {
    pub tabs: Vec<PlacedDocumentTab<'a>>,
    pub overflow: Option<(Rect, DocumentTabOverflow)>,
    pub new_file: Option<Rect>,
    pub git: Option<Rect>,
}

impl DocumentTabsLayout<'_> {
    pub(super) fn button_rect(&self, button: B) -> Option<Rect> {
        match button {
            B::ActivateDocumentTab(id) => self.tab(id).map(|tab| tab.activate),
            B::CloseDocumentTab(id) => self.tab(id).map(|tab| tab.close),
            B::MoreDocumentTabs => self.overflow.map(|(rect, _)| rect),
            B::NewFile => self.new_file,
            B::ToggleGitPanel => self.git,
            _ => None,
        }
    }

    pub(super) fn hit_test(&self, point: Point2D) -> Option<TopBarHit> {
        for tab in &self.tabs {
            if tab.close.contains(point) {
                return Some(TopBarHit::CloseDocumentTab(tab.document.id));
            }
            if tab.activate.contains(point) {
                return Some(TopBarHit::ActivateDocumentTab(tab.document.id));
            }
        }
        if let Some((_, action)) = self.overflow.filter(|(rect, _)| rect.contains(point)) {
            return Some(TopBarHit::MoreDocumentTabs(action));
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
    pub(crate) fn document_tabs_layout(&self, top: Rect) -> Option<DocumentTabsLayout<'_>> {
        let strip = self.document_tabs.as_ref()?;
        let slot = self.file_title_slot(top, 4.0);
        let active = strip.tabs.iter().position(|tab| tab.id == strip.active);
        let total = active.map_or(0, |_| strip.tabs.len());
        let new_width = if self.new_file_visible() && slot.size.x >= ICON_BUTTON + GAP {
            ICON_BUTTON
        } else {
            0.0
        };
        let available = slot.size.x - span(new_width);
        // When possible, leave room for an inactive tab alongside the active
        // tab. Git keeps its action at icon size before its branch label.
        let more_span = span(MORE_WIDTH);
        let two_tabs = min_tab_span(total.min(2)) + if total > 2 { more_span } else { 0.0 };
        let primary_budget = if available >= two_tabs {
            two_tabs
        } else {
            min_tab_span(total.min(1)) + if total > 1 { more_span } else { 0.0 }
        };
        let branch_width = self.git_branch.as_deref().map_or(0.0, |branch| {
            (6.0 + estimated_text_width(branch, 11.0)).min(MAX_GIT_LABEL_WIDTH)
        });
        let detail = (available - total as f32 * TAB_WIDTH_BEFORE_GIT_LABEL - span(ICON_BUTTON))
            .clamp(0.0, branch_width);
        let git_width = (ICON_BUTTON + detail).min(available - primary_budget - GAP);
        let git_width = if total > 0 && git_width >= MIN_GIT_WIDTH {
            git_width
        } else {
            0.0
        };
        let group_width = available - span(git_width);
        let has_overflow = total > 1 && total > capacity(group_width);
        let tab_space = (group_width - if has_overflow { more_span } else { 0.0 }).max(0.0);
        let (indices, overflow_action) = if let Some(active) = active {
            visible_tabs(
                strip,
                active,
                capacity(tab_space).max(1),
                self.document_tab_page_start,
            )
        } else {
            (Vec::new(), None)
        };

        let mut x = slot.origin.x;
        let tabs = place_tabs(strip, &indices, slot, tab_space, &mut x);
        // Keep the overflow affordance in the same place on each page,
        // independent of the lengths of the titles revealed by the click.
        let overflow = overflow_action.and_then(|action| {
            (group_width >= more_span).then(|| {
                x = slot.origin.x + tab_space;
                (place_action(slot, MORE_WIDTH, &mut x), action)
            })
        });
        let new_file = (new_width > 0.0).then(|| place_action(slot, new_width, &mut x));
        let git = (git_width > 0.0).then(|| place_action(slot, git_width, &mut x));
        Some(DocumentTabsLayout {
            tabs,
            overflow,
            new_file,
            git,
        })
    }
}

fn min_tab_span(count: usize) -> f32 {
    count as f32 * MIN_TAB_WIDTH + count.saturating_sub(1) as f32 * GAP
}

fn capacity(width: f32) -> usize {
    ((width + GAP) / (MIN_TAB_WIDTH + GAP)).floor() as usize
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

fn visible_tabs(
    strip: &DocumentTabStrip,
    active: usize,
    capacity: usize,
    page_start: Option<DocumentTabId>,
) -> (Vec<usize>, Option<DocumentTabOverflow>) {
    let count = strip.tabs.len();
    if capacity >= count {
        return ((0..count).collect(), None);
    }
    if capacity == 1 {
        return (
            vec![active],
            Some(DocumentTabOverflow::Activate(
                strip.tabs[(active + 1) % count].id,
            )),
        );
    }
    let inactive: Vec<_> = (0..count).filter(|&index| index != active).collect();
    let start = page_start
        .and_then(|id| {
            inactive
                .iter()
                .position(|&index| strip.tabs[index].id == id)
        })
        .unwrap_or(0);
    let page_len = capacity - 1;
    let mut indices = vec![active];
    indices.extend((0..page_len).map(|offset| inactive[(start + offset) % inactive.len()]));
    indices.sort_unstable();
    let next = strip.tabs[inactive[(start + page_len) % inactive.len()]].id;
    (indices, Some(DocumentTabOverflow::PageFrom(next)))
}

fn place_tabs<'a>(
    strip: &'a DocumentTabStrip,
    indices: &[usize],
    slot: Rect,
    budget: f32,
    x: &mut f32,
) -> Vec<PlacedDocumentTab<'a>> {
    // In an exceptionally narrow viewport retain a usable close hit target
    // and title for the active document as long as they physically fit.
    if budget < CLOSE_WIDTH + TITLE_PAD * 2.0 + FILE_LABEL_SIZE {
        return Vec::new();
    }
    let ideal: Vec<_> = indices
        .iter()
        .map(|&index| {
            let doc = &strip.tabs[index];
            (estimated_text_width(&doc.title, FILE_LABEL_SIZE)
                + CLOSE_WIDTH
                + 2.0 * TITLE_PAD
                + if doc.edited { DIRTY_SPAN } else { 0.0 })
            .clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH)
        })
        .collect();
    let minimum = min_tab_span(indices.len());
    let extra = ideal.iter().sum::<f32>() - MIN_TAB_WIDTH * indices.len() as f32;
    let fraction = ((budget - minimum) / extra.max(1.0)).clamp(0.0, 1.0);
    indices
        .iter()
        .zip(ideal)
        .enumerate()
        .map(|(position, (&index, desired))| {
            if position > 0 {
                *x += GAP;
            }
            let document = &strip.tabs[index];
            let width = (MIN_TAB_WIDTH + (desired - MIN_TAB_WIDTH) * fraction).min(budget);
            let bounds = TopBar::centered_button(slot, *x, width);
            *x += width;
            let activate = Rect::xywh(
                bounds.origin.x,
                bounds.origin.y,
                width - CLOSE_WIDTH,
                bounds.size.y,
            );
            let close = Rect::xywh(
                *x - CLOSE_WIDTH,
                bounds.origin.y,
                CLOSE_WIDTH,
                bounds.size.y,
            );
            let inset = TITLE_PAD + if document.edited { DIRTY_SPAN } else { 0.0 };
            let title = Rect::xywh(
                bounds.origin.x + inset,
                bounds.origin.y,
                (activate.size.x - inset - 2.0).max(0.0),
                bounds.size.y,
            );
            PlacedDocumentTab {
                document,
                active: document.id == strip.active,
                bounds,
                activate,
                close,
                title,
            }
        })
        .collect()
}

pub(super) fn caption(title: &str, width: f32, mut measure: impl FnMut(&str) -> f32) -> String {
    let elided = elide_filename_to_width(title, width, &mut measure);
    // If a narrow tab can't fit both a stem and the extension, keep the
    // identifying prefix rather than rendering every file as "….op".
    if elided.starts_with('…') && !title.starts_with('…') {
        crate::util::ellipsize_to_width(title, width, measure)
    } else {
        elided
    }
}

pub(super) fn apply_hit(ui: &mut EditorUiState, hit: TopBarHit) {
    match hit {
        TopBarHit::ActivateDocumentTab(id)
        | TopBarHit::MoreDocumentTabs(DocumentTabOverflow::Activate(id)) => {
            if ui.home.dashboard.interactive() {
                ui.home.dashboard.leave_for_action();
            }
            ui.pending_file_action = Some(FileAction::ActivateDocumentTab(id));
        }
        TopBarHit::CloseDocumentTab(id) => {
            ui.pending_file_action = Some(FileAction::CloseDocumentTab(id));
        }
        TopBarHit::MoreDocumentTabs(DocumentTabOverflow::PageFrom(id)) => {
            ui.document_tab_page_start = Some(id);
        }
        _ => unreachable!("not a document tab hit"),
    }
}
