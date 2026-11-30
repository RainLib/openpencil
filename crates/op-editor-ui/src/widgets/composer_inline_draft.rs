//! Layout for mixed text and layer atoms. It never constructs a marker-filled
//! string. Every caret, hit, selection and IME anchor reads the same rows.

use super::ai_chat_input_text::{MeasureOnlyBackend, INPUT_MAX_LINES};
use super::icons::{draw_icon, Icon};
use super::{AIChatHit, AIChatPlaceholder, PaintCx};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};
use jian_core::text_input::Selection;
use op_editor_core::{EditorState, PenNodeExt};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

pub(super) const LINE_H: f32 = 19.5;
const FONT: f32 = 13.0;
const FAMILY: &str = "Inter";
const TOKEN_H: f32 = 16.0;
const TOKEN_OFFSET_Y: f32 = 1.05;
const GLYPH_ADVANCE: f32 = 16.0;
const GROUP_GLYPH_ADVANCE: f32 = 18.5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LayerLabel {
    pub(super) offset: usize,
    pub(super) label: String,
    pub(super) icon: Icon,
}

impl LayerLabel {
    fn label_x(&self) -> f32 {
        if self.icon == Icon::Layers {
            GROUP_GLYPH_ADVANCE
        } else {
            GLYPH_ADVANCE
        }
    }
}

pub(super) fn labels(state: &EditorState) -> Vec<LayerLabel> {
    use super::layer_panel_walkers::{icon_for_node, kind_label};
    use op_editor_core::walkers::find_node;

    state
        .chat
        .draft_layer_atoms()
        .iter()
        .filter_map(|atom| {
            let (label, icon) = if let [id] = &atom.ids[..] {
                let node = find_node(state.active_children(), id).or_else(|| {
                    state
                        .doc
                        .pages
                        .as_ref()?
                        .iter()
                        .find_map(|page| find_node(&page.children, id))
                });
                let label = node.map_or_else(
                    || id.as_str().to_owned(),
                    |node| {
                        node.base()
                            .name
                            .as_deref()
                            .filter(|name| !name.trim().is_empty())
                            .unwrap_or_else(|| kind_label(node))
                            .to_owned()
                    },
                );
                (label, node.map_or(Icon::Square, icon_for_node))
            } else {
                // The professional draft uses the inline count, not the
                // Inspector's localized "2 selected" status.
                (format!("{} nodes", atom.ids.len()), Icon::Layers)
            };
            Some(LayerLabel {
                offset: atom.offset,
                label,
                icon,
            })
        })
        .collect()
}

#[derive(Clone, PartialEq, Eq)]
struct Content {
    owner: u64,
    text: String,
    atoms: Vec<LayerLabel>,
    layer_chips: bool,
}

struct Draft {
    content: Content,
    selection: Selection,
    preedit: Option<(Range<usize>, usize)>,
}

impl Draft {
    fn new(panel: &AIChatPlaceholder<'_>) -> Self {
        let mut atoms = panel.inline_layer_labels.clone();
        let mut selection = panel.state.draft_selection();
        let mut preedit = None;
        if let Some(composition) = panel.state.input.composition() {
            let (a, b) = selection.ordered();
            let len = composition.text.len();
            atoms.retain_mut(|atom| {
                if atom.offset < a {
                    true
                } else if atom.offset >= b {
                    atom.offset = atom.offset - (b - a) + len;
                    true
                } else {
                    false
                }
            });
            selection = Selection::caret(a + composition.cursor);
            preedit = Some((a..a + len, b));
        }
        Self {
            content: Content {
                owner: panel.state.instance_id(),
                text: panel.state.input.effective_text(),
                atoms,
                layer_chips: panel.workbench,
            },
            selection,
            preedit,
        }
    }

    fn input_offset(&self, display: usize) -> usize {
        if let Some((range, old_end)) = &self.preedit {
            if display >= range.end {
                return display - range.end + old_end;
            } else if display > range.start {
                return range.start;
            }
        }
        display
    }
}

