//! Keep the professional composer's staged context in one compact, wrapping
//! strip above the draft. Paint, pointer and accessibility share the layout.

use super::ai_chat_mention_chips::paint_context_chip;
use super::ai_chat_panel_controls::ATTACHMENT_ROW_HEIGHT;
use super::ai_chat_pinned_composer::INPUT_INSET;
use super::{icons::Icon, AIChatHit, AIChatPlaceholder, PaintCx};
use crate::{Point2D, Rect};

const GAP: f32 = 5.0;
const CHIP_HEIGHT: f32 = 22.0;
const CHIP_MIN: f32 = 46.0;
const CHIP_MAX: f32 = 132.0;

type Chip = (Rect, AIChatHit, String);

impl AIChatPlaceholder<'_> {
    fn context_count(&self) -> usize {
        self.state.pending_attachments.len()
            + usize::from(self.state.draft_context.skill.is_some())
            + self.state.draft_context.font_families.len()
            + usize::from(self.state.draft_context.browser_element.is_some())
            + self.inline_layer_labels.len()
    }

    fn context_layout(&self, width: f32, mut place: impl FnMut(Rect, AIChatHit, &str)) -> f32 {
        if width <= 0.0 {
            return 0.0;
        }
        let state = self.state;
        let context = &state.draft_context;
        let items = context
            .browser_element
            .iter()
            .map(|element| (AIChatHit::RemoveBrowserElement, element.label.as_str()))
            .chain(
                state
                    .pending_attachments
                    .iter()
                    .enumerate()
                    .map(|(i, att)| (AIChatHit::RemoveAttachment(i), att.name.as_str())),
            )
            .chain(
                context
                    .skill
                    .iter()
                    .map(|skill| (AIChatHit::RemoveMentionSkill, skill.name())),
            )
            .chain(
                context
                    .font_families
                    .iter()
                    .enumerate()
                    .map(|(i, name)| (AIChatHit::RemoveMentionFont(i), name.as_str())),
            )
            .chain(self.inline_layer_labels.iter().map(|layer| {
                (
                    AIChatHit::RemoveDraftLayer(layer.offset),
                    layer.label.as_str(),
                )
            }));

        let count = self.context_count();
        // Fit at least two chips per row at supported narrow dock widths.
        // A single chip can keep its full label when there is no neighbor.
        let widest = if count > 1 && width >= 2.0 * CHIP_MIN + GAP {
            (width - GAP) / 2.0
        } else {
            width
        };
        let (mut left, mut top) = (0.0, 0.0);
        for (hit, label) in items {
            // A platform-independent estimate is enough for packing. Paint
            // elides against the actual face in the final shared chip rect.
            let label_w: f32 = label
                .chars()
                .map(|c| if c.is_ascii() { 6.0 } else { 10.0 })
                .sum();
            let prefix_w = match hit {
                AIChatHit::RemoveMentionSkill => 6.0,
                AIChatHit::RemoveBrowserElement | AIChatHit::RemoveDraftLayer(_) => 16.0,
                _ => 0.0,
            };
            let chip_w = (label_w + prefix_w + 27.0)
                .clamp(CHIP_MIN, CHIP_MAX)
                .min(widest);
            if left > 0.0 && left + chip_w > width + 0.01 {
                left = 0.0;
                top += ATTACHMENT_ROW_HEIGHT;
            }
            place(Rect::xywh(left, top + 3.0, chip_w, CHIP_HEIGHT), hit, label);
            left += chip_w + GAP;
        }
        if count == 0 {
            0.0
        } else {
            top + ATTACHMENT_ROW_HEIGHT
        }
    }

    pub(super) fn pre_draft_context_h(&self, dock_width: f32) -> f32 {
        if self.workbench {
            self.context_layout(dock_width - 2.0 * INPUT_INSET, |_, _, _| {})
        } else {
            0.0
        }
    }

    pub(super) fn post_draft_context_h(&self) -> f32 {
        if self.workbench {
            0.0
        } else {
            self.attachment_row_h()
        }
    }

    pub(super) fn pinned_context_chips(&self, dock: Rect) -> Vec<Chip> {
        if !self.workbench || self.context_count() == 0 {
            return Vec::new();
        }
        let rows = self.input_rows_rect(dock);
        let mut chips = Vec::with_capacity(self.context_count());
        let offset = rows.origin + Point2D::new(0.0, self.chip_row_h());
        self.context_layout(rows.size.x, |mut chip, hit, name| {
            if self.chip_row_h() + chip.origin.y + chip.size.y > rows.size.y {
                return;
            }
            chip.origin += offset;
            let name = if hit == AIChatHit::RemoveMentionSkill {
                format!("/{name}")
            } else {
                name.to_owned()
            };
            chips.push((chip, hit, name));
        });
        chips
    }

    pub(super) fn paint_pinned_context(&self, cx: &mut PaintCx<'_>, dock: Rect) {
        for (chip, hit, label) in self.pinned_context_chips(dock) {
            let (icon, selected) = match hit {
                AIChatHit::RemoveBrowserElement => (Some(Icon::Globe), false),
                AIChatHit::RemoveDraftLayer(offset) => {
                    let (a, b) = self.state.draft_selection().ordered();
                    let icon = self
                        .inline_layer_labels
                        .iter()
                        .find(|layer| layer.offset == offset)
                        .map(|l| l.icon);
                    (icon, self.state.focused && a <= offset && offset < b)
                }
                _ => (None, false),
            };
            paint_context_chip(cx, &self.theme, chip, &label, icon, selected);
        }
    }

    pub(super) fn workbench_context_hit(&self, dock: Rect, point: Point2D) -> Option<AIChatHit> {
        self.pinned_context_chips(dock)
            .into_iter()
            .find_map(|(chip, hit, _)| {
                if !chip.contains(point) {
                    return None;
                }
                if let AIChatHit::RemoveDraftLayer(offset) = hit {
                    let right = chip.origin.x + chip.size.x;
                    if point.x < right - 20.0 {
                        return Some(AIChatHit::SelectDraftLayer(offset, offset + 1));
                    }
                }
                Some(hit)
            })
    }
}
