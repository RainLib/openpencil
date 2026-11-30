//! Small native vector glyphs. No fonts, bitmaps or shipped artwork required.

use objc2_app_kit::{NSBezierPath, NSColor, NSLineCapStyle, NSLineJoinStyle};
use objc2_foundation::{NSPoint, NSRect};

use super::rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Icon {
    Pick,
    Back,
    Forward,
    ChevronRight,
    Reload,
    History,
    Desktop,
    Phone,
    Tablet,
    Import,
    Camera,
    Expand,
    Collapse,
    More,
    Grip,
    Open,
    Split,
    Globe,
    Warning,
    Dismiss,
    Check,
    Move,
}

impl Icon {
    pub(super) fn draw(self, bounds: NSRect, color: &NSColor) {
        // SAFETY: called from a main-thread AppKit drawing context.
        unsafe {
            let scale = bounds.size.width.min(bounds.size.height) / 16.0;
            let (x, y) = (bounds.origin.x, bounds.origin.y);
            let p = |a, b| NSPoint::new(x + a * scale, y + b * scale);
            let r = |a, b, w, h| rect(x + a * scale, y + b * scale, w * scale, h * scale);
            let path = NSBezierPath::bezierPath();
            let solid = NSBezierPath::bezierPath();
            let line = |points: &[(f64, f64)]| {
                if let Some((&(a, b), tail)) = points.split_first() {
                    path.moveToPoint(p(a, b));
                    for &(a, b) in tail {
                        path.lineToPoint(p(a, b));
                    }
                }
            };
            let round = |a, b, w, h, radius: f64| {
                path.appendBezierPathWithRoundedRect_xRadius_yRadius(
                    r(a, b, w, h),
                    radius * scale,
                    radius * scale,
                );
            };
            let oval = |a, b, w, h| path.appendBezierPathWithOvalInRect(r(a, b, w, h));
            let dot = |a, b, d| solid.appendBezierPathWithOvalInRect(r(a, b, d, d));

            match self {
                Self::Move => {
                    line(&[(8.0, 1.0), (8.0, 15.0)]);
                    line(&[(1.0, 8.0), (15.0, 8.0)]);
                    line(&[(5.0, 4.0), (8.0, 1.0), (11.0, 4.0)]);
                    line(&[(5.0, 12.0), (8.0, 15.0), (11.0, 12.0)]);
                    line(&[(4.0, 5.0), (1.0, 8.0), (4.0, 11.0)]);
                    line(&[(12.0, 5.0), (15.0, 8.0), (12.0, 11.0)]);
                }
                Self::Pick => {
                    line(&[
                        (6.6, 2.0),
                        (2.0, 2.0),
                        (1.0, 3.0),
                        (1.0, 13.8),
                        (2.0, 14.8),
                        (13.7, 14.8),
                        (14.7, 13.8),
                        (14.7, 9.0),
                    ]);
                    line(&[
                        (8.0, 8.0),
                        (15.4, 5.0),
                        (12.0, 4.0),
                        (10.8, 0.8),
                        (8.0, 8.0),
                    ]);
                }
                Self::Back => {
                    line(&[(13.3, 8.0), (2.5, 8.0), (8.0, 13.4)]);
                    line(&[(2.5, 8.0), (8.0, 2.6)]);
                }
                Self::Forward => {
                    line(&[(2.7, 8.0), (13.5, 8.0), (8.0, 13.4)]);
                    line(&[(13.5, 8.0), (8.0, 2.6)]);
                }
                Self::ChevronRight => line(&[(6.0, 3.0), (11.0, 8.0), (6.0, 13.0)]),
                Self::Reload => {
                    path.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
                        p(8.0, 8.0),
                        6.7 * scale,
                        27.0,
                        353.0,
                    );
                    line(&[(14.9, 14.9), (14.9, 10.9), (10.9, 10.9)]);
                }
                Self::History => {
                    round(1.0, 0.7, 14.0, 8.8, 1.4);
                    line(&[(2.4, 12.2), (13.6, 12.2)]);
                    line(&[(4.0, 15.1), (12.0, 15.1)]);
                }
                Self::Desktop => {
                    round(2.1, 4.5, 11.8, 8.8, 1.15);
                    line(&[(0.7, 2.4), (15.3, 2.4)]);
                }
                Self::Phone => {
                    round(4.1, 0.8, 7.8, 14.4, 1.55);
                    line(&[(7.1, 3.0), (8.9, 3.0)]);
                }
                Self::Tablet => {
                    round(0.8, 2.7, 14.4, 10.6, 1.55);
                    dot(13.0, 7.45, 1.1);
                }
                Self::Import => {
                    line(&[(3.5, 11.0), (0.5, 8.0), (3.5, 5.0)]);
                    line(&[(12.5, 11.0), (15.5, 8.0), (12.5, 5.0)]);
                    line(&[(6.2, 2.0), (9.8, 14.0)]);
                }
                Self::Camera => {
                    line(&[
                        (0.8, 2.0),
                        (0.8, 11.4),
                        (2.0, 12.3),
                        (5.3, 12.3),
                        (6.5, 14.0),
                        (9.5, 14.0),
                        (10.7, 12.3),
                        (14.0, 12.3),
                        (15.2, 11.4),
                        (15.2, 2.0),
                        (14.3, 1.2),
                        (1.7, 1.2),
                        (0.8, 2.0),
                    ]);
                    oval(5.5, 4.0, 5.0, 5.0);
                }
                Self::Expand => {
                    line(&[(0.9, 5.2), (0.9, 0.9), (5.2, 0.9)]);
                    line(&[(0.9, 0.9), (6.2, 6.2)]);
                    line(&[(10.8, 15.1), (15.1, 15.1), (15.1, 10.8)]);
                    line(&[(15.1, 15.1), (9.8, 9.8)]);
                }
                Self::Collapse => {
                    line(&[(1.9, 6.7), (6.7, 6.7), (6.7, 1.9)]);
                    line(&[(0.9, 0.9), (6.7, 6.7)]);
                    line(&[(9.3, 14.1), (9.3, 9.3), (14.1, 9.3)]);
                    line(&[(15.1, 15.1), (9.3, 9.3)]);
                }
                Self::More => {
                    for a in [1.3, 6.8, 12.3] {
                        dot(a, 6.8, 2.4);
                    }
                }
                Self::Grip => {
                    for x in [4.4, 9.4] {
                        for y in [2.0, 7.0, 12.0] {
                            dot(x, y, 2.2);
                        }
                    }
                }
                Self::Open => {
                    line(&[
                        (8.0, 14.0),
                        (2.0, 14.0),
                        (2.0, 2.0),
                        (14.0, 2.0),
                        (14.0, 8.0),
                    ]);
                    line(&[(8.0, 8.0), (15.0, 15.0)]);
                    line(&[(10.0, 15.0), (15.0, 15.0), (15.0, 10.0)]);
                }
                Self::Split => {
                    round(1.0, 1.0, 14.0, 14.0, 1.0);
                    line(&[(10.6, 1.0), (10.6, 15.0)]);
                }
                Self::Globe => {
                    oval(1.2, 1.2, 13.6, 13.6);
                    oval(5.0, 1.2, 6.0, 13.6);
                    line(&[(1.2, 8.0), (14.8, 8.0)]);
                }
                Self::Warning => {
                    line(&[(8.0, 14.8), (15.0, 2.2), (1.0, 2.2), (8.0, 14.8)]);
                    line(&[(8.0, 10.3), (8.0, 6.6)]);
                    dot(7.4, 4.0, 1.2);
                }
                Self::Dismiss => {
                    line(&[(3.2, 3.2), (12.8, 12.8)]);
                    line(&[(3.2, 12.8), (12.8, 3.2)]);
                }
                Self::Check => line(&[(2.2, 8.3), (6.0, 4.5), (14.0, 12.0)]),
            }

            path.setLineCapStyle(NSLineCapStyle::Round);
            path.setLineJoinStyle(NSLineJoinStyle::Round);
            path.setLineWidth(if self == Self::Globe { 0.8 } else { 1.15 } * scale);
            color.setStroke();
            path.stroke();
            color.setFill();
            solid.fill();
        }
    }
}
