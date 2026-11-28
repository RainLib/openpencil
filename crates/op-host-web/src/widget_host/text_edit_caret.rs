use super::WidgetHost;

impl WidgetHost {
    pub(crate) fn apply_text_edit_caret(&mut self, forward: bool) -> bool {
        if self.editor_state.ui.text_editing.is_none() {
            return false;
        }
        if self
            .editor_state
            .text_edit_caret_horizontal(forward, self.shift_held, self.now_ms)
        {
            self.mark_dirty();
        }
        true
    }

    pub(crate) fn apply_text_edit_vertical(&mut self, down: bool) -> bool {
        if self.editor_state.ui.text_editing.is_none() {
            return false;
        }
        let ranges = self.canvas_text_edit_ranges();
        if self
            .editor_state
            .text_edit_caret_vertical(down, self.shift_held, &ranges, self.now_ms)
        {
            self.mark_dirty();
        }
        true
    }

    pub(crate) fn apply_text_edit_line_edge(&mut self, forward: bool) -> bool {
        if self.editor_state.ui.text_editing.is_none() {
            return false;
        }
        let ranges = self.canvas_text_edit_ranges();
        if self
            .editor_state
            .text_edit_line_edge(forward, self.shift_held, &ranges, self.now_ms)
        {
            self.mark_dirty();
        }
        true
    }

    fn canvas_text_edit_ranges(&mut self) -> Vec<(usize, usize)> {
        self.refresh_layout_scene();
        let text = self.editor_state.ui.text_edit_input.text();
        let prepared = self.editor_state.ui.text_editing.as_ref().and_then(|id| {
            let node = self.layout_scene.active_page()?.find(id.as_str())?;
            self.scene_cache
                .canvas_line_boxes()
                .get(id.as_str())?
                .emergency_ranges(text, node.bounds.size.x)
        });
        // Keep the web host's existing keyboard behavior for other text.
        prepared.map_or_else(
            || hard_line_ranges(text),
            |ranges| {
                ranges
                    .iter()
                    .map(|range| (range.start, range.end))
                    .collect()
            },
        )
    }
}

fn hard_line_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            ranges.push((start, idx));
            start = idx + ch.len_utf8();
        }
    }
    ranges.push((start, text.len()));
    ranges
}
