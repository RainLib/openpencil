//! Bounded single-document strip. The editor has one live document; recent
//! files are not inactive tabs. Geometry reserves space for the real New and
//! Git actions before measuring/eliding the title and its edit marker.

use super::top_bar_geometry::estimated_text_width;
use crate::widgets::top_bar::*;
use crate::{Color, Rect};
use op_editor_core::ThemeMode;

pub(super) const FILE_LABEL_SIZE: f32 = 13.0;
pub(super) const FILE_STATUS_SIZE: f32 = 12.0;
const TITLE_SIDE_GAP: f32 = 8.0;
const TITLE_PAD: f32 = 10.0;
const TITLE_MAX: f32 = 264.0;
const EDITED_GAP: f32 = 6.0;
const BUTTON_GAP: f32 = 4.0;
const GIT_EXTRA_MAX: f32 = 96.0;
const MIN_LABEL_WITH_GIT: f32 = 116.0;

#[derive(Debug, Clone)]
pub(super) struct TopBarTitleLayout {
    pub file_name: String,
    pub file_x: f32,
    pub file_rect: Option<Rect>,
    pub edited_x: Option<f32>,
    pub edited_width: f32,
    pub new_file_rect: Option<Rect>,
    pub git_rect: Option<Rect>,
    pub slot: Rect,
}

impl TopBar {
    pub(super) fn single_title_preferred_width(&self) -> f32 {
        let status = if self.edited {
            EDITED_GAP + estimated_text_width(self.label_edited, FILE_STATUS_SIZE)
        } else {
            0.0
        };
        (2.0 * TITLE_PAD + status + estimated_text_width(&self.file_name, FILE_LABEL_SIZE))
            .clamp(MIN_LABEL_WITH_GIT, TITLE_MAX)
    }

    pub(super) fn title_divider_rect(&self, top: Rect) -> Rect {
        let home = self.home_button_rect(top);
        Rect::xywh(
            home.origin.x + home.size.x + 2.0,
            home.origin.y + (home.size.y - DIVIDER_H) / 2.0,
            DIVIDER_W,
            DIVIDER_H,
        )
    }

    pub(super) fn file_title_ink(&self) -> Color {
        match self.theme_mode {
            ThemeMode::Dark => Color::rgb_u8(224, 224, 227),
            ThemeMode::Light => Color::rgb_u8(2, 2, 2),
        }
    }

    pub(super) fn file_status_ink(&self) -> Color {
        match self.theme_mode {
            ThemeMode::Dark => Color::rgb_u8(161, 161, 170),
            ThemeMode::Light => Color::rgb_u8(113, 113, 122),
        }
    }

    pub(super) fn file_title_slot(&self, top: Rect, gap: f32) -> Rect {
        let files = self.workspace_bars(top).files;
        let divider = self.title_divider_rect(top);
        let slot_left = divider.origin.x + divider.size.x + gap;
        let slot_right = self
            .import_button_rect(top)
            .origin
            .x
            .min(files.origin.x + files.size.x)
            - gap;
        let slot_width = if self.file_controls_visible() {
            (slot_right - slot_left).max(0.0)
        } else {
            0.0
        };
        Rect::xywh(slot_left, files.origin.y, slot_width, files.size.y)
    }

