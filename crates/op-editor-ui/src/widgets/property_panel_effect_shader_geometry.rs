//! Logical screen geometry for the floating Shader Effect card.

use op_editor_core::inner_shadow::ShaderTextureMode;

#[cfg(test)]
use crate::Point2D;
use crate::Rect;

pub(super) const WIDTH: f32 = 264.0;
pub(super) const EMPTY_HEIGHT: f32 = 418.75;
pub(super) const SOURCE_HEIGHT: f32 = 193.0;
pub(super) const RAIL_GAP: f32 = 4.0;
pub(super) const TOP_MARGIN: f32 = 10.0;
pub(super) const INSET: f32 = 13.0;
pub(super) const HEADER: f32 = 49.0;
pub(super) const SUGGESTION_COUNT: usize = 6;
pub(super) const MIN_HEIGHT: f32 = 112.0;
const CONTROL_HEIGHT: f32 = 24.0;
const SUGGESTION_GAP: f32 = 6.0;
const SUGGESTION_HEIGHT: f32 = 65.25;

pub(super) fn preferred_bottom(viewport_height: f32, empty: bool) -> f32 {
    viewport_height - if empty { 9.75 } else { 10.0 }
}

pub(super) fn place_vertically(
    row: Rect,
    viewport_height: f32,
    content_height: f32,
    empty: bool,
) -> Option<(f32, f32)> {
    let available = viewport_height - TOP_MARGIN - super::EDGE;
    if available < MIN_HEIGHT {
        return None;
    }
    let height = content_height.min(available);
    // The compact loaded card can use two more pixels than the preferred
    // bottom margin permits. Clamp to the top before reducing the body.
    let maximum_top = (preferred_bottom(viewport_height, empty) - height).max(TOP_MARGIN);
    let y = (row.origin.y + (row.size.y - height) * 0.5).clamp(TOP_MARGIN, maximum_top);
    Some((y, height))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Element {
    Source,
    ChooseFile,
    Suggestion(u8),
    Gallery,
    Tip,
    SourceStatus,
    SourceCaption,
    SourceReference,
    Parameter(usize, Part),
    Swatch(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Value,
    Label,
    Mode(ShaderTextureMode),
    Preview,
    ImageReference,
    ImageChooseFile,
    ImageLocate,
}

impl Part {
    pub(super) fn slot(self) -> usize {
        match self {
            Self::Value => 0,
            Self::Label => 1,
            Self::Mode(ShaderTextureMode::Image) => 2,
            Self::Mode(ShaderTextureMode::Background) => 3,
            Self::Mode(ShaderTextureMode::Object) => 4,
            Self::Preview => 5,
            Self::ImageReference => 6,
            Self::ImageChooseFile | Self::ImageLocate => {
                unreachable!("image actions have their own key range")
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Body {
    card: Rect,
    offset: f32,
    content_height: f32,
}

impl Body {
    pub(super) fn new(card: Rect, content_height: f32, offset: f32) -> Self {
        Self {
            card,
            offset: offset.clamp(0.0, (content_height - card.size.y).max(0.0)),
            content_height,
        }
    }

    pub(super) fn clip(self) -> Rect {
        Rect::xywh(
            self.card.origin.x + 1.0,
            self.card.origin.y + HEADER,
            self.card.size.x - 2.0,
            (self.card.size.y - HEADER - 1.0).max(0.0),
        )
    }

    pub(super) fn control(self, element: Element) -> Rect {
        let r = self.row(0.0, CONTROL_HEIGHT);
        let (x, y, width) = (r.origin.x, r.origin.y, r.size.x);
        match element {
            Element::Source => Rect::xywh(x, y + 62.0, width - 28.0, CONTROL_HEIGHT),
            Element::ChooseFile => Rect::xywh(
                x + width - CONTROL_HEIGHT,
                y + 62.0,
                CONTROL_HEIGHT,
                CONTROL_HEIGHT,
            ),
            Element::Suggestion(i) => {
                debug_assert!(usize::from(i) < SUGGESTION_COUNT);
                let width = (width - SUGGESTION_GAP) * 0.5;
                Rect::xywh(
                    x + f32::from(i % 2) * (width + SUGGESTION_GAP),
                    y + 94.0 + f32::from(i / 2) * (SUGGESTION_HEIGHT + SUGGESTION_GAP),
                    width,
                    SUGGESTION_HEIGHT,
                )
            }
            Element::Gallery => Rect::xywh(x, y + 309.75, width, CONTROL_HEIGHT),
            Element::Tip => Rect::xywh(x, y + 349.75, width, 56.0),
            Element::SourceStatus => Rect::xywh(x, y + 94.0, width, 80.0),
            Element::SourceCaption => self.row(94.0, 18.0),
            Element::SourceReference => self.row(116.0, CONTROL_HEIGHT),
            Element::Parameter(..) | Element::Swatch(_) => {
                unreachable!("reflected geometry owns parameter rows")
            }
        }
    }

    pub(super) fn row(self, y: f32, height: f32) -> Rect {
        Rect::xywh(
            self.card.origin.x + INSET,
            self.card.origin.y - self.offset + y,
            self.card.size.x - 2.0 * INSET,
            height,
        )
    }

    #[cfg(test)]
    fn visible(self, element: Element) -> Option<Rect> {
        self.visible_rect(self.control(element))
    }

    pub(super) fn visible_rect(self, rect: Rect) -> Option<Rect> {
        let clip = self.clip();
        let origin = rect.origin.max(clip.origin);
        let end = (rect.origin + rect.size).min(clip.origin + clip.size);
        let size = end - origin;
        (size.x > 0.0 && size.y > 0.0).then_some(Rect { origin, size })
    }

    #[cfg(test)]
    fn at(self, element: Element, point: Point2D) -> bool {
        self.visible(element)
            .is_some_and(|rect| rect.contains(point))
    }

    pub(super) fn max_scroll(self) -> f32 {
        (self.content_height - self.card.size.y).max(0.0)
    }

    pub(super) fn offset(self) -> f32 {
        self.offset
    }

    #[cfg(test)]
    fn reveal(self, element: Element) -> f32 {
        self.reveal_rect(self.control(element))
    }

    pub(super) fn reveal_rect(self, rect: Rect) -> f32 {
        let clip = self.clip();
        let delta = if rect.origin.y < clip.origin.y {
            rect.origin.y - clip.origin.y
        } else {
            (rect.origin.y + rect.size.y - clip.origin.y - clip.size.y).max(0.0)
        };
        (self.offset + delta).clamp(0.0, self.max_scroll())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proven_shader_height_uses_the_whole_viewport_in_both_window_sizes() {
        for (h, empty_y, loaded_y) in [(900.0, 471.5, 148.0), (760.0, 331.5, 10.0)] {
            let row = Rect::xywh(0.0, h - 94.0, 180.0, 36.0);
            assert_eq!(
                place_vertically(row, h, EMPTY_HEIGHT, true),
                Some((empty_y, 418.75))
            );
            assert_eq!(
                place_vertically(row, h, 742.0, false),
                Some((loaded_y, 742.0))
            );
        }
        let row = Rect::xywh(0.0, 332.0, 180.0, 36.0);
        assert_eq!(
            place_vertically(row, 390.0, 742.0, false),
            Some((10.0, 372.0))
        );
        assert_eq!(place_vertically(row, 116.0, 742.0, false), None);
    }

    #[test]
    fn reference_shader_card_body_uses_the_same_rects_at_both_widths() {
        for (x, y) in [(801.0, 471.5), (323.0, 331.5)] {
            let body = Body::new(Rect::xywh(x, y, WIDTH, EMPTY_HEIGHT), EMPTY_HEIGHT, 0.0);
            assert_eq!(
                body.control(Element::Source),
                Rect::xywh(x + 13.0, y + 62.0, 210.0, 24.0)
            );
            assert_eq!(
                body.control(Element::ChooseFile),
                Rect::xywh(x + 227.0, y + 62.0, 24.0, 24.0)
            );
            assert_eq!(
                body.control(Element::Gallery),
                Rect::xywh(x + 13.0, y + 309.75, 238.0, 24.0)
            );
            for i in 0..SUGGESTION_COUNT as u8 {
                let slot = Element::Suggestion(i);
                let rect = Rect::xywh(
                    x + 13.0 + f32::from(i % 2) * 122.0,
                    y + 94.0 + f32::from(i / 2) * 71.25,
                    116.0,
                    65.25,
                );
                assert_eq!(body.visible(slot), Some(rect));
                assert!(body.at(slot, rect.origin + rect.size * 0.5));
            }
            assert_eq!(body.max_scroll(), 0.0);
        }
    }

    #[test]
    fn short_shader_card_clips_hits_and_reveals_a_focused_control() {
        let card = Rect::xywh(8.0, 52.0, WIDTH, 207.0);
        let first = Body::new(card, EMPTY_HEIGHT, 0.0);
        assert_eq!(first.visible(Element::Gallery), None);
        let last = Body::new(card, EMPTY_HEIGHT, first.reveal(Element::Gallery));
        assert_eq!(
            last.visible(Element::Gallery),
            Some(last.control(Element::Gallery))
        );
        assert!(!last.at(Element::Source, card.origin + Point2D::new(20.0, 62.0)));
        assert_eq!(last.reveal(Element::Source), 13.0);
    }
}
