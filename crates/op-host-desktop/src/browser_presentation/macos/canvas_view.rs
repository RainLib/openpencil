//! Native mapping from the laid-out layer and visible clip to AppKit points.

use objc2_foundation::NSRect;
use op_editor_ui::{widgets::browser_canvas, Rect};

use super::{rect, Mode, Partition};

#[derive(Clone)]
pub(in crate::browser_presentation) enum Placement {
    Present,
    Sidebar(Partition),
    Canvas(CanvasSurface),
}

#[derive(Clone)]
pub(in crate::browser_presentation) struct CanvasSurface {
    pub page: browser_canvas::Placement,
    pub frame: Rect,
    pub cutouts: Vec<browser_canvas::ChromeCutout>,
    pub live: bool,
    pub handle: Option<Rect>,
    pub expand: Option<Rect>,
}

impl CanvasSurface {
    pub(super) fn local(&self, child: Rect) -> NSRect {
        panel_frame(
            rect(0.0, 0.0, self.frame.size.x.into(), self.frame.size.y.into()),
            false,
            Rect {
                origin: child.origin - self.frame.origin,
                size: child.size,
            },
        )
    }
}

impl Placement {
    pub(super) fn mode(&self) -> Mode {
        match self {
            Self::Present => Mode::Present,
            Self::Sidebar(_) => Mode::Sidebar,
            Self::Canvas(_) => Mode::Canvas,
        }
    }
}

pub(super) fn panel_frame(stage: NSRect, flipped: bool, clip: Rect) -> NSRect {
    let left = f64::from(clip.origin.x);
    let top = f64::from(clip.origin.y);
    let (width, height) = (f64::from(clip.size.x), f64::from(clip.size.y));
    let y = if flipped {
        top
    } else {
        stage.size.height - top - height
    };
    rect(stage.origin.x + left, stage.origin.y + y, width, height)
}

pub(super) fn content_frames(placement: browser_canvas::Placement) -> (NSRect, NSRect) {
    let browser_canvas::Placement {
        document,
        projected,
        clip,
    } = placement;
    // The panel and its child use AppKit's unflipped local coordinates.
    let x = projected.origin.x - clip.origin.x;
    let y = (clip.origin.y + clip.size.y) - (projected.origin.y + projected.size.y);
    (
        rect(
            f64::from(x),
            f64::from(y),
            f64::from(projected.size.x),
            f64::from(projected.size.y),
        ),
        rect(
            0.0,
            0.0,
            f64::from(document.size.x),
            f64::from(document.size.y),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_makes_no_change_to_the_page_viewport() {
        let clip = Rect::xywh(160.0, 100.0, 260.0, 130.0);
        let stage = rect(8.0, 4.0, 900.0, 700.0);
        assert_eq!(
            panel_frame(stage, false, clip),
            rect(168.0, 474.0, 260.0, 130.0)
        );
        assert_eq!(
            panel_frame(stage, true, clip),
            rect(168.0, 104.0, 260.0, 130.0)
        );
        assert_eq!(
            content_frames(browser_canvas::Placement {
                clip,
                projected: Rect::xywh(140.0, 80.0, 360.0, 220.0),
                document: Rect::xywh(33.0, 77.0, 720.0, 440.0),
            }),
            (
                rect(-20.0, -70.0, 360.0, 220.0),
                rect(0.0, 0.0, 720.0, 440.0)
            )
        );
    }
}
