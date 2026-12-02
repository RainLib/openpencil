//! One layout for the painted ASCII Motion Inspector, real text hits,
//! ordered keyboard fields, and accessible bounds.

use super::{shape_paint, PropertyPanel, PropertyPanelAction as A};
use crate::widgets::editor_navigation_host::NavigationHost;
use crate::widgets::icons::Icon;
use crate::widgets::property_panel_commit::{self as commit, InspectorTabStop};
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Point2D, Rect};
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use jian_ops_schema::style::ShaderTexture;
use op_editor_core::{ascii_motion::Field, EditorState, PropertyFocus as F};

mod sources;

const INSET: f32 = 16.0;
const RIGHT_INSET: f32 = 14.0;
const FIRST_ROW: f32 = 114.0;
const ROW_CLIP_TOP: f32 = 72.0;
const ROW_H: f32 = 24.0;
const ROW_PITCH: f32 = 32.0;
const FONT: f32 = 11.0;
pub(super) const HEIGHT: f32 = 218.0;

const ROW_ID: u64 = 43_592;
const CLOSE_ID: u64 = ROW_ID + Field::ALL.len() as u64;

pub(super) struct Values {
    fields: [f32; 3],
    sources: sources::Sources,
}

impl Values {
    pub(super) fn for_editor(state: &EditorState) -> Option<Self> {
        let (_, effect) = state.focused_ascii_motion_effect()?;
        Some(Self {
            fields: Field::ALL.map(|field| field.value(effect)),
            sources: sources::Sources::for_editor(state, effect),
        })
    }

    fn display(&self, field: Field) -> String {
        field.display(self.fields[field as usize])
    }

    pub(super) fn height(&self) -> f32 {
        HEIGHT + self.sources.extra_height()
    }
}

pub(crate) struct Layout {
    panel: Rect,
    scrolled: Rect,
}

impl Layout {
    fn band(rect: Rect, top: f32, h: f32) -> Rect {
        Rect::xywh(
            rect.origin.x + INSET,
            rect.origin.y + top,
            (rect.size.x - INSET - RIGHT_INSET).max(0.0),
            h,
        )
    }

    fn close(&self) -> Rect {
        let header = Self::band(self.panel, 46.0, ROW_H);
        Rect::xywh(
            header.origin.x + header.size.x - ROW_H,
            header.origin.y,
            ROW_H,
            ROW_H,
        )
    }

    fn source_layout(&self) -> sources::Layout {
        sources::Layout::new(
            Self::band(self.scrolled, 80.0, 22.0),
            Self::band(self.scrolled, HEIGHT - 4.0, ROW_H),
            self.panel.origin.y + ROW_CLIP_TOP,
            self.panel.origin.y + self.panel.size.y,
        )
    }

    pub(super) fn action_at(&self, panel: &PropertyPanel, point: Point2D) -> Option<A> {
        if !self.panel.contains(point) {
            return None;
        }
        if self.close().contains(point) {
            return Some(A::CloseAsciiMotionPane);
        }
        let values = panel.ascii_motion.as_ref()?;
        self.source_layout()
            .hit(&values.sources, point)
            .map(A::SetAsciiMotionSource)
    }

