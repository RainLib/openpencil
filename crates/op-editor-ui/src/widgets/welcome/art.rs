//! Original illustrations for the first-run pages, using the OpenPencil P silhouette.
use super::*;
use crate::widgets::ai_chat_model_picker::paint_provider_logo;

pub(super) fn brand(b: &mut dyn RenderBackend, r: Rect) {
    if !crate::widgets::login_modal::paint_brand_logo_png(b, r) {
        icon(
            b,
            Icon::Pencil,
            center(r),
            r.size.x * 0.72,
            Color::rgb_u8(80, 165, 193),
        );
    }
}

fn metal(b: &mut dyn RenderBackend, r: Rect, sweep: f32) {
    let size = r.size.x;
    let path="M24 24L38 5H69C87 5 96 19 95 33C95 51 82 62 66 62H51L58 46H67C74 46 79 40 79 33C79 28 75 24 68 24Z M40 32H59L25 86L5 96L11 71Z";
    b.fill_svg_path(path, r.origin, size, 100., Color::rgb_u8(105, 112, 126));
    for i in 0..48 {
        let u = i as f32 / 48.;
        let shin = (1. - ((u - sweep).abs() / 0.2).min(1.)).powi(2);
        let v = (0.45 + 0.30 * (5.6 * u - 1.).cos() + 0.32 * shin).clamp(0.18, 1.);
        b.save();
        b.clip_rect(Rect::xywh(
            r.origin.x + size * u,
            r.origin.y,
            size / 48. + 0.65,
            size,
        ));
        b.fill_svg_path(
            path,
            r.origin,
            size,
            100.,
            Color::rgb_u8((v * 238.) as u8, (v * 242.) as u8, (v * 250.) as u8),
        );
        b.restore();
    }
}

pub(super) fn intro(b: &mut dyn RenderBackend, w: f32, h: f32, ms: u64, reduced: bool) {
    let time = if reduced { 5. } else { ms as f32 / 1000. };
    let phase = ((time - 0.82) / 0.59).clamp(0., 1.);
    let unfold = phase * phase * (3. - 2. * phase);
    let aspect = 0.51 + 0.14 * (time / 0.82).clamp(0., 1.) + 0.35 * unfold;
    let size = (h * 0.137).clamp(78., 146.);
    let cx = w * 0.5;
    let y = h * 0.465;
    b.save();
    b.scale(Point2D::new(1., aspect), Point2D::new(cx, y));
    metal(
        b,
        Rect::xywh(cx - size / 2., y - size / 2., size, size),
        0.24 + 0.6 * (time / 1.5).clamp(0., 1.),
    );
    b.restore();
    let word = ((time - 1.04) / 0.35).clamp(0., 1.);
    text(
        b,
        "OpenPencil",
        Rect::xywh(0., y + size * 0.60 + 7. * (1. - word), w, 54.),
        (size * 0.28).clamp(26., 41.),
        620,
        Color::rgb_u8(45, 51, 59).with_alpha(word),
        true,
    );
}

pub(super) fn landing_mark(b: &mut dyn RenderBackend, r: Rect) {
    metal(b, r, 0.72);
}
pub(super) fn arrow(b: &mut dyn RenderBackend, p: Point2D, dir: f32, color: Color) {
    let tip = Point2D::new(p.x + 4.5 * dir, p.y);
    b.stroke_line(Point2D::new(p.x - 4.5 * dir, p.y), tip, color, 1.);
    b.stroke_line(Point2D::new(p.x, p.y - 4.5), tip, color, 1.);
    b.stroke_line(Point2D::new(p.x, p.y + 4.5), tip, color, 1.);
}
pub(super) fn speaker(b: &mut dyn RenderBackend, p: Point2D, muted: bool, color: Color) {
    let origin = Point2D::new(p.x - 9., p.y - 9.);
    b.fill_svg_path("M2 9H6L12 4V20L6 15H2Z", origin, 18., 24., color);
    let path = if muted {
        "M15 9L21 15M21 9L15 15"
    } else {
        "M15 8Q19 12 15 16M18 5Q25 12 18 19"
    };
    b.stroke_svg_path(path, origin, 18., color, 1.6);
}
pub(super) fn client(b: &mut dyn RenderBackend, cli: McpCli, p: Point2D, size: f32) {
    let origin = Point2D::new(p.x - size * 0.5, p.y - size * 0.5);
    let silver = Color::rgb_u8(211, 214, 217);
    match cli {
        McpCli::GeminiCli => {
            b.stroke_svg_path(
                "M3 4.5L9.5 11L3 17.5M11.5 19H21",
                origin,
                size,
                SUB,
                size / 30.,
            );
        }
        McpCli::OpenCode => {
            let r = Rect::xywh(
                origin.x + size * 0.18,
                origin.y + size * 0.04,
                size * 0.64,
                size * 0.90,
            );
            b.fill_round_rect_linear_gradient(
                r,
                size * 0.035,
                &[
                    (0., SUB),
                    (0.18, Color::WHITE),
                    (0.38, SUB),
                    (0.62, DARK),
                    (0.84, silver),
                    (1., SUB),
                ],
                132.,
                1.,
            );
            b.fill_round_rect(
                Rect::xywh(
                    r.origin.x + size * 0.13,
                    r.origin.y + size * 0.14,
                    r.size.x - size * 0.26,
                    r.size.y - size * 0.28,
                ),
                size * 0.025,
                DARK,
            );
        }
        McpCli::Kiro => {
            b.fill_svg_path("M2 18C4 16 4 14 5 9C6 4 9 1 14 1C20 1 23 6 23 12C23 18 20 23 16 23C14 23 14 22 14 20C12 23 8 24 7 21C5 21 4 20 5 18C3 19 2 19 2 18Z", origin, size, 24., silver);
            b.fill_svg_path(
                "M3 18C7 18 9 16 12 14Q12 19 8 22L7 20L5 20Z",
                origin,
                size,
                24.,
                SUB,
            );
            for x in [0.62, 0.81] {
                b.fill_round_rect(
                    Rect::xywh(
                        origin.x + size * x,
                        origin.y + size * 0.30,
                        size * 0.09,
                        size * 0.14,
                    ),
                    size * 0.06,
                    INK,
                );
            }
        }
        _ => {
            let provider = match cli {
                McpCli::ClaudeCode | McpCli::ClaudeDesktop => AgentProvider::ClaudeCode,
                McpCli::Codex => AgentProvider::CodexCli,
                McpCli::Antigravity => AgentProvider::Antigravity,
                _ => {
                    icon(b, Icon::Terminal, p, size, SUB);
                    return;
                }
            };
            paint_provider_logo(
                &mut super::super::PaintCx { backend: b },
                provider,
                origin,
                size,
                silver,
            );
        }
    }
}

