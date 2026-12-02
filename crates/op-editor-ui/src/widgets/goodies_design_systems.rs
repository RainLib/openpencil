//! The gallery reads the same editable design tokens as apply_design_system.

use crate::{util::parse_hex_color, widgets::PaintCx, Color, Point2D, Rect};
use op_ai_skills::design_systems::{design_system_presets, design_system_themes_json};
use op_editor_core::{CollabEditSource, CollabGatePolicy, EditorCommand, EditorState};
use std::sync::OnceLock;

pub(super) struct Card {
    title: &'static str,
    background: Color,
    surface: Color,
    primary: Color,
    ink: Color,
    secondary: Color,
    accent: Color,
}

pub(super) fn cards() -> &'static [Card] {
    static CARDS: OnceLock<Vec<Card>> = OnceLock::new();
    CARDS.get_or_init(|| {
        design_system_presets()
            .iter()
            .map(|preset| {
                let variables: serde_json::Value = serde_json::from_str(&preset.variables_json)
                    .expect("bundled design-system variables");
                let token = |name: &str, fallback| {
                    let value = &variables[name]["value"];
                    value
                        .as_array()
                        .and_then(|vs| vs.iter().find(|v| v["theme"]["Mode"] == "Dark"))
                        .and_then(|v| v["value"].as_str())
                        .or_else(|| value.as_str())
                        .and_then(parse_hex_color)
                        .unwrap_or(fallback)
                };
                Card {
                    title: match preset.name {
                        "halo" => "Halo",
                        "lunaris" => "Lunaris",
                        "nitro" => "Nitro",
                        _ => "shadcn",
                    },
                    background: token("--background", Color::BLACK),
                    surface: token("--card", Color::rgb_u8(37, 37, 41)),
                    primary: token("--primary", Color::WHITE),
                    ink: token("--foreground", Color::WHITE),
                    secondary: token("--muted", Color::rgb_u8(59, 59, 65)),
                    accent: token("--chart-1", Color::rgb_u8(106, 114, 175)),
                }
            })
            .collect()
    })
}

pub(in crate::widgets) fn apply(state: &mut EditorState, index: usize, now: u64) -> bool {
    let Some(preset) = design_system_presets().get(index) else {
        return false;
    };
    let (Ok(variables), Ok(themes)) = (
        serde_json::from_str(&preset.variables_json),
        serde_json::from_str(design_system_themes_json()),
    ) else {
        return false;
    };
    let policy = CollabGatePolicy::from(&state.editor_ui.collab);
    let before = state.snapshot_for_history();
    match state.apply_collab_gated(
        EditorCommand::Batch {
            commands: vec![
                EditorCommand::SetVariables {
                    variables,
                    replace: false,
                },
                EditorCommand::SetThemes {
                    themes,
                    replace: false,
                },
            ],
        },
        policy,
        CollabEditSource::User,
    ) {
        Ok(changed) => {
            if changed {
                state.history_push_past(before);
            }
            state.editor_ui.close_scene_template_center();
            true
        }
        Err(reason) => {
            state.notify_document_rejection(reason, now);
            true
        }
    }
}

use super::SceneTemplatePanel;

impl SceneTemplatePanel<'_> {
    pub(super) fn paint_system_card(&self, cx: &mut PaintCx<'_>, rect: Rect, i: usize) {
        let Some(card) = cards().get(i) else { return };
        let scale = rect.size.x / 320.;
        let at = |x, y| rect.origin + Point2D::new(x * scale, y * scale);
        let shape = |x, y, w, h| Rect {
            origin: at(x, y),
            size: Point2D::new(w * scale, h * scale),
        };
        cx.backend.save();
        cx.backend.clip_round_rect(rect, 6.);
        cx.backend.fill_rect(rect, card.accent);
        cx.backend
            .fill_round_rect(shape(28., 26., 310., 174.), 10. * scale, card.background);
        cx.backend
            .fill_round_rect(shape(37., 36., 75., 153.), 6. * scale, card.surface);
        self.paint_text(cx, card.title, at(45., 53.), 11. * scale, card.primary);
        for (j, label) in ["Overview", "Components", "Variables"]
            .into_iter()
            .enumerate()
        {
            if j == 0 {
                cx.backend
                    .fill_round_rect(shape(42., 64., 65., 14.), 4. * scale, card.secondary);
            }
            self.paint_text(
                cx,
                label,
                at(46., 74. + 18. * j as f32),
                6. * scale,
                card.ink,
            );
        }
        self.paint_text(cx, card.title, at(125., 57.), 17. * scale, card.ink);
        cx.backend
            .fill_round_rect(shape(124., 69., 178., 49.), 6. * scale, card.surface);
        self.paint_text(cx, "Aa", at(134., 101.), 25. * scale, card.ink);
        for (j, color) in [card.primary, card.secondary, card.accent, card.ink]
            .into_iter()
            .enumerate()
        {
            cx.backend.fill_round_rect(
                shape(182. + 26. * j as f32, 82., 19., 19.),
                5. * scale,
                color,
            );
        }
        for (j, label) in ["Primary", "Secondary"].into_iter().enumerate() {
            cx.backend.fill_round_rect(
                shape(124. + 90. * j as f32, 130., 83., 41.),
                6. * scale,
                card.surface,
            );
            self.paint_text(
                cx,
                label,
                at(133. + 90. * j as f32, 148.),
                8. * scale,
                card.ink,
            );
            cx.backend.fill_round_rect(
                shape(133. + 90. * j as f32, 155., 42., 6.),
                3. * scale,
                if j == 0 { card.primary } else { card.secondary },
            );
        }
        cx.backend.restore();
    }

    fn system_tiles(&self, panel: Rect) -> impl Iterator<Item = (usize, Rect)> {
        let margin = 17.;
        let gap = 18.;
        let usable = (panel.size.x - margin * 2.).max(1.);
        let cols = ((usable + gap) / 260.).floor().clamp(1., 4.) as usize;
        let w = ((usable - gap * (cols - 1) as f32) / cols as f32).min(320.);
        let y =
            panel.origin.y + self.header_height_for(panel) + self.tab_row_height_for(panel) + 24.;
        (0..cards().len()).map(move |i| {
            (
                i,
                Rect::xywh(
                    panel.origin.x + margin + (i % cols) as f32 * (w + gap),
                    y + (i / cols) as f32 * (w * 0.625 + 42.),
                    w,
                    w * 0.625,
                ),
            )
        })
    }

    pub(in crate::widgets) fn system_at(&self, panel: Rect, point: Point2D) -> Option<usize> {
        self.system_tiles(panel)
            .find_map(|(i, r)| r.contains(point).then_some(i))
    }

    pub(in crate::widgets) fn paint_systems(&self, cx: &mut PaintCx<'_>, panel: Rect) {
        for (i, rect) in self.system_tiles(panel) {
            self.paint_system_card(cx, rect, i);
            if self.state.editor_ui.scene_template_center.hover
                == Some(super::goodies_featured::system_hover(i))
            {
                cx.backend
                    .stroke_round_rect(rect, 6., self.theme.primary, 2.);
            }
            self.paint_text(
                cx,
                cards()[i].title,
                Point2D::new(rect.origin.x, rect.origin.y + rect.size.y + 20.),
                14.,
                self.theme.foreground,
            );
        }
    }
}