    pub(crate) fn fields(&self) -> impl Iterator<Item = (F, Rect)> + '_ {
        Field::ALL.into_iter().enumerate().map(|(i, field)| {
            let row = Self::band(self.scrolled, FIRST_ROW + i as f32 * ROW_PITCH, ROW_H);
            (F::AsciiMotion(field), row)
        })
    }

    pub(super) fn focus_at(&self, point: Point2D) -> Option<F> {
        let top = self.panel.origin.y + ROW_CLIP_TOP;
        self.fields()
            .find_map(|(focus, row)| (point.y >= top && row.contains(point)).then_some(focus))
    }

    pub(crate) fn input_rect(&self, field: Field) -> Option<Rect> {
        self.fields().find_map(|(focus, row)| {
            if focus != F::AsciiMotion(field) {
                return None;
            }
            let width = (row.size.x * 0.55).min(104.0);
            Some(Rect::xywh(
                row.origin.x + row.size.x - width,
                row.origin.y,
                width,
                row.size.y,
            ))
        })
    }

    pub(super) fn paint(
        &self,
        cx: &mut PaintCx<'_>,
        panel: &PropertyPanel,
        edit: &EditContext<'_>,
    ) {
        let theme = &panel.theme;
        let top = Self::band(self.panel, 8.0, ROW_H);
        let node_name = if panel.snapshot.name.is_empty() {
            &panel.snapshot.kind
        } else {
            &panel.snapshot.name
        };
        shape_paint::text(cx, top, node_name, 0.0, FONT, theme.foreground);
        let body = panel.scrolling_viewport(self.panel);
        shape_paint::divider(cx, theme, self.panel, body.origin.y);
        cx.backend.save();
        cx.backend.clip_rect(body);
        let mut heading = Self::band(self.panel, 46.0, ROW_H);
        heading.size.x -= ROW_H;
        shape_paint::text(cx, heading, "ASCII Motion", 0.0, FONT, theme.foreground);
        shape_paint::button_icon(cx, theme, self.close(), Icon::Close, true);
        cx.backend.clip_rect(Rect::xywh(
            body.origin.x,
            self.panel.origin.y + ROW_CLIP_TOP,
            body.size.x,
            (self.panel.size.y - ROW_CLIP_TOP).max(0.0),
        ));
        if let Some(values) = &panel.ascii_motion {
            self.source_layout().paint(cx, &values.sources, theme);
        }
        for (focus, row) in self.fields() {
            let F::AsciiMotion(field) = focus else {
                continue;
            };
            shape_paint::surface(cx, theme, row);
            shape_paint::text(cx, row, field.label(), 8.0, FONT, theme.foreground);
            let text = panel.ascii_motion_display(field);
            let input = self.input_rect(field).expect("known ASCII Motion field");
            let shown = edit.value_for(focus, &text);
            let width = text_metrics::measure_chrome(cx.backend, shown, FONT);
            let pad = (input.size.x - width - 8.0).max(5.0);
            if edit.focus == Some(focus) {
                cx.backend.stroke_round_rect(row, 6.0, theme.primary, 1.0);
            }
            shape_paint::field_value(cx, theme, edit, focus, input, &text, pad);
        }
        cx.backend.restore();
    }
}

impl PropertyPanel {
    pub(crate) fn ascii_motion_layout(&self, logical: Rect) -> Option<Layout> {
        self.ascii_motion.as_ref()?;
        Some(Layout {
            panel: logical,
            scrolled: self.scrolled_rect(logical),
        })
    }

    pub(crate) fn ascii_motion_display(&self, field: Field) -> String {
        self.ascii_motion
            .as_ref()
            .map_or_else(String::new, |values| values.display(field))
    }
}

pub fn text_focus(id: u64) -> bool {
    (ROW_ID..CLOSE_ID).contains(&id)
}

pub fn owns_focus(id: u64) -> bool {
    text_focus(id) || id == CLOSE_ID || sources::owns_focus(id)
}