pub(super) fn feature(b: &mut dyn RenderBackend, r: Rect, index: usize, s: f32) {
    let c = center(r);
    surface(b, r, 10. * s, PANEL);
    match index {
        0 => {
            b.fill_round_rect_linear_gradient(
                r,
                10. * s,
                &[
                    (0., Color::rgb_u8(116, 127, 180)),
                    (0.36, Color::rgb_u8(132, 74, 170)),
                    (0.52, Color::rgb_u8(194, 80, 123)),
                    (1., Color::rgb_u8(200, 109, 102)),
                ],
                37.,
                1.,
            );
            b.save();
            b.clip_rect(r);
            let size = r.size.x;
            let p = Point2D::new(r.origin.x, r.origin.y + r.size.y / 2. - size / 2.);
            b.stroke_svg_path("M0 12H24M12 0V24M5.3 23.5Q7.4 12 12 12Q12 7.4 24 4.8M12 12Q15.4 12.5 24 15.6M12 12Q12 18.2 15.4 24",p,size,Color::BLACK.with_alpha(0.23),1.);
            for x in [c.x - r.size.x * 0.267, c.x, c.x + r.size.x * 0.267] {
                let d = if x == c.x { 6. * s } else { 4. * s };
                b.fill_round_rect(
                    Rect::xywh(x - d / 2., c.y - d / 2., d, d),
                    d,
                    Color::rgb_u8(40, 32, 50),
                );
                b.stroke_round_rect(
                    Rect::xywh(x - d / 2., c.y - d / 2., d, d),
                    d,
                    INK.with_alpha(0.65),
                    s,
                );
            }
            b.restore();
        }
        1 => {
            let panel = Rect::xywh(c.x - 75. * s, c.y - 17. * s, 150. * s, 34. * s);
            surface(b, panel, 8. * s, DARK);
            for (i, kind) in [Icon::LayoutGrid, Icon::Rows3, Icon::Columns3]
                .iter()
                .enumerate()
            {
                let x = panel.origin.x + (25. + 50. * i as f32) * s;
                if i == 2 {
                    surface(
                        b,
                        Rect::xywh(x - 21. * s, c.y - 13. * s, 42. * s, 26. * s),
                        4. * s,
                        BORDER,
                    );
                }
                icon(b, *kind, Point2D::new(x, c.y), 15. * s, SUB);
            }
        }
        _ => {
            let radius = r.size.y * 0.37;
            let path = "M3.6 20.4A11.76 11.76 0 1 1 20.4 20.4";
            b.stroke_svg_path(
                path,
                Point2D::new(c.x - radius, c.y - radius),
                radius * 2.,
                Color::rgb_u8(119, 121, 132),
                5.5 * s,
            );
            b.fill_round_rect(
                Rect::xywh(
                    c.x - radius * 0.70,
                    c.y - radius * 0.70,
                    radius * 1.4,
                    radius * 1.4,
                ),
                radius,
                BORDER,
            );
            text(
                b,
                "120",
                Rect::xywh(c.x - radius, c.y - 26. * s, radius * 2., 39. * s),
                36. * s,
                320,
                INK,
                true,
            );
            text(
                b,
                "F P S",
                Rect::xywh(c.x - radius, c.y + 14. * s, radius * 2., 18. * s),
                8. * s,
                640,
                INK,
                true,
            );
        }
    }
}

