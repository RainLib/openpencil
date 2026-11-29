//! Empty Chat column in the professional workspace. Other chat surfaces keep
//! their existing layout. Fill, hover and paint all use the same six cards.

use super::{
    ai_chat_panel::AIChatPlaceholder,
    button::paint_button_feedback_wash,
    canvas_viewport_overlay::{wrap_text_in_family, WrapFont},
    file_menu,
    sidebar_navigation_chrome::SidebarColors,
    PaintCx,
};
use crate::{Color, Point2D, Rect, TextLayout};
use jian_widgets::centered_text_baseline_y;
use op_i18n::translate;

const COUNT: usize = 6;
const SIDE: f32 = 14.0;
const PITCH: f32 = 38.0;
const CARD: f32 = 30.0;
const FULL: f32 = 506.0;
const EXTRAS: [(&str, &str); 2] = [
    (
        "ai.quickAction.loginScreen",
        "ai.quickAction.loginScreenPrompt",
    ),
    ("ai.quickAction.foodApp", "ai.quickAction.foodAppPrompt"),
];

pub(super) struct Welcome {
    area: Rect,
    body_y: f32,
    full: bool,
}

impl Welcome {
    pub(super) fn for_panel(panel: &AIChatPlaceholder<'_>, rect: Rect) -> Option<Self> {
        if !panel.editor_column {
            return None;
        }
        let mut area = panel.empty_state_region(rect);
        area.origin.y += 14.0;
        area.size.y = (area.size.y - 14.0).max(0.0);
        let full = area.size.y >= FULL + 16.0;
        let inset = if full {
            (area.size.y - FULL) * 0.5
        } else {
            12.0
        };
        Some(Self {
            area,
            body_y: area.origin.y + inset,
            full,
        })
    }

    fn row(&self, y: f32, height: f32) -> Rect {
        Rect::xywh(
            self.area.origin.x + SIDE,
            self.body_y + y,
            (self.area.size.x - SIDE * 2.0).max(0.0),
            height,
        )
    }

    pub(super) fn card(&self, i: usize) -> Rect {
        self.row(30.0 + i as f32 * PITCH, CARD)
    }

    fn fits(&self, row: Rect) -> bool {
        row.size.x > 0.0 && row.origin.y + row.size.y <= self.area.origin.y + self.area.size.y
    }

    pub(super) fn at(&self, point: Point2D) -> Option<usize> {
        (0..COUNT).find(|&i| {
            let row = self.card(i);
            self.fits(row) && row.contains(point)
        })
    }
}