pub(crate) fn extend(tree: &mut TreeUpdate, panel: &PropertyPanel, rect: Rect) {
    let logical = panel.logical_rect(rect);
    let Some(layout) = panel.ascii_motion_layout(logical) else {
        return;
    };
    let mut children = Vec::new();
    let rows = [(NodeId(CLOSE_ID), None, layout.close())]
        .into_iter()
        .chain(layout.fields().filter_map(|(focus, row)| {
            let F::AsciiMotion(field) = focus else {
                return None;
            };
            Some((NodeId(ROW_ID + field as u64), Some(field), row))
        }));
    for (id, field, row) in rows {
        if !logical.contains(row.origin)
            || !logical.contains(row.origin + row.size)
            || (field.is_some() && row.origin.y < logical.origin.y + ROW_CLIP_TOP)
        {
            continue;
        }
        let r = panel.physical_rect(logical, row);
        let end = r.origin + r.size;
        let mut node = Node::new(if field.is_some() {
            Role::TextInput
        } else {
            Role::Button
        });
        node.set_bounds(accesskit::Rect::new(
            r.origin.x.into(),
            r.origin.y.into(),
            end.x.into(),
            end.y.into(),
        ));
        node.add_action(Action::Focus);
        node.add_action(Action::Click);
        if let Some(field) = field {
            node.set_label(field.label());
            node.set_value(if panel.focus == Some(F::AsciiMotion(field)) {
                tree.focus = id;
                panel.draft.clone()
            } else {
                panel.ascii_motion_display(field)
            });
        } else {
            node.set_label("Close ASCII Motion settings");
        }
        children.push(id);
        tree.nodes.push((id, node));
    }
    if let Some(values) = &panel.ascii_motion {
        layout
            .source_layout()
            .extend(tree, &values.sources, panel, logical, &mut children);
    }
    if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        root.set_label("ASCII Motion settings");
        root.set_children(children);
    }
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    is_focus: bool,
) -> Option<bool> {
    if !owns_focus(id) {
        return None;
    }
    let (w, h, now) = host.navigation_metrics();
    let (state, _) = host.navigation_cached_scene();
    if state.inspector_presentation_at(w)
        != op_editor_core::editor_ui_state::inspector_presentation::InspectorPresentation::Full
        || state.focused_ascii_motion_effect().is_none()
    {
        return Some(false);
    }
    if sources::owns_focus(id) {
        let panel = PropertyPanel::for_selection(state)?;
        let rect = crate::widgets::host_canvas_geometry::property_panel_rect(state, w, h);
        let layout = panel.ascii_motion_layout(panel.logical_rect(rect))?;
        let values = panel.ascii_motion.as_ref()?;
        let Some(source) = layout.source_layout().by_id(&values.sources, id) else {
            return Some(false);
        };
        if !is_focus {
            host.navigation_blur();
            commit_source(host.navigation_state(), source);
        }
    } else if id == CLOSE_ID {
        if !is_focus {
            host.navigation_blur();
            host.navigation_state().dismiss_ascii_effect_inspector();
        }
    } else {
        let field = Field::ALL[(id - ROW_ID) as usize];
        if state.ui.property_focus == Some(F::AsciiMotion(field)) {
            return Some(false);
        }
        host.navigation_blur();
        let state = host.navigation_state();
        let (_, effect) = state.focused_ascii_motion_effect()?;
        let initial = field.display(field.value(effect));
        commit::seed_workspace_input(state, F::AsciiMotion(field), initial, now);
    }
    host.navigation_invalidate();
    Some(true)
}

pub(crate) fn commit_field(state: &mut EditorState, field: Field, draft: &str) {
    if let (Some((index, _)), Ok(value)) = (
        state.focused_ascii_motion_effect(),
        draft.trim().parse::<f32>(),
    ) {
        state.set_selected_ascii_motion_field(index, field, value);
    }
}

fn commit_source(state: &mut EditorState, source: ShaderTexture) -> bool {
    let Some((index, _)) = state.focused_ascii_motion_effect() else {
        return false;
    };
    state.set_selected_ascii_motion_source(index, source)
}

pub(crate) fn apply(state: &mut EditorState, action: &A) {
    match action {
        A::OpenAsciiMotionPane(index) => {
            state.open_ascii_motion_pane(*index);
        }
        A::CloseAsciiMotionPane => {
            state.dismiss_ascii_effect_inspector();
        }
        A::SetAsciiMotionSource(source) => {
            commit_source(state, source.clone());
        }
        A::AddEffect(super::EffectKind::ShaderAsciiMotion) => {
            state.add_selected_shader_effect(op_editor_core::ascii_motion::ADD_KIND);
            state.editor_ui.close_effect_add_picker();
        }
        _ => {}
    }
}