#[derive(Default)]
struct Layout {
    rows: Vec<Row>,
}

struct Row {
    start: usize,
    // UTF-8 boundaries for text, and the two sides of every layer atom.
    stops: Vec<(usize, f32)>,
    fragments: Vec<Fragment>,
}

enum Fragment {
    Text { x: f32, text: Range<usize> },
    Layer { x: f32, w: f32, index: usize },
}

impl Row {
    fn new(start: usize) -> Self {
        Self {
            start,
            stops: vec![(start, 0.0)],
            fragments: Vec::new(),
        }
    }

    fn last_stop(&self) -> (usize, f32) {
        *self.stops.last().unwrap()
    }

    fn offset_at(&self, x: f32) -> usize {
        self.stops
            .windows(2)
            .find_map(|pair| (x < (pair[0].1 + pair[1].1) * 0.5).then_some(pair[0].0))
            .unwrap_or_else(|| self.last_stop().0)
    }

    fn x_at(&self, offset: usize) -> f32 {
        let i = self.stops.partition_point(|(byte, _)| *byte <= offset);
        self.stops[i.saturating_sub(1)].1
    }
}

fn measure(backend: &mut dyn RenderBackend, text: &str) -> f32 {
    backend.measure_text_family_styled(text, FONT, FAMILY, 400, false)
}

struct Builder<'a> {
    backend: &'a mut dyn RenderBackend,
    layout: Layout,
    max_width: f32,
    run: Option<(f32, usize)>,
    text: &'a str,
}

impl Builder<'_> {
    fn row(&mut self) -> &mut Row {
        self.layout.rows.last_mut().unwrap()
    }

    fn newline(&mut self, offset: usize) {
        self.run = None;
        self.layout.rows.push(Row::new(offset));
    }

    fn text(&mut self, range: Range<usize>, atoms_before: usize) {
        let mut start = range.start;
        while start < range.end {
            let rest = &self.text[start..range.end];
            let first = rest.chars().next().unwrap();
            if first == '\n' {
                start += 1;
                self.newline(start + atoms_before);
                continue;
            }
            let end = start
                + rest
                    .char_indices()
                    .skip(1)
                    .find_map(|(i, c)| {
                        (c == '\n' || c.is_whitespace() != first.is_whitespace()).then_some(i)
                    })
                    .unwrap_or(rest.len());
            if self.full_if_text(start, end) && self.row().last_stop().1 > 0.0 {
                self.newline(start + atoms_before);
            }
            for (i, ch) in self.text[start..end].char_indices() {
                let a = start + i;
                let b = a + ch.len_utf8();
                if self.full_if_text(a, b) && self.row().last_stop().1 > 0.0 {
                    self.newline(a + atoms_before);
                }
                let (x, run_start) = self.run.unwrap_or_else(|| (self.row().last_stop().1, a));
                let advance = measure(self.backend, &self.text[run_start..b]);
                self.row().stops.push((b + atoms_before, x + advance));
                if self.run.is_some() {
                    if let Some(Fragment::Text { text, .. }) = self.row().fragments.last_mut() {
                        text.end = b;
                    }
                } else {
                    self.row().fragments.push(Fragment::Text { x, text: a..b });
                    self.run = Some((x, a));
                }
            }
            start = end;
        }
    }

    fn full_if_text(&mut self, start: usize, end: usize) -> bool {
        let (x, run_start) = self
            .run
            .unwrap_or_else(|| (self.row().last_stop().1, start));
        x + measure(self.backend, &self.text[run_start..end]) > self.max_width
    }

    fn atom(&mut self, atom: &LayerLabel, index: usize) {
        self.run = None;
        let w = (atom.label_x() + measure(self.backend, &atom.label)).min(self.max_width);
        let mut x = self.row().last_stop().1;
        if x > 0.0 && x + w > self.max_width {
            self.newline(atom.offset);
            x = 0.0;
        }
        self.row().fragments.push(Fragment::Layer { x, w, index });
        self.row().stops.push((atom.offset + 1, x + w));
    }
}

