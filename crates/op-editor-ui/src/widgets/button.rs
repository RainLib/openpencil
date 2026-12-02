use crate::{Color, Rect, RenderBackend, Theme};
use jian_widgets::components::button::{Button, ButtonVariant};
use jian_widgets::{Density, Tokens};

pub(crate) fn tokens_from_theme(theme: &Theme) -> Tokens {
    Tokens {
        background: theme.background,
        foreground: theme.foreground,
        card: theme.card,
        card_foreground: theme.card_foreground,
        popover: theme.popover,
        popover_foreground: theme.popover_foreground,
        primary: theme.primary,
        primary_foreground: theme.primary_foreground,
        muted: theme.muted,
        muted_foreground: theme.muted_foreground,
        border: theme.border,
        accent: theme.accent,
        accent_foreground: theme.accent_foreground,
        destructive: theme.destructive,
        destructive_foreground: theme.destructive_foreground,
        secondary: theme.secondary,
        secondary_foreground: theme.secondary_foreground,
        input: theme.input,
        ring: theme.ring,
        button_hover: theme.button_hover,
        row_selected: theme.row_selected,
        row_selected_primary: theme.row_selected_primary,
        radius: 6.0,
        density: Density::Desktop,
    }
}

pub(crate) fn paint_ghost_button_feedback(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    rect: Rect,
    hovered: bool,
    pressed: bool,
) -> Color {
    Button {
        label: "",
        icon_paths: None,
        variant: ButtonVariant::Ghost,
        enabled: true,
        hovered,
        pressed,
        font_size: 0.0,
    }
    .paint(backend, rect, &tokens_from_theme(theme));

    if hovered || pressed {
        theme.foreground
    } else {
        theme.muted_foreground
    }
}

pub(crate) fn paint_button_feedback_wash(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    rect: Rect,
    radius: f32,
    hovered: bool,
    pressed: bool,
) -> Color {
    if hovered || pressed {
        let color = if pressed {
            theme.button_hover.with_alpha(theme.button_hover.a * 1.8)
        } else {
            theme.button_hover
        };
        backend.fill_round_rect(rect, radius, color);
        theme.foreground
    } else {
        theme.muted_foreground
    }
}

pub(crate) fn paint_hover_amount(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    rect: Rect,
    radius: f32,
    amount: f32,
    pressed: bool,
) {
    let opacity = if pressed { 1.8 } else { amount };
    if opacity > 0.0 {
        backend.fill_round_rect(
            rect,
            radius,
            theme
                .button_hover
                .with_alpha(theme.button_hover.a * opacity),
        );
    }
}

pub(crate) fn hover_foreground(theme: &Theme, amount: f32) -> Color {
    blend_feedback_ink(theme.muted_foreground, theme.foreground, amount)
}

pub(crate) fn blend_feedback_ink(from: Color, to: Color, amount: f32) -> Color {
    let lerp = |a, b| a + (b - a) * amount;
    Color {
        r: lerp(from.r, to.r),
        g: lerp(from.g, to.g),
        b: lerp(from.b, to.b),
        a: lerp(from.a, to.a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_capture_backend::CaptureBackend;

    #[test]
    fn ghost_feedback_paints_pressed_token() {
        let theme = Theme::dark();
        let mut backend = CaptureBackend::default();
        let rect = Rect::xywh(8.0, 10.0, 32.0, 32.0);

        let icon_color = paint_ghost_button_feedback(&mut backend, &theme, rect, true, true);

        assert_eq!(
            backend.round_fills,
            vec![(
                rect,
                6.0,
                theme.button_hover.with_alpha(theme.button_hover.a * 1.8)
            )]
        );
        assert_eq!(icon_color, theme.foreground);
    }

    #[test]
    fn ghost_feedback_hover_only_paints_hover_token() {
        let theme = Theme::dark();
        let mut backend = CaptureBackend::default();
        let rect = Rect::xywh(8.0, 10.0, 32.0, 32.0);

        let icon_color = paint_ghost_button_feedback(&mut backend, &theme, rect, true, false);

        assert_eq!(backend.round_fills, vec![(rect, 6.0, theme.button_hover)]);
        assert_eq!(icon_color, theme.foreground);
    }

    #[test]
    fn ghost_feedback_idle_paints_no_background() {
        let theme = Theme::dark();
        let mut backend = CaptureBackend::default();
        let rect = Rect::xywh(8.0, 10.0, 32.0, 32.0);

        let icon_color = paint_ghost_button_feedback(&mut backend, &theme, rect, false, false);

        assert!(backend.round_fills.is_empty());
        assert_eq!(icon_color, theme.muted_foreground);
    }
}