// Three concentric strokes give the tutorial's wire illustrations a beveled
// profile. Alternating bands reflect a dark studio and its two softbox lights.
fn chrome_outline(b: &mut dyn RenderBackend, path: &str, frame: Rect, thickness: f32) {
    let size = frame.size.x;
    b.stroke_svg_path(
        path,
        frame.origin + Point2D::new(0., size * 0.025),
        size,
        Color::BLACK.with_alpha(0.52),
        thickness * 1.32,
    );
    b.stroke_svg_path(
        path,
        frame.origin,
        size,
        Color::rgb_u8(144, 146, 149),
        thickness,
    );
    let bands = 28;
    for i in 0..bands {
        let t = i as f32 / bands as f32;
        let light = (0.46 + 0.53 * (t * 17.1 - 0.75).cos()).clamp(0.08, 0.99);
        let v = (light * 255.) as u8;
        b.save();
        b.clip_rect(Rect::xywh(
            frame.origin.x + size * t,
            frame.origin.y,
            size / bands as f32 + 0.5,
            size,
        ));
        b.stroke_svg_path(
            path,
            frame.origin,
            size,
            Color::rgb_u8(v, v, v),
            thickness * 0.64,
        );
        b.restore();
    }
}

pub(super) fn import_art(b: &mut dyn RenderBackend, r: Rect, i: usize, s: f32) {
    let c = center(r);
    if i == 2 {
        let size = 137. * s;
        chrome_outline(b, "M12 1.8H8.4A3.4 3.4 0 0 0 8.4 8.6H12ZM12 1.8H15.6A3.4 3.4 0 0 1 15.6 8.6H12ZM12 8.6H8.4A3.4 3.4 0 0 0 8.4 15.4H12ZM12 11.9A3.4 3.4 0 1 1 18.8 11.9A3.4 3.4 0 1 1 12 11.9ZM12 15.4H8.4A3.4 3.4 0 1 0 12 18.8Z",
            Rect::xywh(c.x-size*0.5,c.y-size*0.5,size,size), 6.0*s);
        return;
    }
    let wide = if i == 0 {
        r.size.x * 0.68
    } else {
        r.size.x * 0.65
    };
    let panel = Rect::xywh(
        if i == 0 {
            r.origin.x - 6. * s
        } else {
            c.x - wide / 2.
        },
        c.y - 64. * s,
        wide,
        131. * s,
    );
    b.save();
    b.clip_rect(r);
    b.fill_round_rect_linear_gradient(
        panel,
        14. * s,
        &[(0., Color::rgb_u8(64, 64, 69)), (1., PANEL)],
        90.,
        1.,
    );
    b.stroke_round_rect(panel, 14. * s, BORDER, 1.2 * s);
    if i == 0 {
        icon(
            b,
            Icon::Play,
            Point2D::new(panel.origin.x + wide * 0.39, c.y),
            42. * s,
            BORDER,
        );
        let size = 85. * s;
        chrome_outline(
            b,
            "M12 2A10 10 0 1 1 12 22A10 10 0 1 1 12 2ZM12 2Q3 12 12 22Q21 12 12 2ZM2 12H22",
            Rect::xywh(
                panel.origin.x + wide * 0.78 - size * 0.5,
                c.y - size * 0.5,
                size,
                size,
            ),
            5.0 * s,
        );
    } else {
        paint_provider_logo(
            &mut super::super::PaintCx { backend: b },
            AgentProvider::CodexCli,
            Point2D::new(c.x - 82. * s, c.y - 19. * s),
            38. * s,
            SUB.with_alpha(0.47),
        );
        metal(
            b,
            Rect::xywh(c.x - 18. * s, c.y - 21. * s, 37. * s, 43. * s),
            0.7,
        );
        b.stroke_svg_path("M2 7H7Q9 7 9 5Q9 1 12 1Q15 1 15 5Q15 7 17 7H21V11Q21 12 23 12Q26 12 26 15Q26 18 23 18Q21 18 21 20V22H2V17Q6 18 6 14Q6 10 2 11Z",
            Point2D::new(c.x+46.*s,c.y-18.*s),34.*s, SUB.with_alpha(0.5),2.4*s);
    }
    b.restore();
}
pub(super) fn community(
    b: &mut dyn RenderBackend,
    r: Rect,
    i: usize,
    label: &str,
    s: f32,
    hot: bool,
) {
    surface(b, r, 13. * s, if hot { BORDER } else { PANEL });
    icon(
        b,
        [Icon::GitBranch, Icon::MessageSquare, Icon::BookOpen][i],
        Point2D::new(center(r).x, center(r).y - 24. * s),
        46. * s,
        INK,
    );
    text(
        b,
        label,
        Rect::xywh(r.origin.x, center(r).y + 15. * s, r.size.x, 35. * s),
        21. * s,
        600,
        INK,
        true,
    );
}
