use crate::widgets::property_panel_sections as sections;
use crate::widgets::{PropertyPanel, PropertyPanelAction};
use crate::{Point2D, Rect};
use op_editor_core::primary_gradient::StopColorFormat;
use op_editor_core::{primary_gradient as model, EditorState};

const WIDTH: f32 = 264.0;
const FIXED_HEIGHT: f32 = 177.0;
pub(super) const ROW_PITCH: f32 = 28.0;

pub(crate) fn name_rect(panel: Rect, y: f32) -> Rect {
    Rect::xywh(
        panel.origin.x + 16.0,
        y + 3.0,
        (panel.size.x - 32.0).max(0.0),
        24.0,
    )
}

pub fn entry_rect(panel: &PropertyPanel, inspector: Rect) -> Option<Rect> {
    if !panel.primary_linear_editor || panel.tab != op_editor_core::PropertyTab::Design {
        return None;
    }
    let entry = sections::action_button_rects_with_fill_picker(
        panel.scrolled_rect(inspector),
        panel.visible_sections(),
        &panel.snapshot.effects,
        &panel.snapshot.fills,
        &panel.snapshot.interactions,
        false,
        0,
        false,
        false,
        false,
        false,
        false,
    )
    .into_iter()
    .find_map(|(action, r)| {
        (action == PropertyPanelAction::TogglePrimaryLinearGradient).then_some(r)
    })?;
    let y = entry.origin.y + entry.size.y / 2.0;
    (entry.size.x > 0.0
        && y >= inspector.origin.y + panel.pinned_height()
        && y <= inspector.origin.y + inspector.size.y)
        .then_some(entry)
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub frame: Rect,
    pub entry: Rect,
    pub count: usize,
    pub scroll: f32,
    viewport: (f32, f32),
}

#[derive(Clone, Copy)]
pub(super) struct Row {
    pub wash: Rect,
    pub position: Rect,
    pub hex: Rect,
    pub swatch: Rect,
    pub opacity: Rect,
    pub remove: Rect,
}

#[derive(Clone, Copy)]
pub(super) struct Nested {
    pub frame: Rect,
    pub sv: Rect,
    pub hue: Rect,
    pub alpha: Rect,
    pub format: Rect,
    pub format_menu: Rect,
}

impl Nested {
    pub fn input(self, format: StopColorFormat, index: usize) -> Rect {
        let (x, width) = match format {
            StopColorFormat::Rgba | StopColorFormat::Hsl => (index as f32 * 51.5, 45.5),
            StopColorFormat::Hex => (0.0, 80.0),
            StopColorFormat::Css => (0.0, 168.0),
        };
        Rect::xywh(
            self.frame.origin.x + 13.0 + x,
            self.frame.origin.y + 261.0,
            width,
            24.0,
        )
    }

    pub fn format_option(self, index: usize) -> Rect {
        Rect::xywh(
            self.format_menu.origin.x + 4.0,
            self.format_menu.origin.y + 4.0 + index as f32 * 28.0,
            118.0,
            28.0,
        )
    }
}

impl Layout {
    pub fn from_editor(
        state: &EditorState,
        panel: &PropertyPanel,
        inspector: Rect,
        w: f32,
        h: f32,
    ) -> Option<Self> {
        let ui = model::session(state)?;
        let entry = entry_rect(panel, inspector)?;
        Some(Self::new(
            inspector,
            entry,
            model::stops(state)?.len(),
            ui.scroll,
            w,
            h,
        ))
    }

