//! The Copy as receipt floats inside the actual canvas column, not the
//! window or document transform. Paint, input and semantics share this layout.

use accesskit::{Live, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::layer_copy_feedback::CopyFeedbackFrame;
use op_editor_core::{EditorState, ThemeMode};

use super::{host_canvas_geometry, text_metrics};
use crate::{Color, ImageBlendMode, Point2D, Rect, RenderBackend, TextLayout};

const INSET: f32 = 8.0;
const Y: f32 = 52.0;
const WIDTH: f32 = 356.0;
const HEIGHT: f32 = 53.5;
const STACK_GAP: f32 = 14.0;
const STATUS_ID: u64 = 91_360_000;

#[derive(Clone, Copy)]
struct Card {
    frame: CopyFeedbackFrame,
    rect: Rect,
    scale: f32,
}

fn cards(state: &EditorState, size: (f32, f32), now: u64) -> Vec<Card> {
    let ui = &state.editor_ui;
    let mut frames = ui
        .editor_menus
        .copy_feedback
        .frames(now, ui.reduced_motion)
        .peekable();
    if frames.peek().is_none() || ui.home.visible || ui.preview.mode {
        return Vec::new();
    }
    let canvas = host_canvas_geometry::usable_canvas_rect(state, size.0, size.1);
    let width = WIDTH.min(canvas.size.x - 2.0 * INSET);
    if width < 32.0 {
        return Vec::new();
    }
    let x = canvas.origin.x + canvas.size.x - INSET - width;
    frames
        .filter(|frame| frame.alpha > 0.0)
        .map(|frame| {
            let scale = 1.0 - 0.05 * frame.depth * (1.0 - frame.expanded);
            let y = Y
                + frame.depth * (STACK_GAP + HEIGHT * frame.expanded)
                + HEIGHT * (frame.alpha - 1.0);
            let rect = Rect::xywh(
                x + width * (1.0 - scale) * 0.5,
                y + HEIGHT * (1.0 - scale) * 0.5,
                width * scale,
                HEIGHT * scale,
            );
            Card { frame, rect, scale }
        })
        .collect()
}

fn message(state: &EditorState, frame: CopyFeedbackFrame) -> String {
    let template = op_i18n::translate(state.editor_ui.effective_locale(), "layerMenu.copiedAs");
    op_i18n::interpolate(template, &[("format", frame.format.receipt_name())])
}

pub fn paint(backend: &mut dyn RenderBackend, state: &EditorState, w: f32, h: f32, now: u64) {
    let cards = cards(state, (w, h), now);
    if cards.is_empty() {
        return;
    }
    let (fill, ink, border) = if state.editor_ui.effective_theme_mode() == ThemeMode::Dark {
        (
            Color::rgb_u8(39, 39, 42),
            Color::rgb_u8(244, 244, 245),
            Color::rgb_u8(32, 32, 32),
        )
    } else {
        (
            Color::rgb_u8(255, 255, 255),
            Color::rgb_u8(24, 24, 27),
            Color::rgb_u8(228, 228, 231),
        )
    };
    for card in cards.into_iter().rev() {
        let Card { rect, frame, scale } = card;
        let at = |x: f32, y: f32, w: f32, h: f32| {
            Rect::xywh(
                rect.origin.x + x * scale,
                rect.origin.y + y * scale,
                w * scale,
                h * scale,
            )
        };
        let faded = frame.alpha < 1.0;
        if faded {
            backend.push_composite_layer(
                Rect::xywh(
                    rect.origin.x - 14.0,
                    rect.origin.y - 14.0,
                    rect.size.x + 28.0,
                    rect.size.y + 32.0,
                ),
                frame.alpha,
                ImageBlendMode::Normal,
            );
        }
        backend.fill_drop_shadow(
            Rect {
                origin: rect.origin + Point2D::new(0.0, 4.0 * scale),
                ..rect
            },
            8.0 * scale,
            6.0 * scale,
            Color {
                a: 0.1,
                ..Color::rgb_u8(0, 0, 0)
            },
        );
        backend.fill_round_rect(rect, 8.0 * scale, fill);
        backend.stroke_round_rect(rect, 8.0 * scale, border, scale);
        // A 16 px filled information glyph in the measured 20 px slot.
        backend.fill_round_rect(at(15.0, 18.75, 16.0, 16.0), 8.0 * scale, ink);
        backend.fill_round_rect(at(22.0, 21.75, 2.0, 2.0), scale, fill);
        backend.fill_round_rect(at(21.8, 25.75, 2.4, 5.5), scale, fill);
        backend.fill_round_rect(at(23.0, 29.85, 2.0, 1.4), 0.7 * scale, fill);
        let size = 13.0 * scale;
        let label = text_metrics::fit_chrome(
            backend,
            &message(state, frame),
            rect.size.x - 56.0 * scale,
            size,
        );
        let label = TextLayout::single_run(&label, "system-ui", size, ink.to_jian(), Point2D::ZERO)
            .with_font_weight(500);
        backend.draw_text(
            &label,
            Point2D::new(rect.origin.x + 40.0 * scale, rect.origin.y + 31.25 * scale),
        );
        if faded {
            backend.restore();
        }
    }
}

pub fn hover(state: &mut EditorState, size: (f32, f32), point: Point2D, now: u64) -> bool {
    let cards = cards(state, size, now);
    let over = cards.first().is_some_and(|front| {
        let bottom = cards
            .iter()
            .map(|c| c.rect.origin.y + c.rect.size.y)
            .fold(0.0, f32::max);
        Rect::xywh(
            front.rect.origin.x,
            front.rect.origin.y,
            front.rect.size.x,
            bottom - front.rect.origin.y,
        )
        .contains(point)
    }) && !super::editor_menus::higher_surface(state, now);
    let ui = &mut state.editor_ui;
    ui.editor_menus
        .copy_feedback
        .hover(over, now, ui.reduced_motion)
}

pub fn contains(state: &EditorState, size: (f32, f32), point: Point2D, now: u64) -> bool {
    cards(state, size, now)
        .iter()
        .any(|card| card.rect.contains(point))
        && !super::editor_menus::higher_surface(state, now)
}

pub(crate) fn extend_accessibility(
    tree: &mut TreeUpdate,
    state: &EditorState,
    size: (f32, f32),
    now: u64,
) {
    let cards = cards(state, size, now);
    if cards.is_empty() {
        return;
    }
    let Some(root) = tree.tree.as_ref().map(|tree| tree.root) else {
        return;
    };
    let mut notices = Vec::new();
    for Card { frame, rect, .. } in cards {
        let id = NodeId(STATUS_ID + frame.id % 1_000_000);
        let mut node = Node::new(Role::Status);
        node.set_live(Live::Polite);
        node.set_label(message(state, frame));
        node.set_bounds(accesskit::Rect::new(
            rect.origin.x.into(),
            rect.origin.y.into(),
            (rect.origin.x + rect.size.x).into(),
            (rect.origin.y + rect.size.y).into(),
        ));
        notices.push((id, node));
    }
    if let Some((_, window)) = tree.nodes.iter_mut().find(|(id, _)| *id == root) {
        let mut children = window.children().to_vec();
        children.extend(notices.iter().map(|(id, _)| *id));
        window.set_children(children);
        tree.nodes.extend(notices);
    }
}