fn build(content: &Content, width: f32, backend: &mut dyn RenderBackend) -> Layout {
    let mut builder = Builder {
        backend,
        max_width: width.max(1.0),
        run: None,
        text: &content.text,
        layout: Layout {
            rows: vec![Row::new(0)],
        },
    };
    let mut consumed = 0;
    for (index, atom) in content.atoms.iter().enumerate() {
        let at = atom.offset - index;
        builder.text(consumed..at, index);
        if content.layer_chips {
            // The professional card paints atoms above the draft. Keep
            // both logical edges for Backspace, selection, undo and IME,
            // but give the atom no width in the author's text.
            let row = builder.row();
            let x = row.last_stop().1;
            row.stops.push((atom.offset + 1, x));
        } else {
            builder.atom(atom, index);
        }
        consumed = at;
    }
    builder.text(consumed..content.text.len(), content.atoms.len());
    builder.layout
}

struct Measured {
    content: Content,
    width: f32,
    layout: Rc<Layout>,
}

thread_local! {
    // The app paints through the actual font resolver. Reuse that layout for
    // pointer and IME probes, which do not receive a Painter. Before a new
    // draft has painted, a same-input estimate keeps field ownership intact.
    static PAINTED: RefCell<Vec<Measured>> = const { RefCell::new(Vec::new()) };
}

fn layout(content: &Content, width: f32, backend: Option<&mut dyn RenderBackend>) -> Rc<Layout> {
    if let Some(backend) = backend {
        let layout = Rc::new(build(content, width, backend));
        PAINTED.with(|slot| {
            let mut slot = slot.borrow_mut();
            slot.retain(|item| item.content.owner != content.owner || item.width != width);
            if slot.len() >= 4 {
                slot.remove(0);
            }
            slot.push(Measured {
                content: content.clone(),
                width,
                layout: layout.clone(),
            });
        });
        return layout;
    }
    PAINTED.with(|slot| {
        if let Some(cached) = slot
            .borrow()
            .iter()
            .find(|item| item.width == width && item.content == *content)
        {
            return cached.layout.clone();
        }
        Rc::new(build(content, width, &mut MeasureOnlyBackend))
    })
}

pub(super) fn line_count(panel: &AIChatPlaceholder<'_>, width: f32) -> usize {
    let draft = Draft::new(panel);
    layout(&draft.content, width, None)
        .rows
        .len()
        .min(INPUT_MAX_LINES)
}

/// Remember the compact width as well as the current stacked one. Once
/// measured, changing the card height cannot switch the compact probe back
/// to an estimate and oscillate between the two heights.
pub(super) fn measure_compact_width(
    panel: &AIChatPlaceholder<'_>,
    width: f32,
    backend: &mut dyn RenderBackend,
) {
    let draft = Draft::new(panel);
    let _ = layout(&draft.content, width, Some(backend));
}

struct View {
    draft: Draft,
    layout: Rc<Layout>,
    rect: Rect,
    first_y: f32,
    clip: Rect,
    caret_row: usize,
    scroll: f32,
    max_scroll: f32,
}