pub(super) fn prompt(panel: &AIChatPlaceholder<'_>, index: usize) -> Option<String> {
    if let Some(example) = panel.examples.get(index) {
        return Some(example.prompt.clone());
    }
    Some(translate(panel.locale, EXTRAS.get(index.checked_sub(4)?)?.1).to_owned())
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, welcome: &Welcome) {
    let c = SidebarColors::new(&panel.theme);
    // Keep the title row separate from the vertically centered welcome content.
    cx.backend.fill_rect(
        Rect::xywh(
            welcome.area.origin.x,
            welcome.area.origin.y,
            welcome.area.size.x,
            1.0,
        ),
        c.divider,
    );
    let header = welcome.row(0.0, 22.0);
    if welcome.fits(header) {
        draw(
            cx,
            translate(panel.locale, "ai.welcome.ask"),
            header,
            c.ink,
            13.0,
            550,
        );
    }
    for i in 0..COUNT {
        let card = welcome.card(i);
        if !welcome.fits(card) {
            break;
        }
        let hovered = panel.example_hover == Some(i);
        let pressed = panel.example_pressed == Some(i);
        if hovered || pressed {
            paint_button_feedback_wash(cx.backend, &panel.theme, card, 8.0, hovered, pressed);
        }
        cx.backend.stroke_round_rect(card, 8.0, c.edge, 1.0);
        let title = panel
            .examples
            .get(i)
            .map(|ex| ex.title.as_str())
            .unwrap_or_else(|| translate(panel.locale, EXTRAS[i - 4].0));
        draw(
            cx,
            title,
            Rect::xywh(
                card.origin.x + 10.0,
                card.origin.y,
                card.size.x - 20.0,
                card.size.y,
            ),
            c.ink,
            12.0,
            400,
        );
    }
    if !welcome.full {
        return;
    }
    for (y, title, body) in [
        (270.0, "ai.welcome.saveTitle", "ai.welcome.saveBody"),
        (345.0, "ai.welcome.codeTitle", "ai.welcome.codeBody"),
        (454.0, "ai.welcome.filesTitle", "ai.welcome.filesBody"),
    ] {
        let heading = welcome.row(y, 20.0);
        draw(
            cx,
            translate(panel.locale, title),
            heading,
            c.ink,
            13.0,
            550,
        );
        let font = WrapFont {
            font_size: 12.0,
            weight: 400,
            letter_spacing: 0.0,
            family: "system-ui",
            italic: false,
        };
        let origin = heading.origin + Point2D::new(0.0, 32.0);
        let max_lines = if y > 400.0 { 2 } else { 4 };
        for (i, line) in wrap_text_in_family(
            cx.backend,
            translate(panel.locale, body),
            &font,
            heading.size.x,
        )
        .iter()
        .take(max_lines)
        .enumerate()
        {
            let layout = TextLayout::single_run(
                line,
                "system-ui",
                12.0,
                c.muted_ink.to_jian(),
                Point2D::ZERO,
            );
            cx.backend
                .draw_text(&layout, origin + Point2D::new(0.0, 16.0 * i as f32));
        }
    }
}

fn draw(cx: &mut PaintCx<'_>, s: &str, r: Rect, color: Color, font: f32, weight: u16) {
    if r.size.x <= 0.0 {
        return;
    }
    let text = file_menu::truncate_to_width(cx, s, font, r.size.x);
    let text = TextLayout::single_run(&text, "system-ui", font, color.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    cx.backend.draw_text(
        &text,
        Point2D::new(r.origin.x, centered_text_baseline_y(r, font)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::AIChatHit;

    #[test]
    fn tall_editor_column_centers_six_reachable_cards() {
        let mut state = op_editor_core::EditorState::new();
        state.editor_ui.enter_chat_tab();
        state.editor_ui.locale = op_i18n::Locale::EnUs;
        let panel = AIChatPlaceholder::from_editor(&state);
        let rect = Rect::xywh(8.0, 94.0, 378.0, 1028.0);
        let welcome = Welcome::for_panel(&panel, rect).unwrap();
        let first = welcome.card(0);
        assert!(welcome.full);
        assert_eq!(first.origin.x, 22.0);
        assert!((350.0..380.0).contains(&first.origin.y));
        for i in 0..COUNT {
            let card = welcome.card(i);
            let center = card.origin + card.size * 0.5;
            assert_eq!(panel.example_hover_at(rect, center), Some(i));
            let Some(AIChatHit::Example { index, prompt }) = panel.hit_test(rect, center) else {
                panic!("visible welcome card is not clickable");
            };
            assert_eq!(index, i);
            assert_eq!(Some(prompt), super::prompt(&panel, i));
        }
    }

    #[test]
    fn short_column_never_makes_the_bottom_composer_a_welcome_hit() {
        let mut state = op_editor_core::EditorState::new();
        state.editor_ui.enter_chat_tab();
        let panel = AIChatPlaceholder::from_editor(&state);
        let rect = Rect::xywh(8.0, 94.0, 290.0, 268.0);
        let welcome = Welcome::for_panel(&panel, rect).unwrap();
        assert!(!welcome.full);
        assert!(welcome
            .at(welcome.card(5).origin + Point2D::splat(8.0))
            .is_none());
        assert!(panel
            .example_hover_at(rect, Point2D::new(70.0, 350.0))
            .is_none());
    }
}
