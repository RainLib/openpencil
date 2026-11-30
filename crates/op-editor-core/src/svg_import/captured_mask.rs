//! Measured Browser geometry, distinct from interpreting arbitrary SVG
//! `mask`, `clipPath`, or CSS in the file importer.

use glam::DAffine2;
use jian_ops_schema::node::MaskType;

use super::{group, Builder, IdAllocError, PenNode, PenNodeExt, StyleCtx, SvgTree};

impl Builder<'_> {
    pub(super) fn captured_mask(
        &mut self,
        el: &SvgTree,
        style: &StyleCtx,
        world: DAffine2,
    ) -> Result<Option<PenNode>, IdAllocError> {
        let name = match el.attr("data-op-svg-mask") {
            Some("clip") => "Clip path",
            Some("alpha" | "luminance") => "Mask",
            _ => return Ok(None),
        };
        let mode = if el.attr("data-op-svg-mask") == Some("luminance") {
            MaskType::Luminance
        } else {
            MaskType::Alpha
        };
        let [ink, coverage] = el.children.as_slice() else {
            return Ok(None);
        };
        if el.tag != "g" || ink.tag != "g" || coverage.tag != "g" {
            return Ok(None);
        }
        let mut children = self.siblings(&ink.children, style, world)?;
        let mask_children = self.siblings(&coverage.children, &StyleCtx::default(), world)?;
        if children.is_empty() || mask_children.is_empty() {
            return Ok(None);
        }
        let mut mask = group(self.allocator.allocate(self.taken)?, name, mask_children);
        mask.base_mut().mask_type = Some(mode);
        // Document order is frontmost first. Put the mask behind its own
        // content inside an isolated group, never in the enclosing run.
        children.push(mask);
        Ok(Some(group(
            self.allocator.allocate(self.taken)?,
            if name == "Mask" {
                "Masked SVG"
            } else {
                "Clipped SVG"
            },
            children,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPTURE: &str = r##"<svg width="48" height="32">
        <g data-op-svg-mask="luminance">
          <g><rect width="48" height="32" fill="#ff0000"/></g>
          <g><rect width="48" height="32" fill="#fff"/>
             <circle cx="24" cy="16" r="6" fill="#000"/></g>
        </g><rect x="0" y="0" width="3" height="3" fill="#880000"/>
        </svg>"##;

    #[test]
    fn browser_mask_scopes_do_not_capture_other_siblings() {
        let board = super::super::captured_svg_frame(CAPTURE, true).unwrap();
        let [foreground, masked] = board.children().expect("SVG frame children").as_slice() else {
            panic!("expected the unrelated rectangle and masked group");
        };
        assert!(matches!(foreground, PenNode::Rectangle(_)));
        let [art, mask] = masked.children().expect("mask group children").as_slice() else {
            panic!("expected separate content and coverage");
        };
        assert!(matches!(art, PenNode::Rectangle(_)));
        assert_eq!(mask.base().mask_type, Some(MaskType::Luminance));
        assert!(matches!(
            mask.children().unwrap().as_slice(),
            [PenNode::Ellipse(_), PenNode::Rectangle(_)]
        ));
    }

    #[test]
    fn malformed_capture_mask_is_rejected_instead_of_showing_coverage_as_artwork() {
        let svg = CAPTURE.replacen("luminance", "unsupported", 1);
        assert!(super::super::captured_svg_frame(&svg, true).is_none());
    }
}