impl View {
    fn new(
        panel: &AIChatPlaceholder<'_>,
        rect: Rect,
        backend: Option<&mut dyn RenderBackend>,
    ) -> Self {
        let draft = Draft::new(panel);
        let layout = layout(&draft.content, rect.size.x, backend);
        let caret_row = layout
            .rows
            .partition_point(|row| row.start <= draft.selection.focus)
            .saturating_sub(1);
        let visible = if panel.workbench {
            (rect.size.y / LINE_H).floor().max(1.0) as usize
        } else {
            super::ai_chat_input_text::rows_in_area(rect.size.y)
        }
        .min(layout.rows.len());
        let max_scroll = (layout.rows.len() - visible) as f32 * LINE_H;
        let stored = panel.state.input_scroll.clamp(0.0, max_scroll);
        let mut scroll = stored;
        if panel.state.input_scroll_follows_caret() {
            let line_top = caret_row as f32 * LINE_H;
            scroll = stored
                .min(line_top)
                .max(line_top - (visible - 1) as f32 * LINE_H);
        }
        let first_y =
            rect.origin.y + ((rect.size.y - (visible as f32 * LINE_H + 1.5)) / 2.0).max(0.0);
        let clip = if max_scroll > 0.0 {
            Rect::xywh(
                rect.origin.x,
                first_y,
                rect.size.x,
                rect.size.y.min(visible as f32 * LINE_H + 1.5),
            )
        } else {
            rect
        };
        Self {
            draft,
            layout,
            rect,
            first_y,
            clip,
            caret_row,
            scroll,
            max_scroll,
        }
    }

    fn row_top(&self, index: usize) -> f32 {
        self.first_y + index as f32 * LINE_H - self.scroll
    }

    fn layer_rect(&self, row: usize, x: f32, w: f32) -> Rect {
        Rect::xywh(
            self.rect.origin.x + x,
            self.row_top(row) + TOKEN_OFFSET_Y,
            w,
            TOKEN_H,
        )
    }

    fn caret(&self) -> Rect {
        let offset = self.draft.selection.focus;
        let x = self.layout.rows[self.caret_row].x_at(offset);
        Rect::xywh(
            self.rect.origin.x + x,
            self.row_top(self.caret_row) + TOKEN_OFFSET_Y,
            1.5,
            TOKEN_H,
        )
    }
}

pub(super) fn caret_rect(panel: &AIChatPlaceholder<'_>, rect: Rect) -> Rect {
    let view = View::new(panel, rect, None);
    let mut caret = view.caret();
    caret.origin.y = caret.origin.y.clamp(
        rect.origin.y,
        (rect.origin.y + rect.size.y - TOKEN_H).max(rect.origin.y),
    );
    caret
}

pub(super) fn sidebar_input(rect: Rect) -> Rect {
    const PAD: f32 = super::ai_chat_input_text::INPUT_TEXT_X_PAD;
    Rect::xywh(
        rect.origin.x + PAD,
        rect.origin.y,
        (rect.size.x - 2.0 * PAD).max(0.0),
        rect.size.y,
    )
}

impl AIChatPlaceholder<'_> {
    fn inline_input(&self, input: Rect) -> Option<Rect> {
        if self.workbench {
            Some(input)
        } else if self.state.has_inline_layer_context() {
            Some(sidebar_input(input))
        } else {
            None
        }
    }

    pub fn input_caret_rect(&self, rect: Rect) -> Rect {
        let input = self.input_text_rect(rect);
        if let Some(inline) = self.inline_input(input) {
            return caret_rect(self, inline);
        }
        super::ai_chat_input_text::input_caret_rect(self.state, input, input.size.y)
    }

    /// Resolved (current, max) scroll. Wheel deltas apply to the viewport
    /// already adjusted for the caret, not the raw user-scroll value.
    pub fn input_scroll_state(&self, rect: Rect) -> (f32, f32) {
        let input = self.input_text_rect(rect);
        if let Some(inline) = self.inline_input(input) {
            return scroll(self, inline);
        }
        let view =
            super::ai_chat_input_text::measured_input_text_view(self.state, input, input.size.y);
        (view.scroll, view.max_scroll)
    }

    /// Draft position reached by stepping up or down one visual line.
    pub fn input_vertical_caret_offset(&self, rect: Rect, down: bool) -> Option<usize> {
        let input = self.input_text_rect(rect);
        if let Some(inline) = self.inline_input(input) {
            return Some(vertical_offset(self, inline, down));
        }
        super::ai_chat_input_text::vertical_caret_offset(self.state, input, input.size.y, down)
    }

    /// Announce inline references in reading order without introducing
    /// buttons or stops into the composer keyboard sequence.
    pub(crate) fn append_inline_layers_to_access_tree(
        &self,
        tree: &mut accesskit::TreeUpdate,
        dock: Rect,
    ) {
        use accesskit::{Node, NodeId, Role};
        if self.workbench || self.inline_layer_labels.is_empty() {
            return;
        }
        let Some(rect) = self.inline_input(self.input_text_rect(dock)) else {
            return;
        };
        let view = View::new(self, rect, None);
        let mut children = Vec::new();
        for (row, line) in view.layout.rows.iter().enumerate() {
            for fragment in &line.fragments {
                let Fragment::Layer { x, w, index } = *fragment else {
                    continue;
                };
                let rect = view.layer_rect(row, x, w);
                if rect.size.x <= 0.0
                    || rect.origin.y < view.clip.origin.y
                    || rect.origin.y + rect.size.y > view.clip.origin.y + view.clip.size.y
                {
                    continue;
                }
                let id = NodeId(0x1100_0000 + index as u64);
                let mut label = Node::new(Role::Label);
                label.set_label(view.draft.content.atoms[index].label.clone());
                label.set_bounds(accesskit::Rect {
                    x0: f64::from(rect.origin.x),
                    y0: f64::from(rect.origin.y),
                    x1: f64::from(rect.origin.x + rect.size.x),
                    y1: f64::from(rect.origin.y + rect.size.y),
                });
                tree.nodes.push((id, label));
                children.push(id);
            }
        }
        if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == self.id.0) {
            let mut existing = root.children().to_vec();
            existing.extend(children);
            root.set_children(existing);
        }
    }
}