    pub fn new(inspector: Rect, entry: Rect, count: usize, scroll: f32, w: f32, h: f32) -> Self {
        let height =
            (FIXED_HEIGHT + ROW_PITCH * count as f32).min((h - 16.0).max(FIXED_HEIGHT + ROW_PITCH));
        let x = (inspector.origin.x - WIDTH - 4.0).clamp(8.0, (w - WIDTH - 8.0).max(8.0));
        let y = (entry.origin.y + (entry.size.y - height) / 2.0)
            .clamp(8.0, (h - height - 8.0).max(8.0));
        let frame = Rect::xywh(x, y, WIDTH, height);
        let scroll = scroll.clamp(
            0.0,
            (count as f32 * ROW_PITCH - (height - FIXED_HEIGHT)).max(0.0),
        );
        Self {
            frame,
            entry,
            count,
            scroll,
            viewport: (w, h),
        }
    }

    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::xywh(self.frame.origin.x + x, self.frame.origin.y + y, w, h)
    }

    pub(super) fn tab(self, i: usize) -> Rect {
        self.rect(14.0 + i as f32 * 52.25, 14.0, 51.25, 22.0)
    }
    pub(super) fn tabs_bg(self) -> Rect {
        self.rect(13.0, 13.0, 210.0, 24.0)
    }
    pub(super) fn blend(self) -> Rect {
        self.rect(227.0, 13.0, 24.0, 24.0)
    }
    pub(super) fn selector(self) -> Rect {
        self.rect(13.0, 62.0, 238.0, 24.0)
    }
    pub(super) fn menu_row(self, i: usize) -> Rect {
        self.rect(9.0, 55.0 + i as f32 * 30.0, 236.0, 30.0)
    }
    pub(super) fn rail(self) -> Rect {
        self.rect(13.0, 106.0, 238.0, 24.0)
    }
    pub(super) fn add(self) -> Rect {
        self.rect(227.0, 137.0, 24.0, 24.0)
    }
    pub(super) fn stops_label(self) -> Rect {
        self.rect(13.0, 137.0, 90.0, 24.0)
    }
    pub(super) fn handle(self, offset: f32) -> Rect {
        self.rect(3.0 + 238.0 * offset.clamp(0.0, 1.0), 94.0, 20.0, 24.0)
    }
    pub(super) fn row(self, i: usize) -> Row {
        let y = 166.0 + i as f32 * ROW_PITCH - self.scroll;
        Row {
            wash: self.rect(1.0, y - 2.0, 262.0, 28.0),
            position: self.rect(13.0, y, 56.0, 24.0),
            hex: self.rect(73.0, y, 93.0, 24.0),
            opacity: self.rect(167.0, y, 56.0, 24.0),
            remove: self.rect(227.0, y, 24.0, 24.0),
            swatch: self.rect(77.0, y + 4.0, 16.0, 16.0),
        }
    }
    pub(super) fn row_list(self) -> Rect {
        self.rect(1.0, 164.0, 262.0, self.frame.size.y - FIXED_HEIGHT)
    }
    pub(super) fn rows(self) -> impl Iterator<Item = usize> {
        let start = (self.scroll / ROW_PITCH).floor() as usize;
        let len = ((self.row_list().size.y + self.scroll % ROW_PITCH) / ROW_PITCH).ceil() as usize;
        start..(start + len).min(self.count)
    }
    pub(super) fn max_scroll(self) -> f32 {
        (ROW_PITCH * self.count as f32 - self.row_list().size.y).max(0.0)
    }
    pub(super) fn reveal(self, i: usize) -> f32 {
        let top = ROW_PITCH * i as f32;
        self.scroll
            .max(top + ROW_PITCH - self.row_list().size.y)
            .min(top)
            .clamp(0.0, self.max_scroll())
    }

    pub(super) fn nested(self, i: usize) -> Nested {
        let row = self.row(i);
        let x = (row.swatch.origin.x + 8.0 - 113.0).clamp(8.0, (self.viewport.0 - 234.0).max(8.0));
        let y = (row.hex.origin.y - 298.0).clamp(8.0, (self.viewport.1 - 306.0).max(8.0));
        let rect = |dx, dy, w, h| Rect::xywh(x + dx, y + dy, w, h);
        Nested {
            frame: rect(0.0, 0.0, 226.0, 298.0),
            sv: rect(13.0, 13.0, 200.0, 156.0),
            hue: rect(13.0, 175.0, 200.0, 16.0),
            alpha: rect(13.0, 197.0, 200.0, 16.0),
            format: rect(43.0, 225.0, 60.0, 24.0),
            format_menu: Rect::xywh(
                x + 39.0,
                (y + 218.0).min((self.viewport.1 - 128.0).max(8.0)),
                126.0,
                120.0,
            ),
        }
    }

    pub(super) fn hit_rail(self, at: Point2D) -> f32 {
        let rail = self.rail();
        (((at.x - rail.origin.x) / rail.size.x).clamp(0.0, 1.0) * 100.0).round() / 100.0
    }
}
