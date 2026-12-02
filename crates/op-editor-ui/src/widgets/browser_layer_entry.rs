//! Centered Browser URL entry shared by the idle and focused canvas states.

use super::{baseline, text};
use crate::widgets::{draw_icon, property_panel_text_input::paint_text_input_view, Icon, PaintCx};
use crate::{Color, Point2D, Rect, RenderBackend, Theme};
use op_editor_core::browser_layer as browser;

pub(super) fn pill_controls(card: Rect) -> (Rect, Rect) {
    let inset = (card.size.y * 0.48).clamp(19.0, 28.0);
    let input = Rect::xywh(
        card.origin.x + inset + 13.0,
        card.origin.y,
        card.size.x - inset * 2.0 - 21.0,
        card.size.y,
    );
    let submit = Rect::xywh(
        card.origin.x + card.size.x - inset - 9.0,
        card.origin.y,
        inset + 9.0,
        card.size.y,
    );
    (input, submit)
}

pub(crate) fn paint_entry_pill(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    card: Rect,
    draft: Option<&browser::BrowserDraft>,
    now: u64,
) {
    let radius = card.size.y / 2.0;
    let (input, submit) = pill_controls(card);
    let foreground = theme.foreground.with_alpha(0.8);
    let size = (card.size.y * 0.43).clamp(12.0, 24.0);
    backend.fill_round_rect(card, radius, theme.popover);
    backend.stroke_round_rect(card, radius, theme.border, 1.0);
    let icon = (card.size.y * 0.44).min(25.0);
    draw_icon(
        backend,
        Icon::Globe,
        Point2D::new(
            card.origin.x + 14.0,
            card.origin.y + (card.size.y - icon) / 2.0,
        ),
        icon,
        foreground,
        1.65,
    );
    let corner = Point2D::new(
        submit.origin.x + submit.size.x * 0.41,
        card.origin.y + radius,
    );
    let ink = 1.4;
    let tip = corner - Point2D::new(6.0, -2.0);
    backend.stroke_line(tip, corner + Point2D::new(6.0, 2.0), foreground, ink);
    backend.stroke_line(
        corner + Point2D::new(6.0, 2.0),
        corner + Point2D::new(6.0, -7.0),
        foreground,
        ink,
    );
    for wing in [Point2D::new(4.0, -4.0), Point2D::new(4.0, 4.0)] {
        backend.stroke_line(tip, tip + wing, foreground, ink);
    }
    let mut cx = PaintCx { backend };
    if let Some(draft) = draft {
        paint_text_input_view(
            &mut cx,
            theme,
            &draft.input,
            input,
            size,
            0.0,
            baseline(input, size),
            now,
            "Enter a URL",
            true,
        );
        if let Some(error) = draft.error {
            let hint = Rect::xywh(
                card.origin.x,
                card.origin.y + card.size.y + 3.0,
                card.size.x,
                22.0,
            );
            text(
                &mut cx,
                Color::rgba_u8(232, 116, 109, 1.0),
                hint,
                error,
                11.0,
            );
        }
    } else {
        text(&mut cx, theme.muted_foreground, input, "Enter a URL", size);
    }
}