pub(super) fn scroll(panel: &AIChatPlaceholder<'_>, rect: Rect) -> (f32, f32) {
    let view = View::new(panel, rect, None);
    (view.scroll, view.max_scroll)
}

pub(super) fn vertical_offset(panel: &AIChatPlaceholder<'_>, rect: Rect, down: bool) -> usize {
    let view = View::new(panel, rect, None);
    let index = if down {
        Some(view.caret_row + 1)
    } else {
        view.caret_row.checked_sub(1)
    };
    index
        .and_then(|i| view.layout.rows.get(i))
        .map(|row| row.offset_at(view.caret().origin.x - rect.origin.x))
        .map(|at| view.draft.input_offset(at))
        .unwrap_or_else(|| if down { panel.state.draft_end() } else { 0 })
}

pub(super) fn hit(panel: &AIChatPlaceholder<'_>, rect: Rect, point: Point2D) -> AIChatHit {
    if !rect.contains(point) {
        return AIChatHit::FocusInput;
    }
    let view = View::new(panel, rect, None);
    let row_i = ((point.y - view.row_top(0)) / LINE_H).floor().max(0.0) as usize;
    let row_i = row_i.min(view.layout.rows.len() - 1);
    let row = &view.layout.rows[row_i];
    for fragment in &row.fragments {
        if let Fragment::Layer { x, w, index } = *fragment {
            if view.layer_rect(row_i, x, w).contains(point) {
                let at = view.draft.content.atoms[index].offset;
                let edge = at + usize::from(point.x >= rect.origin.x + x + w * 0.5);
                return AIChatHit::SelectDraftLayer(
                    view.draft.input_offset(at),
                    view.draft.input_offset(edge),
                );
            }
        }
    }
    let at = row.offset_at(point.x - rect.origin.x);
    AIChatHit::SelectInputText(view.draft.input_offset(at))
}

