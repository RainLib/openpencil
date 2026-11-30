//! Split the existing editor window in AppKit points, with no camera writes.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Partition {
    pub(super) editor: f32,
    pub(super) browser: f32,
    pub(super) expanded: bool,
}

pub(super) const GUTTER: f32 = 8.0;
pub(super) const DEFAULT_WIDTH: f32 = 480.0;
pub(super) const DIVIDER_GAP: f32 = 8.0;
pub(super) const EXPANDED_TOP: f32 = 56.0;

pub(super) fn preferred_width(width: f32) -> f32 {
    width.clamp(360.0, 1200.0)
}

pub(super) fn editor_partition(
    width: f32,
    preferred: f32,
    open: bool,
    expanded: bool,
    owns_window: bool,
) -> Option<Partition> {
    (open && !owns_window)
        .then(|| {
            if expanded {
                Partition::expanded(width)
            } else {
                Partition::new(width, preferred)
            }
        })
        .filter(|split| split.browser >= 270.0)
}

pub(super) fn width_after_divider_drag(window: f64, pointer_x: f64, grab_offset: f64) -> u16 {
    (window - pointer_x - grab_offset - f64::from(GUTTER))
        .round()
        .clamp(0.0, 1200.0) as u16
}

impl Partition {
    pub(super) fn new(width: f32, preferred: f32) -> Self {
        let width = width.max(0.0);
        let browser = preferred_width(preferred)
            .min((width - 320.0 - GUTTER - DIVIDER_GAP).max(0.0))
            .floor();
        Self {
            editor: width
                - browser
                - if browser > 0.0 {
                    GUTTER + DIVIDER_GAP
                } else {
                    0.0
                },
            browser,
            expanded: false,
        }
    }

    pub(super) fn expanded(width: f32) -> Self {
        Self {
            editor: width,
            browser: (width - 2.0 * GUTTER).max(0.0),
            expanded: true,
        }
    }

    pub(super) fn browser_x(self) -> f32 {
        if self.expanded {
            GUTTER
        } else {
            self.editor + DIVIDER_GAP
        }
    }

    pub(super) fn browser_top(self) -> f32 {
        if self.expanded {
            EXPANDED_TOP
        } else {
            GUTTER
        }
    }

    pub(super) fn divider_center(self) -> Option<f32> {
        (!self.expanded && self.browser > 0.0).then_some(self.editor + DIVIDER_GAP * 0.5)
    }

    pub(super) fn body_hit(self, x: f32, y: f32, height: f32) -> bool {
        let start = if self.expanded {
            self.browser_x()
        } else {
            self.editor
        };
        let end = self.browser_x() + self.browser;
        (start..end).contains(&x) && (self.browser_top()..height - GUTTER).contains(&y)
    }

    pub(super) fn divider_hit(self, x: f32, y: f32, height: f32) -> bool {
        self.divider_center().is_some() && self.body_hit(x, y, height) && x < self.browser_x()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Device {
    #[default]
    Responsive,
    Phone,
    Tablet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Preview {
    pub(super) device: Device,
    pub(super) zoom: f64,
    pub(super) scroll: Option<(f64, f64)>,
}

#[cfg(target_os = "macos")]
impl From<op_editor_core::browser_layer::BrowserProperties> for Preview {
    fn from(properties: op_editor_core::browser_layer::BrowserProperties) -> Self {
        Self {
            device: match properties.device_id.as_deref() {
                Some("phone") => Device::Phone,
                Some("tablet-landscape") => Device::Tablet,
                _ => Device::Responsive,
            },
            zoom: properties.page_zoom(),
            scroll: (properties.scroll_x.is_some() || properties.scroll_y.is_some()).then(|| {
                (
                    properties.scroll_x.unwrap_or(0.0),
                    properties.scroll_y.unwrap_or(0.0),
                )
            }),
        }
    }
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
    pub(super) fn preset_id(self) -> Option<&'static str> {
        match self {
            Self::Responsive => None,
            Self::Phone => Some("phone"),
            Self::Tablet => Some("tablet-landscape"),
        }
    }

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
            assert_eq!(split.editor + split.browser + GUTTER + DIVIDER_GAP, width);
            assert!(split.editor >= 320.0);
            assert!((272.0..=480.0).contains(&split.browser));
        }
        assert_eq!(Partition::new(1440.0, DEFAULT_WIDTH).browser, DEFAULT_WIDTH);
        assert_eq!(Partition::new(300.0, DEFAULT_WIDTH).browser, 0.0);
        assert_eq!(Partition::new(2560.0, 1400.0).browser, 1200.0);
    }

    #[test]
    fn divider_is_a_separate_band_and_expanded_browser_leaves_the_titlebar() {
        let split = Partition::new(1520.0, DEFAULT_WIDTH);
        assert_eq!(split.editor, 1024.0);
        assert_eq!(split.divider_center(), Some(1028.0));
        assert_eq!(split.browser_x(), 1032.0);
        assert!(split.divider_hit(1028.0, 100.0, 700.0));
        assert!(!split.divider_hit(1033.0, 100.0, 700.0));
        assert!(!split.body_hit(1023.0, 100.0, 700.0));
        let expanded = Partition::expanded(1520.0);
        assert_eq!(expanded.editor, 1520.0);
        assert_eq!(expanded.browser, 1504.0);
        assert_eq!(expanded.divider_center(), None);
        assert!(!expanded.body_hit(30.0, 55.0, 700.0));
        assert!(expanded.body_hit(30.0, 57.0, 700.0));
    }

    #[test]
    fn play_releases_the_whole_window_without_losing_the_editor_partition() {
        for expanded in [false, true] {
            let layout =
                |owns_window| editor_partition(1_520.0, 480.0, true, expanded, owns_window);
            let edit = layout(false).unwrap();
            assert_eq!(layout(true).map_or(1_520.0, |split| split.editor), 1_520.0);
            assert_eq!(layout(false), Some(edit));
        }
    }

    #[test]
    fn divider_drag_preserves_grab_offset_and_moves_the_two_columns() {
        assert_eq!(width_after_divider_drag(1520.0, 1028.0, 4.0), 480);
        assert_eq!(width_after_divider_drag(1520.0, 1024.0, 8.0), 480);
        assert_eq!(width_after_divider_drag(1520.0, 968.0, 4.0), 540);
        assert_eq!(width_after_divider_drag(1520.0, 1088.0, 4.0), 420);
        assert_eq!(width_after_divider_drag(1520.0, 10.0, 4.0), 1200);
        assert_eq!(Partition::new(1520.0, 540.0).editor, 964.0);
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
