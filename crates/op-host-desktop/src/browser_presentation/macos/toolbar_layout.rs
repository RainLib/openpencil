//! AppKit point geometry for the single-line Browser chrome.

pub(super) const HEIGHT: f64 = 36.0;
pub(super) const CONTROL_H: f64 = 28.0;
pub(super) const CONTROL_Y: f64 = 3.0;

const BUTTON: f64 = 28.0;
const SHOW_NAVIGATION: f64 = 400.0;
const SHOW_IMPORT_LABEL: f64 = 560.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub(super) x: f64,
    pub(super) w: f64,
}

impl Span {
    fn new(x: f64, w: f64) -> Self {
        Self { x, w }
    }

    fn end(self) -> f64 {
        self.x + self.w
    }
}

#[derive(Debug)]
pub(super) struct ToolbarLayout {
    pub(super) pick: Span,
    pub(super) navigation: Option<[Span; 3]>,
    pub(super) address: Span,
    // The next three spans are relative to the address pill.
    pub(super) history: Span,
    pub(super) field: Span,
    pub(super) device: Span,
    pub(super) import: Span,
    pub(super) show_import_label: bool,
    pub(super) screenshot: Span,
    pub(super) divider: Span,
    pub(super) expand: Span,
    pub(super) more: Span,
    pub(super) close: Span,
}

impl ToolbarLayout {
    pub(super) fn new(width: f64) -> Self {
        let width = width.max(0.0);
        // Below the normal 360 pt floor the editor can temporarily constrain
        // the dock. Reduce gaps before taking space away from the text field.
        let spacing = if width < 360.0 {
            0.0
        } else if (SHOW_NAVIGATION..474.0).contains(&width) {
            (width - SHOW_NAVIGATION) / (474.0 - SHOW_NAVIGATION)
        } else {
            1.0
        };
        let trailing = if width < 320.0 { 24.0 } else { BUTTON };
        let pick = Span::new(6.0, BUTTON);
        let navigation =
            (width >= SHOW_NAVIGATION).then(|| [36.0, 66.0, 96.0].map(|x| Span::new(x, BUTTON)));
        let show_import_label = width >= SHOW_IMPORT_LABEL;

        let edge_gap = 2.0 + 2.0 * spacing;
        let close = Span::new(width - 4.0 - trailing, trailing);
        let more = Span::new(close.x - edge_gap - trailing, trailing);
        let expand = Span::new(more.x - edge_gap - trailing, trailing);
        let divide_gap = 5.0 + 5.0 * spacing;
        let divider = Span::new(expand.x - divide_gap - 1.0, 1.0);
        let screenshot = Span::new(divider.x - divide_gap - trailing, trailing);
        let import_w = if show_import_label { 78.0 } else { trailing };
        let import = Span::new(screenshot.x - 4.0 - 4.0 * spacing - import_w, import_w);

        let address_left = if navigation.is_some() {
            128.0 + 4.0 * spacing
        } else {
            40.0
        };
        let address_right = (import.x - 6.0 - 8.0 * spacing).max(address_left);
        let address_w = (address_right - address_left).min(width * 0.4).min(504.0);
        let address_x = ((width - address_w) / 2.0)
            .clamp(address_left, (address_right - address_w).max(address_left));
        let address = Span::new(address_x, address_w);
        let history = Span::new(2.0, trailing);
        let device_w = trailing;
        let device = Span::new(address_w - device_w - 4.0, device_w);
        let field = Span::new(
            history.end() + 2.0,
            (device.x - history.end() - 6.0).max(0.0),
        );

        Self {
            pick,
            navigation,
            address,
            history,
            field,
            device,
            import,
            show_import_label,
            screenshot,
            divider,
            expand,
            more,
            close,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_and_constrained_widths_keep_every_control_in_its_own_span() {
        for width in [
            270.0, 359.0, 360.0, 399.0, 400.0, 480.0, 559.0, 560.0, 1280.0,
        ] {
            let layout = ToolbarLayout::new(width);
            let mut controls = vec![layout.pick];
            controls.extend(layout.navigation.into_iter().flatten());
            controls.extend([
                layout.address,
                layout.import,
                layout.screenshot,
                layout.divider,
                layout.expand,
                layout.more,
                layout.close,
            ]);
            assert!(controls[0].x >= 0.0 && layout.close.end() <= width);
            assert!(
                controls.windows(2).all(|pair| pair[0].end() <= pair[1].x),
                "{width}"
            );
            assert!(layout.history.end() <= layout.field.x, "{width}");
            assert!(
                layout.field.w > 0.0 && layout.field.end() <= layout.device.x,
                "{width}"
            );
            assert!(layout.device.end() <= layout.address.w, "{width}");
        }
    }

    #[test]
    fn breakpoints_keep_navigation_available_in_more_and_only_expand_import() {
        for (width, navigation, import_label) in [
            (360.0, false, false),
            (480.0, true, false),
            (559.0, true, false),
            (560.0, true, true),
            (1280.0, true, true),
        ] {
            let layout = ToolbarLayout::new(width);
            assert_eq!(layout.navigation.is_some(), navigation);
            assert_eq!(layout.show_import_label, import_label);
            assert_eq!(layout.import.w, if import_label { 78.0 } else { 28.0 });
        }
    }

    #[test]
    fn compact_reference_anchors_are_kept_at_nominal_split_width() {
        let layout = ToolbarLayout::new(480.0);
        assert_eq!((HEIGHT, CONTROL_H, CONTROL_Y), (36.0, 28.0, 3.0));
        assert_eq!(layout.address, Span::new(132.0, 153.0));
        assert_eq!(layout.pick.x, 6.0);
        assert_eq!(layout.import.x, 299.0);
        assert_eq!(layout.screenshot.x, 335.0);
        assert_eq!(layout.divider.x, 373.0);
        assert_eq!(layout.expand.x, 384.0);
        assert_eq!(layout.close.x, 448.0);
    }

    #[test]
    fn expanded_browser_centers_a_bounded_address_pill() {
        let layout = ToolbarLayout::new(1264.0);
        assert_eq!(layout.address, Span::new(380.0, 504.0));
        assert_eq!(ToolbarLayout::new(1504.0).address, Span::new(500.0, 504.0));
    }
}