/// Keep Tab on the painted controls while the shader pane owns focus.
pub(crate) fn step_tab(
    panel: &PropertyPanel,
    state: &mut EditorState,
    rect: Rect,
    previous: InspectorTabStop,
    backward: bool,
    now: u64,
) -> Option<Option<InspectorTabStop>> {
    let logical = panel.logical_rect(rect);
    let layout = panel.ascii_motion_layout(logical)?;
    let InspectorTabStop::Input(F::AsciiMotion(field)) = previous else {
        return Some(None);
    };
    let next = (field as isize + if backward { -1 } else { 1 })
        .rem_euclid(Field::ALL.len() as isize) as usize;
    let field = Field::ALL[next];
    let focus = F::AsciiMotion(field);
    let row = layout
        .fields()
        .find_map(|(key, row)| (key == focus).then_some(row))?;
    let scroll = panel.effective_scroll(logical);
    let min = row.origin.y + row.size.y - (logical.origin.y + logical.size.y);
    let max = row.origin.y - (logical.origin.y + ROW_CLIP_TOP);
    let height = panel.ascii_motion.as_ref()?.height();
    let offset = (scroll + min.max(0.0).min(max.max(0.0)) + max.min(0.0))
        .clamp(0.0, (height - logical.size.y).max(0.0));
    state.editor_ui.property_panel_scroll.offset = panel.physical_length(offset);
    commit::seed_workspace_input(state, focus, panel.ascii_motion_display(field), now);
    Some(Some(InspectorTabStop::Input(focus)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_scene::LayoutScene;
    use crate::widgets::property_panel_test_support::{state_from, CountingBackend};
    use crate::widgets::Widget;
    use op_editor_core::host_keyboard_transitions::property_input_text;

    #[test]
    fn ascii_motion_source_choices_have_real_hits_and_hide_unlinked_images() {
        let mut state = state_from(
            r#"{"version":"1.1","children":[
          {"id":"f","type":"frame","width":318,"height":275,
           "effects":[{"type":"shader","preset":"ascii_motion"}]}]}"#,
        );
        state.set_single_selection(op_editor_core::NodeId::new("f"));
        assert!(state.open_ascii_motion_pane(0));
        let rail = Rect::xywh(531.0, 52.0, 221.0, 700.0);
        let panel = PropertyPanel::for_selection(&state).unwrap();
        assert_eq!(panel.content_height(rail), HEIGHT);
        for (x, input) in [
            (642.0, ShaderTexture::Backdrop),
            (706.0, ShaderTexture::Object),
        ] {
            assert_eq!(
                panel.hit_test_action(rail, Point2D::new(x, 143.0)),
                Some(A::SetAsciiMotionSource(input))
            );
        }
        let image_hit = Point2D::new(642.0, 305.0);
        assert!(panel.hit_test_action(rail, image_hit).is_none());
        let object = panel
            .hit_test_action(rail, Point2D::new(706.0, 143.0))
            .unwrap();
        apply(&mut state, &object);
        assert_eq!(
            op_editor_core::ascii_motion::source(state.focused_ascii_motion_effect().unwrap().1),
            ShaderTexture::Object
        );
        state.project_images = op_editor_core::project_images::ProjectImages::from_wire(
            serde_json::json!({"tiles.png":
              "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO9nQioAAAAASUVORK5CYII="}),
        );
        let panel = PropertyPanel::for_selection(&state).unwrap();
        let choose_image = panel.hit_test_action(rail, image_hit).unwrap();
        assert_eq!(
            choose_image,
            A::SetAsciiMotionSource(ShaderTexture::Image {
                url: "tiles.png".into()
            })
        );
        apply(&mut state, &choose_image);
        assert!(matches!(
            op_editor_core::ascii_motion::source(state.focused_ascii_motion_effect().unwrap().1),
            ShaderTexture::Image { url } if url.as_str() == "tiles.png"
        ));
        assert!(state.undo());
        assert!(state.open_ascii_motion_pane(0));
        assert_eq!(
            op_editor_core::ascii_motion::source(state.focused_ascii_motion_effect().unwrap().1),
            ShaderTexture::Object
        );
    }

    #[test]
    fn typed_pane_owns_shared_rects_tab_and_two_escape_levels() {
        let mut state = state_from(
            r#"{"version":"1.1","children":[
          {"id":"f","type":"frame","name":"Witness","width":318,"height":275,
           "effects":[{"type":"shader","preset":"ascii_motion","uniforms":{"rows":68.08}}]}]}"#,
        );
        state.set_single_selection(op_editor_core::NodeId::new("f"));
        assert!(state.open_ascii_motion_pane(0));
        let rows = F::AsciiMotion(Field::Rows);
        let key = F::AsciiMotion(Field::Key);
        let scene = LayoutScene::default();
        let panel = PropertyPanel::for_selection(&state).unwrap();
        for x in [1069.0, 531.0] {
            let rect = Rect::xywh(x, 52.0, 221.0, HEIGHT);
            let layout = panel.ascii_motion_layout(rect).unwrap();
            let (focus, row) = layout.fields().next().unwrap();
            assert_eq!(focus, rows);
            assert_eq!(row, Rect::xywh(x + 16.0, 166.0, 191.0, 24.0));
            assert_eq!(
                panel.hit_test(rect, row.origin + row.size * 0.5),
                Some(rows)
            );
            assert_eq!(
                panel.image_fill_popover_input_at(rect, row.origin + row.size * 0.5),
                None
            );
            assert_eq!(
                panel.hit_test_action(rect, layout.close().origin + Point2D::splat(4.0)),
                Some(A::CloseAsciiMotionPane)
            );
            let mut backend = CountingBackend::default();
            panel.paint(
                &mut PaintCx {
                    backend: &mut backend,
                },
                rect,
            );
            for label in ["ASCII Motion", "Object", "Rows", "Key", "Speed"] {
                assert!(backend.texts.iter().any(|item| item == label), "{label}");
            }
        }
        let orig_revision = state.document_revision();
        let seed_rows = |state: &mut EditorState| {
            let panel = PropertyPanel::for_selection(state).unwrap();
            commit::seed_workspace_input(
                state,
                rows,
                commit::property_focus_initial(rows, &panel),
                10,
            );
            assert!(state.ui.property_input.is_select_all());
        };
        let type_and_commit = |state: &mut EditorState, text: &str| {
            for c in text.chars() {
                assert_eq!(property_input_text(state, c, 11), Some(true));
            }
            assert!(commit::commit_property_focus(state, |_| panic!(
                "no source compilation"
            )));
        };
        seed_rows(&mut state);
        assert_eq!(state.ui.property_input.text(), "68");
        type_and_commit(&mut state, "");
        assert_eq!(state.document_revision(), orig_revision);
        seed_rows(&mut state);
        type_and_commit(&mut state, "oops");
        assert_eq!(state.document_revision(), orig_revision);
        seed_rows(&mut state);
        type_and_commit(&mut state, "112");
        let rect = Rect::xywh(531.0, 52.0, 221.0, HEIGHT);
        assert_eq!(
            commit::step_workspace_input(&mut state, &scene, rect, rows, false, 12),
            Some(InspectorTabStop::Input(key))
        );
        assert_eq!(state.ui.property_focus, Some(key));
        assert_eq!(state.ui.property_input.text(), "1.00");
        assert!(state.ui.property_input.is_select_all());
        seed_rows(&mut state);
        for c in "39".chars() {
            assert_eq!(property_input_text(&mut state, c, 13), Some(true));
        }
        assert!(op_editor_core::host_escape_transitions::escape_property_focus(&mut state));
        let (_, body) = state.focused_ascii_motion_effect().unwrap();
        assert_eq!(Field::Rows.value(body), 112.0);
        assert!(state.dismiss_ascii_effect_inspector());
        assert!(state.focused_ascii_motion_effect().is_none());
        assert_eq!(state.selection.anchor.as_str(), "f");
        assert!(state.undo());
        assert!(!state.undo(), "only deliberate Rows 112 entered history");
    }
}
