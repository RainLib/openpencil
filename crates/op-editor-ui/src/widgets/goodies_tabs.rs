//! Localized tab geometry for painting, pointer input, and accessibility.

use std::cell::RefCell;

use op_editor_core::{AssetCenterTab, Locale};

use super::SceneTemplatePanel;
use crate::widgets::{
    panel_control_metrics::CHIP_LABEL_SIZE,
    panel_controls::{segment_rects, segment_track_width},
    prompt_center_panel::estimated_text_width,
    text_metrics::measure_chrome,
};
use crate::{Rect, RenderBackend};

thread_local! {
    // Pointer and accessibility queries do not have a painter. Retain the
    // last logical advances for each locale painted on this render thread.
    static ADVANCES: RefCell<Vec<(Locale, [f32; 5])>> = const { RefCell::new(Vec::new()) };
}

impl SceneTemplatePanel<'_> {
    pub(in crate::widgets) fn measure_tab_labels(&self, backend: &mut dyn RenderBackend) {
        let advances = AssetCenterTab::ALL
            .map(|tab| measure_chrome(backend, self.tab_label(tab), CHIP_LABEL_SIZE).ceil());
        ADVANCES.with_borrow_mut(|cache| {
            if let Some((_, stored)) = cache.iter_mut().find(|(locale, _)| *locale == self.locale) {
                *stored = advances;
            } else {
                cache.push((self.locale, advances));
            }
        });
    }

    fn tab_advances(&self) -> [f32; 5] {
        ADVANCES
            .with_borrow(|cache| {
                cache
                    .iter()
                    .find(|(locale, _)| *locale == self.locale)
                    .map(|(_, widths)| *widths)
            })
            .unwrap_or_else(|| {
                AssetCenterTab::ALL
                    .map(|tab| estimated_text_width(self.tab_label(tab), CHIP_LABEL_SIZE).ceil())
            })
    }

    pub(in crate::widgets) fn tab_track_rect(&self, panel: Rect) -> Rect {
        let track_h = self.tab_track_height_for();
        let width = segment_track_width(&self.tab_advances()).min((panel.size.x - 20.0).max(0.0));
        let row_h = self.tab_row_height_for(panel);
        let y = if row_h == 0.0 {
            (self.header_height_for(panel) - track_h) / 2.0
        } else {
            self.header_height_for(panel) + (row_h - track_h) / 2.0
        };
        Rect::xywh(
            panel.origin.x + (panel.size.x - width) / 2.0,
            panel.origin.y + y,
            width,
            track_h,
        )
    }

    pub(in crate::widgets) fn tab_chip_rects(&self, panel: Rect) -> Vec<(Rect, AssetCenterTab)> {
        segment_rects(self.tab_track_rect(panel), &self.tab_advances())
            .into_iter()
            .zip(AssetCenterTab::ALL)
            .collect()
    }
}