    pub(super) fn title_layout(
        &self,
        top: Rect,
        mut measure: impl FnMut(&str, f32) -> f32,
    ) -> TopBarTitleLayout {
        let slot = self.file_title_slot(top, TITLE_SIDE_GAP);
        let slot_left = slot.origin.x;
        let slot_width = slot.size.x;

        let show_new = self.new_file_visible() && slot_width >= ICON_BUTTON + BUTTON_GAP;
        let new_span = if show_new {
            ICON_BUTTON + BUTTON_GAP
        } else {
            0.0
        };
        let desired_branch = self.git_branch.as_deref().map_or(0.0, |branch| {
            (6.0 + estimated_text_width(branch, 11.0)).min(GIT_EXTRA_MAX)
        });
        let spare_branch = slot_width - new_span - MIN_LABEL_WITH_GIT - BUTTON_GAP - ICON_BUTTON;
        let branch_extra = desired_branch.min(spare_branch.max(0.0));
        let git_budget = ICON_BUTTON + branch_extra;
        let show_git = GIT_BUTTON_AVAILABLE
            && slot_width - new_span >= MIN_LABEL_WITH_GIT + BUTTON_GAP + git_budget;
        let reserved_git = if show_git {
            BUTTON_GAP + git_budget
        } else {
            0.0
        };

        // Stable tab and New bounds even on hosts that cannot measure at
        // input time. Measure the displayed text inside that reserved box.
        let status_estimate = if self.edited {
            EDITED_GAP + estimated_text_width(self.label_edited, FILE_STATUS_SIZE)
        } else {
            0.0
        };
        let ideal = 2.0 * TITLE_PAD
            + status_estimate
            + estimated_text_width(&self.file_name, FILE_LABEL_SIZE);
        let file_w = ideal
            .clamp(64.0, TITLE_MAX)
            .min(slot_width - new_span - reserved_git);
        let file_rect =
            (file_w >= 2.0 * TITLE_PAD).then(|| Self::centered_button(slot, slot_left, file_w));
        let file_x = slot_left + TITLE_PAD;
        let text_w = file_rect.map_or(0.0, |r| r.size.x - 2.0 * TITLE_PAD);
        let edited_width = if self.edited {
            measure(self.label_edited, FILE_STATUS_SIZE).min(text_w * 0.48)
        } else {
            0.0
        };
        let edited_span = if edited_width > 0.0 {
            edited_width + EDITED_GAP
        } else {
            0.0
        };
        let file_name =
            elide_filename_to_width(&self.file_name, text_w - edited_span, |candidate| {
                measure(candidate, FILE_LABEL_SIZE)
            });
        let name_w = measure(&file_name, FILE_LABEL_SIZE);
        let edited_x = (edited_width > 0.0).then_some(
            file_x
                + name_w
                + if file_name.is_empty() {
                    0.0
                } else {
                    EDITED_GAP
                },
        );

        let mut x = file_rect.map_or(slot_left, |r| r.origin.x + r.size.x + BUTTON_GAP);
        let new_file_rect = show_new.then(|| {
            let button = Self::centered_button(slot, x, ICON_BUTTON);
            x += new_span;
            button
        });
        let git_rect = show_git.then(|| {
            let branch = self.git_branch.as_deref().map_or(0.0, |branch| {
                (6.0 + measure(branch, 11.0)).min(branch_extra)
            });
            Self::centered_button(slot, x, ICON_BUTTON + branch)
        });

        TopBarTitleLayout {
            file_name,
            file_x,
            file_rect,
            edited_x,
            edited_width,
            new_file_rect,
            git_rect,
            slot,
        }
    }
}

/// Middle-elide a basename while retaining its final extension when possible.
pub(super) fn elide_filename_to_width(
    file_name: &str,
    max_width: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> String {
    if file_name.is_empty() || max_width <= 0.0 {
        return String::new();
    }
    if measure(file_name) <= max_width {
        return file_name.to_string();
    }

    const ELLIPSIS: char = '…';
    let chars: Vec<char> = file_name.chars().collect();
    let extension_start = chars
        .iter()
        .rposition(|&c| c == '.')
        .filter(|&index| index > 0 && index + 1 < chars.len());

    if let Some(extension_start) = extension_start {
        let suffix: String = chars[extension_start..].iter().collect();
        let minimum = format!("{ELLIPSIS}{suffix}");
        if measure(&minimum) <= max_width {
            return widest_candidate(0, extension_start, max_width, &mut measure, |count| {
                let prefix: String = chars[..count].iter().collect();
                format!("{prefix}{ELLIPSIS}{suffix}")
            });
        }
    }

    let ellipsis = ELLIPSIS.to_string();
    if measure(&ellipsis) > max_width {
        return String::new();
    }
    widest_candidate(0, chars.len(), max_width, &mut measure, |count| {
        let prefix: String = chars[..count].iter().collect();
        format!("{prefix}{ELLIPSIS}")
    })
}

fn widest_candidate(
    mut low: usize,
    mut high: usize,
    max_width: f32,
    measure: &mut impl FnMut(&str) -> f32,
    candidate: impl Fn(usize) -> String,
) -> String {
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        let text = candidate(mid);
        if measure(&text) <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    candidate(low)
}