pub(super) fn paint(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    focused: bool,
) {
    let view = View::new(panel, rect, Some(&mut *cx.backend));
    let (a, b) = view.draft.selection.ordered();
    cx.backend.save();
    cx.backend.clip_rect(view.clip);
    for (i, row) in view.layout.rows.iter().enumerate() {
        let y = view.row_top(i);
        if y + LINE_H < rect.origin.y || y > rect.origin.y + rect.size.y {
            continue;
        }
        if focused && a < b && a < row.last_stop().0 && b > row.start {
            let start = rect.origin.x + row.x_at(a);
            let width = rect.origin.x + row.x_at(b) - start;
            cx.backend.fill_rect(
                Rect::xywh(start, y + TOKEN_OFFSET_Y, width, TOKEN_H),
                panel.theme.row_selected_primary,
            );
        }
        for frag in &row.fragments {
            match frag {
                Fragment::Text { x, text } => paint_run(
                    cx,
                    &view.draft.content.text[text.clone()],
                    rect.origin.x + x,
                    y,
                    panel.theme.foreground,
                ),
                Fragment::Layer { x, w, index } => {
                    let layer = &view.draft.content.atoms[*index];
                    paint_layer(
                        panel,
                        cx,
                        view.layer_rect(i, *x, *w),
                        layer,
                        focused && a <= layer.offset && layer.offset < b,
                    );
                }
            }
        }
        if let Some((range, _)) = &view.draft.preedit {
            if range.start < row.last_stop().0 && range.end > row.start {
                let y = y + TOKEN_OFFSET_Y + TOKEN_H;
                let x = rect.origin.x;
                cx.backend.stroke_line(
                    Point2D::new(x + row.x_at(range.start), y),
                    Point2D::new(x + row.x_at(range.end), y),
                    panel.theme.foreground,
                    1.0,
                );
            }
        }
    }
    if view.draft.content.text.is_empty()
        && (panel.workbench || view.draft.content.atoms.is_empty())
    {
        let label =
            crate::util::ellipsize_to_width(&panel.label_input_placeholder, rect.size.x, |text| {
                measure(cx.backend, text)
            });
        paint_run(
            cx,
            &label,
            rect.origin.x,
            view.first_y,
            panel.theme.muted_foreground,
        );
    }
    if focused && a == b && panel.state.input.caret_visible(panel.now_ms) {
        cx.backend.fill_rect(view.caret(), panel.theme.foreground);
    }
    cx.backend.restore();
}

fn paint_run(cx: &mut PaintCx<'_>, text: &str, x: f32, top: f32, color: Color) {
    let run = TextLayout::single_run(text, FAMILY, FONT, color.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(&run, Point2D::new(x, top + 13.55));
}

fn paint_layer(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    layer: &LayerLabel,
    selected: bool,
) {
    let dark = panel.theme.background.r < 0.5;
    let color = if dark {
        Color::rgb_u8(200, 200, 200)
    } else {
        Color::rgb_u8(2, 2, 2)
    };
    // The layer span's 16px inline box contributes no padding/border to
    // line layout. Its interior glyph and subtle backing are decoration.
    let label_x = layer.label_x();
    if rect.size.x < label_x {
        return;
    }
    let backing = Rect::xywh(
        rect.origin.x + 2.0,
        rect.origin.y - 1.5,
        rect.size.x - 4.0,
        19.0,
    );
    let (fill, stroke) = if dark {
        (Color::rgb_u8(63, 63, 70), Color::rgb_u8(76, 76, 83))
    } else {
        (Color::rgb_u8(244, 244, 245), Color::rgb_u8(228, 228, 231))
    };
    cx.backend.fill_round_rect(backing, 4.0, fill);
    cx.backend.stroke_round_rect(backing, 4.0, stroke, 1.0);
    if selected {
        cx.backend
            .fill_round_rect(backing, 4.0, panel.theme.row_selected_primary);
    }
    draw_icon(
        cx.backend,
        layer.icon,
        rect.origin + Point2D::new(3.0, 1.0),
        14.0,
        color,
        1.25,
    );
    let label = crate::util::ellipsize_to_width(&layer.label, rect.size.x - label_x + 0.01, |s| {
        measure(cx.backend, s)
    });
    paint_run(
        cx,
        &label,
        rect.origin.x + label_x,
        rect.origin.y - TOKEN_OFFSET_Y,
        color,
    );
}

#[cfg(test)]
#[path = "composer_inline_draft_tests.rs"]
mod tests;
