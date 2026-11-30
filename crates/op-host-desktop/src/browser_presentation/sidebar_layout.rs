//! Split the existing editor window in AppKit points, with no camera writes.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Partition {
    pub(super) editor: f32,
    pub(super) browser: f32,
}

pub(super) const GUTTER: f32 = 8.0;
pub(super) const DEFAULT_WIDTH: f32 = 480.0;

pub(super) fn preferred_width(width: f32) -> f32 {
    width.clamp(360.0, 1200.0)
}

impl Partition {
    pub(super) fn new(width: f32, preferred: f32) -> Self {
        let width = width.max(0.0);
        let browser = preferred_width(preferred)
            .min((width - 320.0 - GUTTER).max(0.0))
            .floor();
        Self {
            editor: width - browser - if browser > 0.0 { GUTTER } else { 0.0 },
            browser,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Device {
    #[default]
    Responsive,
    Phone,
    Tablet,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Preview {
    pub(super) device: Device,
    pub(super) zoom: f64,
    pub(super) scroll: Option<(f64, f64)>,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            device: Device::Responsive,
            zoom: 1.0,
            scroll: None,
        }
    }
}

impl Device {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Responsive => Self::Phone,
            Self::Phone => Self::Tablet,
            Self::Tablet => Self::Responsive,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Responsive => "Desktop",
            Self::Phone => "Phone",
            Self::Tablet => "Tablet",
        }
    }

    pub(super) fn preview(self, width: f64, height: f64, zoom: f64) -> (f64, f64, f64) {
        let (target_w, target_h) = match self {
            Self::Responsive => return (width, height, zoom),
            Self::Phone => (390.0, 844.0),
            Self::Tablet => (1180.0, 820.0),
        };
        let fit = (width / target_w).min(height / target_h).clamp(0.0, 1.0);
        (
            (target_w * fit).min(width),
            (target_h * fit).min(height),
            (fit * zoom).max(0.1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divider_never_overlaps_editor_chrome_even_at_minimum_width() {
        for width in [640.0, 800.5, 1024.0, 1280.0, 1440.0, 2560.0] {
            let split = Partition::new(width, DEFAULT_WIDTH);
            assert_eq!(split.editor + split.browser + GUTTER, width);
            assert!(split.editor >= 320.0);
            assert!((272.0..=480.0).contains(&split.browser));
        }
        assert_eq!(Partition::new(1440.0, DEFAULT_WIDTH).browser, DEFAULT_WIDTH);
        assert_eq!(Partition::new(300.0, DEFAULT_WIDTH).browser, 0.0);
        assert_eq!(Partition::new(2560.0, 1400.0).browser, 1200.0);
    }

    #[test]
    fn fit_zoom_holds_distinct_css_breakpoints_and_can_be_changed() {
        for (device, css_size) in [
            (Device::Phone, (390.0, 844.0)),
            (Device::Tablet, (1180.0, 820.0)),
        ] {
            for pane_width in [272.0, 480.0] {
                let (w, h, fit) = device.preview(pane_width, 600.0, 1.0);
                assert!((w / fit - css_size.0).abs() < 0.01);
                assert!((h / fit - css_size.1).abs() < 0.01);
                assert!(w <= pane_width && h <= 600.0);
                assert_eq!(device.preview(pane_width, 600.0, 1.25), (w, h, fit * 1.25));
            }
        }
        assert_eq!(
            Device::Responsive.preview(480.0, 650.0, 1.0),
            (480.0, 650.0, 1.0)
        );
        assert_eq!(Device::Responsive.next().next().next(), Device::Responsive);
        assert_eq!(Device::Tablet.label(), "Tablet");
    }
}
