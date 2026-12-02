//! The compact, selection-driven workspace inspector. The prefix is a
//! single layout shared by paint, hit testing, scrolling, and popup anchors.

pub(crate) use super::shape_style::commit_context;
use super::{
    alignment::AlignmentSection, mixed::MixedFields, PropertyPanel, PropertyPanelAction as A,
    TextGrowthValue,
};
use crate::widgets::property_panel_compositing as compositing;
use crate::widgets::property_panel_corner as corners;
use crate::widgets::property_panel_flex as flex;
use crate::widgets::property_panel_inputs::SECTION_HEADER_HEIGHT;
use crate::widgets::property_panel_interactions::{self as interactions, InteractionSummary};
use crate::widgets::property_panel_layout::VisibleSections;
use crate::widgets::property_panel_motion as motion;
use crate::Rect;
use jian_ops_schema::node::PenNode;
use op_editor_core::property_panel_state::InspectorDisclosure as D;
use op_editor_core::{
    AlignAction, EditorCommand, EditorState, FlexLayout, PenNodeExt, PropertyFocus as F,
};

pub(super) const HEADER_H: f32 = 40.0;
pub(super) const ROW: f32 = 24.0;
pub(super) const PAD: f32 = 16.0;
pub(super) const GAP: f32 = 6.0;
pub(crate) const COLLAPSED: f32 = 39.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeAction {
    Toggle(D),
    Align(AlignAction),
    RotateRight,
    FlipX,
    FlipY,
    ToggleVisibility,
    SetStroke(bool),
    NoteColor(u8),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapeProfile {
    pub(crate) note: bool,
    pub(super) intrinsic_note_radius: bool,
    pub(super) kind_icon: crate::widgets::icons::Icon,
    pub(super) text_growth: Option<TextGrowthValue>,
    pub(super) mixed_editability: Option<(bool, bool, bool)>,
    mixed_typography_editability: [bool; 2],
    mixed_stroke: Option<super::mixed_stroke::StrokeFields>,
    typography_fill_height: f32,
    pub context_open: bool,
    pub behavior_open: bool,
    behavior_height: f32,
    pub layout_open: bool,
    pub compositing_open: bool,
    pub fill_open: bool,
    pub has_stroke: bool,
    pub code: bool,
    pub(super) browser_import: bool,
    pub(super) markup_open: bool,
    pub can_align: bool,
    pub editable: bool,
    pub frame: bool,
    pub hidden: bool,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl ShapeProfile {
    pub fn for_node(state: &EditorState, node: &PenNode, panel: &PropertyPanel) -> Option<Self> {
        let note = op_editor_core::canvas_note::body(node).is_some();
        let (frame, has_stroke, text_growth) = match node {
            PenNode::Rectangle(n) => (false, n.container.stroke.is_some(), None),
            PenNode::Frame(n) => (!note, n.container.stroke.is_some(), None),
            PenNode::Text(_) => (false, false, Some(panel.snapshot.text.as_ref()?.growth)),
            _ => return None,
        };
        if !crate::widgets::editor_workspace::active(state)
            || panel.tab != op_editor_core::PropertyTab::Design
            || panel.snapshot.is_reusable
            || panel.snapshot.is_instance
            || panel.snapshot.widget.is_some()
            || panel.snapshot.generator.is_some()
        {
            return None;
        }
        let anchor = &state.selection.anchor;
        let editable = state.is_editable(anchor);
        let open = |section| state.editor_ui.inspector_sections.open(anchor, section);
        let nested =
            op_editor_core::walkers::find_parent_and_index(state.active_children(), anchor)
                .is_some_and(|(parent, _)| parent.is_some());
        let mut profile = Self {
            kind_icon: crate::widgets::layer_panel_walkers::icon_for_node(node),
            note,
            intrinsic_note_radius: matches!(node, PenNode::Frame(f) if op_editor_core::canvas_note::has_intrinsic_radius(f)),
            text_growth,
            mixed_editability: None,
            mixed_typography_editability: [false; 2],
            mixed_stroke: None,
            typography_fill_height: 0.0,
            context_open: open(D::Context),
            behavior_open: open(D::Behavior),
            behavior_height: motion::motion_section_height(&panel.snapshot.interactions.motion)
                + interactions::interactions_section_height(&panel.snapshot.interactions),
            layout_open: !note
                && text_growth.is_none()
                && state.editor_ui.inspector_sections.open_or(
                    anchor,
                    D::Layout,
                    panel.snapshot.flex_layout != FlexLayout::Free,
                ),
            compositing_open: open(D::Compositing),
            fill_open: open(D::Fill),
            has_stroke,
            code: panel.code_tab_available,
            browser_import: op_editor_core::browser_layer::can_toggle_sidebar(state),
            markup_open: panel.codegen.design_markup_open,
            can_align: editable
                && nested
                && !op_editor_core::walkers::is_flow_child_of_flex(state.active_children(), anchor),
            editable,
            frame,
            hidden: node.base().visible == Some(false),
            flip_x: node.base().flip_x == Some(true),
            flip_y: node.base().flip_y == Some(true),
        };
        if profile.text_growth.is_some() {
            let mut visible = panel.visible_sections();
            visible.shape = Some(profile);
            profile.typography_fill_height =
                super::shape_style::workspace_fill_height(visible, &panel.snapshot.fills);
        }
        Some(profile)
    }

    pub(super) fn for_mixed(fields: &MixedFields, code: bool) -> Self {
        Self {
            kind_icon: crate::widgets::icons::Icon::Layers,
            note: false,
            intrinsic_note_radius: false,
            text_growth: None,
            mixed_editability: Some((
                fields.position_editable,
                fields.properties_editable,
                fields.opacity_editable,
            )),
            mixed_typography_editability: [
                fields.editable(F::FontSize),
                fields.editable(F::LineHeight),
            ],
            mixed_stroke: Some(fields.stroke.layout_fields()),
            typography_fill_height: 0.0,
            context_open: false,
            behavior_open: false,
            behavior_height: 0.0,
            layout_open: false,
            compositing_open: false,
            fill_open: false,
            has_stroke: false,
            code,
            browser_import: false,
            markup_open: false,
            can_align: fields.position_editable,
            editable: false,
            frame: false,
            hidden: false,
            flip_x: false,
            flip_y: false,
        }
    }

    pub(crate) fn text(self) -> bool {
        self.text_growth.is_some()
    }

    pub(crate) fn mixed(self) -> bool {
        self.mixed_editability.is_some()
    }

    pub(super) fn has_layout_toggle(self) -> bool {
        !self.text() && !self.mixed()
    }

    pub(super) fn dimension_editable(self, field: F) -> bool {
        if self.mixed() {
            return false;
        }
        match (self.text_growth, field) {
            (Some(TextGrowthValue::Auto), _) => false,
            (Some(TextGrowthValue::FixedWidth), F::SizeH) => false,
            _ => true,
        }
    }
}

pub(crate) fn name_rect(panel: Rect) -> Rect {
    Rect::xywh(
        panel.origin.x + PAD + 18.0,
        panel.origin.y + 8.0,
        (panel.size.x - 78.0).max(0.0),
        ROW,
    )
}

pub(crate) struct ShapeLayout {
    pub panel: Rect,
    pub profile: ShapeProfile,
    pub component: Option<Rect>,
    pub context: f32,
    pub behavior: Option<f32>,
    pub alignment: f32,
    pub position: f32,
    pub layout: f32,
    dimensions: f32,
    pub frame_flex: Option<flex::FlexDetails>,
    pub flex: Option<f32>,
    pub appearance: f32,
    pub compositing: Option<f32>,
    pub styles: f32,
}

impl ShapeLayout {
    pub fn new(panel: Rect, visible: VisibleSections) -> Option<Self> {
        let profile = visible.shape?;
        let x = panel.origin.x;
        let y = panel.origin.y + HEADER_H;
        let w = panel.size.x;
        let component = visible
            .create_component
            .then(|| Rect::xywh(x + 12.0, y, w - 24.0, ROW));
        let context = y + if component.is_some() { ROW + 8.0 } else { 0.0 };
        let behavior = (profile.context_open && visible.interactions).then_some(context + 90.0);
        let context_end = if profile.mixed() {
            context
        } else if profile.context_open {
            context + 90.0
        } else {
            context + COLLAPSED
        };
        let alignment = if visible.move_alignment {
            super::move_alignment::section_top(panel)
        } else if let Some(y) = behavior {
            y + COLLAPSED
                + if profile.behavior_open {
                    profile.behavior_height
                } else {
                    0.0
                }
        } else {
            context_end
        };
        let position = alignment + AlignmentSection::HEIGHT;
        let layout = position + 106.0;
        // The Frame already has a real direction selector in Layout. Its
        // advanced controls belong directly below that selector, before
        // Dimensions. Do not append a second standalone flex section.
        let frame_flex =
            (profile.frame && profile.layout_open && visible.flex_layout_mode != FlexLayout::Free)
                .then(|| flex::FlexDetails::frame(x, layout_modes_y(layout) + ROW + 5.0, w));
        let dimensions = frame_flex.map_or(
            layout + 52.0 + if profile.frame { 36.0 } else { 0.0 },
            |details| details.padding_bottom(visible.padding_edit_mode) + 22.0,
        );
        let layout_base = dimensions
            + 62.0
            + if profile.frame && profile.layout_open {
                21.0
            } else {
                0.0
            }
            + if profile.text() || profile.mixed() {
                46.0
            } else {
                0.0
            };
        let flex_y = (profile.layout_open && !profile.frame).then_some(layout_base + 22.0);
        let appearance = flex_y.map_or(layout_base, |y| {
            y + flex::flex_section_height(
                visible.flex_layout_mode,
                visible.padding_edit_mode,
                false,
            )
        });
        let corner_extra = if visible.corner_expand {
            corners::CORNER_GRID_EXTRA_HEIGHT
        } else {
            0.0
        };
        let clip_extra = if (profile.frame || profile.layout_open) && visible.clip_content {
            22.0
        } else {
            0.0
        };
        let compositing = profile
            .compositing_open
            .then_some(appearance + 66.0 + corner_extra + clip_extra);
        let styles = appearance
            + 76.0
            + corner_extra
            + clip_extra
            + if compositing.is_some() {
                compositing::COMPOSITING_ROW_HEIGHT
            } else {
                0.0
            };
        Some(Self {
            panel,
            profile,
            component,
            context,
            behavior,
            alignment,
            position,
            layout,
            dimensions,
            frame_flex,
            flex: flex_y,
            appearance,
            compositing,
            styles,
        })
    }

    pub fn row(&self, y: f32) -> Rect {
        row(self.panel, y)
    }

    pub fn halves(&self, y: f32) -> [Rect; 2] {
        halves(self.panel, y)
    }

    pub fn trailing(&self, y: f32, index: usize) -> Rect {
        trailing(self.panel, y, index)
    }

    pub fn context_input(&self) -> Rect {
        self.row(self.context + 53.0)
    }

    pub(super) fn alignment_section(&self) -> AlignmentSection {
        AlignmentSection::new(self.panel, self.alignment)
    }

    pub fn transform_box(&self) -> Rect {
        self.halves(self.position + 66.0)[1]
    }

    pub fn layout_modes(&self) -> Rect {
        self.row(layout_modes_y(self.layout))
    }

    pub fn dimensions(&self) -> f32 {
        self.dimensions
    }

    pub(super) fn text_resizing(&self) -> Rect {
        self.row(self.dimensions() + 68.0)
    }

    pub(crate) fn typography(&self) -> Option<super::workspace_text::TypographyLayout> {
        self.profile.text().then(|| {
            super::workspace_text::TypographyLayout::new(
                self.panel,
                self.styles + self.profile.typography_fill_height,
            )
        })
    }

    pub(crate) fn mixed_typography(
        &self,
    ) -> Option<super::mixed_typography::MixedTypographyLayout> {
        self.mixed_stroke().map(|stroke| {
            super::mixed_typography::MixedTypographyLayout::new(self.panel, stroke.bottom())
        })
    }

    pub(super) fn mixed_stroke(&self) -> Option<super::mixed_stroke::MixedStrokeLayout> {
        Some(super::mixed_stroke::MixedStrokeLayout::new(
            self.panel,
            self.styles + super::mixed::FILL_SUMMARY_HEIGHT,
            self.profile.mixed_stroke?,
        ))
    }

    pub fn sizing_toggle_rects(&self, visible: VisibleSections) -> Vec<(A, Rect)> {
        if self.profile.mixed() {
            return Vec::new();
        }
        let [left, right] = self.halves(self.dimensions() + 28.0);
        let mut toggles = vec![
            (A::ToggleSizeFillWidth, left),
            (A::ToggleSizeFillHeight, right),
        ];
        if visible.clip_content && (self.profile.frame || self.flex.is_some()) {
            let y = self.appearance
                + 62.0
                + if visible.corner_expand {
                    corners::CORNER_GRID_EXTRA_HEIGHT
                } else {
                    0.0
                };
            toggles.push((A::ToggleSizeClipContent, self.halves(y)[0]));
        }
        let hug_y = if self.profile.frame && self.profile.layout_open {
            Some(self.dimensions() + 50.0)
        } else {
            self.flex.map(|y| y - 22.0)
        };
        if let Some(y) = hug_y {
            let [left, right] = self.halves(y);
            toggles.extend([
                (A::ToggleSizeHugWidth, left),
                (A::ToggleSizeHugHeight, right),
            ]);
        }
        toggles
    }

    pub fn appearance_fields(&self) -> [Rect; 2] {
        if self.profile.text() {
            return self.halves(self.appearance + 36.0);
        }
        let rect = self.row(self.appearance + 36.0);
        let w = (rect.size.x - 24.0 - 12.0) * 0.5;
        [
            Rect::xywh(rect.origin.x, rect.origin.y, w, ROW),
            Rect::xywh(rect.origin.x + w + GAP, rect.origin.y, w, ROW),
        ]
    }

    pub fn input_rects(
        &self,
        visible: VisibleSections,
        summary: &InteractionSummary,
    ) -> Vec<(F, Rect)> {
        let x = self.panel.origin.x;
        let w = self.panel.size.x;
        let mut out = vec![
            (F::PositionX, self.halves(self.position + 36.0)[0]),
            (F::PositionY, self.halves(self.position + 36.0)[1]),
            (F::Rotation, self.halves(self.position + 66.0)[0]),
            (F::SizeW, self.halves(self.dimensions())[0]),
            (F::SizeH, self.halves(self.dimensions())[1]),
            (F::Opacity, self.appearance_fields()[0]),
        ];
        out.retain(|(field, _)| match field {
            F::SizeW | F::SizeH => self.profile.dimension_editable(*field),
            F::PositionX | F::PositionY => self.profile.mixed_editability.is_none_or(|v| v.0),
            F::Rotation => self.profile.mixed_editability.is_none_or(|v| v.1),
            F::Opacity => self.profile.mixed_editability.is_none_or(|v| v.2),
            _ => true,
        });
        if self.profile.context_open {
            out.push((F::NodeContext, self.context_input()));
        }
        if visible.corner_radius && !self.profile.intrinsic_note_radius {
            if visible.corner_expand {
                out.extend(corners::input_rects(x, self.appearance + 60.0, w));
            } else {
                out.push((F::PositionR, self.appearance_fields()[1]));
            }
        }
        if let Some(details) = self.frame_flex {
            details.push_inputs(&mut out, visible.layout_justify, visible.padding_edit_mode);
        } else if let Some(y) = self.flex {
            flex::push_flex_input_rects(
                &mut out,
                x,
                y,
                w,
                visible.flex_layout_mode,
                visible.layout_justify,
                visible.padding_edit_mode,
                false,
            );
        }
        if let Some(y) = self.behavior.filter(|_| self.profile.behavior_open) {
            let y = y + COLLAPSED;
            motion::push_motion_input_rects(&mut out, &summary.motion, x, y, w);
            interactions::push_interaction_input_rects(
                &mut out,
                summary,
                x,
                y + motion::motion_section_height(&summary.motion),
                w,
            );
        }
        if let Some(stroke) = self.mixed_stroke() {
            stroke.push_inputs(&mut out);
        }
        if let Some(layout) = self.mixed_typography() {
            out.extend(
                layout
                    .inputs()
                    .into_iter()
                    .zip(self.profile.mixed_typography_editability)
                    .filter_map(|(input, enabled)| enabled.then_some(input)),
            );
        }
        out
    }

    pub fn action_rects(
        &self,
        visible: VisibleSections,
        summary: &InteractionSummary,
        padding_open: bool,
    ) -> Vec<(A, Rect)> {
        let x = self.panel.origin.x;
        let w = self.panel.size.x;
        let mut out = Vec::new();
        if let Some(rect) = self.component {
            out.push((A::CreateComponent, rect));
        }
        if !self.profile.mixed() {
            out.push((
                A::Shape(ShapeAction::Toggle(D::Context)),
                self.row(self.context + 7.0),
            ));
        }
        if let Some(y) = self.behavior {
            out.push((
                A::Shape(ShapeAction::Toggle(D::Behavior)),
                self.row(y + 7.0),
            ));
            if self.profile.behavior_open {
                let y = y + COLLAPSED;
                motion::push_motion_action_rects(&mut out, &summary.motion, x, y, w);
                interactions::push_interaction_action_rects(
                    &mut out,
                    summary,
                    x,
                    y + motion::motion_section_height(&summary.motion),
                    w,
                );
            }
        }
        if self.profile.can_align {
            out.extend(self.alignment_section().actions());
        }
        if self.profile.editable {
            out.extend(
                [
                    ShapeAction::RotateRight,
                    ShapeAction::FlipX,
                    ShapeAction::FlipY,
                ]
                .into_iter()
                .zip(three(self.transform_box()))
                .map(|(a, r)| (A::Shape(a), r)),
            );
            out.push((
                A::Shape(ShapeAction::ToggleVisibility),
                self.trailing(self.appearance + 7.0, 0),
            ));
        }
        if self.profile.has_layout_toggle() {
            out.push((
                A::Shape(ShapeAction::Toggle(D::Layout)),
                self.trailing(self.layout + 7.0, 0),
            ));
        }
        if self.profile.frame {
            out.extend(
                [
                    FlexLayout::Free,
                    FlexLayout::Vertical,
                    FlexLayout::Horizontal,
                ]
                .into_iter()
                .zip(three(self.layout_modes()))
                .map(|(mode, rect)| (A::SetFlexLayout(mode), rect)),
            );
        }
        out.extend(self.sizing_toggle_rects(visible));
        if self.profile.text() {
            out.extend(super::workspace_text::resize_actions(self.text_resizing()));
        }
        if let Some(details) = self.frame_flex {
            details.push_actions(
                &mut out,
                visible.flex_layout_mode,
                visible.layout_justify,
                padding_open,
            );
        } else if let Some(y) = self.flex {
            flex::push_flex_action_rects(
                &mut out,
                x,
                y + SECTION_HEADER_HEIGHT,
                w,
                visible.flex_layout_mode,
                visible.layout_justify,
                padding_open,
                false,
            );
        }
        if !self.profile.mixed() {
            out.push((
                A::Shape(ShapeAction::Toggle(D::Compositing)),
                self.trailing(self.appearance + 7.0, 1),
            ));
        }
        if visible.corner_per_corner {
            out.push((
                A::ToggleCornerExpand,
                self.trailing(self.appearance + 36.0, 0),
            ));
        }
        if let Some(y) = self.compositing {
            out.extend(
                compositing::node_trigger_rects(x, y, w)
                    .into_iter()
                    .map(|(target, r)| (A::ToggleCompositingPicker(target), r)),
            );
        }
        out
    }
}

fn layout_modes_y(layout: f32) -> f32 {
    layout + 36.0
}

pub(crate) fn frame_flex_ime_rect(
    panel: &PropertyPanel,
    rect: Rect,
    focus: F,
) -> Option<(Rect, f32)> {
    let inset = match focus {
        F::LayoutGap => 10.0,
        F::PaddingTop | F::PaddingRight | F::PaddingBottom | F::PaddingLeft => {
            if panel.padding_edit_mode == op_editor_core::PaddingEditMode::Single {
                18.0
            } else {
                26.0
            }
        }
        _ => return None,
    };
    let visible = panel.visible_sections();
    let details = ShapeLayout::new(rect, visible)?.frame_flex?;
    let mut inputs = Vec::new();
    details.push_inputs(
        &mut inputs,
        visible.layout_justify,
        visible.padding_edit_mode,
    );
    inputs
        .into_iter()
        .find_map(|(field, rect)| (field == focus).then_some((rect, inset)))
}

pub(super) fn three(rect: Rect) -> [Rect; 3] {
    let w = rect.size.x / 3.0;
    std::array::from_fn(|i| Rect::xywh(rect.origin.x + w * i as f32, rect.origin.y, w, ROW))
}

pub(super) fn row(panel: Rect, y: f32) -> Rect {
    Rect::xywh(
        panel.origin.x + PAD,
        y,
        (panel.size.x - 2.0 * PAD + 2.0).max(0.0),
        ROW,
    )
}

pub(super) fn halves(panel: Rect, y: f32) -> [Rect; 2] {
    let left = row(panel, y);
    let w = (left.size.x - GAP).max(0.0) * 0.5;
    [
        Rect::xywh(left.origin.x, y, w, ROW),
        Rect::xywh(left.origin.x + w + GAP, y, w, ROW),
    ]
}

pub(super) fn trailing(panel: Rect, y: f32, index: usize) -> Rect {
    let r = row(panel, y);
    Rect::xywh(
        r.origin.x + r.size.x - ROW * (1 + index) as f32,
        y,
        ROW,
        ROW,
    )
}

pub(crate) fn apply(state: &mut EditorState, action: ShapeAction) {
    let anchor = state.selection.anchor.clone();
    if let ShapeAction::Toggle(section) = action {
        let path_context =
            section == D::Context && super::path_alignment::for_selection(state).is_some();
        let path_compositing =
            section == D::Compositing && super::path_appearance::for_selection(state).is_some();
        let default = if path_context {
            super::path_context::default_open(state)
        } else if path_compositing {
            super::path_appearance::default_open(state)
        } else {
            section == D::Layout
                && state.selected_node().is_some_and(|node| {
                    crate::widgets::property_panel_snapshot::flex_layout_of(node)
                        != FlexLayout::Free
                })
        };
        state
            .editor_ui
            .inspector_sections
            .toggle(&anchor, section, default);
        if path_context {
            super::path_context::remember_focus(state);
        } else if path_compositing {
            super::path_appearance::remember_focus(
                state,
                op_editor_core::property_panel_state::PathAppearanceButton::Compositing,
            );
        }
        state.editor_ui.close_compositing_picker();
        state.editor_ui.close_fill_type_picker();
        return;
    }
    if let ShapeAction::Align(alignment) = action {
        super::alignment_input::remember_focus(state, alignment);
        if !super::move_alignment::uses_scene(state) && state.align_selected(alignment) {
            state.mark_document_changed();
        }
        return;
    }
    // Hidden Paths remain selected in Layers and the same eye can show
    // them again. Their other property edits still use is_editable.
    let path_visibility = (action == ShapeAction::ToggleVisibility)
        .then(|| super::path_appearance::for_selection(state))
        .flatten();
    let editable = path_visibility.map_or_else(
        || state.is_editable(&anchor),
        |profile| profile.visibility_editable,
    );
    let Some(node) = state.selected_node().filter(|_| editable) else {
        return;
    };
    let base = node.base();
    let before = state.snapshot_for_history();
    match action {
        ShapeAction::NoteColor(index) => super::note::set_color(state, index),
        ShapeAction::RotateRight => {
            let _ = state.apply(EditorCommand::SetNodeRotation {
                node_id: anchor,
                degrees: (base.rotation.unwrap_or_default() as f32 + 90.0) % 360.0,
            });
        }
        ShapeAction::FlipX | ShapeAction::FlipY => {
            let _ = state.apply(EditorCommand::SetNodeFlip {
                node_id: anchor,
                flip_x: (action == ShapeAction::FlipX).then(|| base.flip_x != Some(true)),
                flip_y: (action == ShapeAction::FlipY).then(|| base.flip_y != Some(true)),
            });
        }
        ShapeAction::ToggleVisibility => {
            let _ = state.apply(EditorCommand::SetNodeFlag {
                node_id: anchor,
                flag: op_editor_core::NodeFlag::Hidden,
                value: base.visible != Some(false),
            });
            if path_visibility.is_some() {
                super::path_appearance::remember_focus(
                    state,
                    op_editor_core::property_panel_state::PathAppearanceButton::Visibility,
                );
            }
        }
        ShapeAction::SetStroke(add) => {
            if add {
                let _ = state.apply(EditorCommand::SetNodeStrokeWidth {
                    node_id: anchor.clone(),
                    width: 1.0,
                });
                let _ = state.apply(EditorCommand::SetNodeStrokeHex {
                    node_id: anchor,
                    hex: "#000000".into(),
                });
            } else if let Some(node) =
                op_editor_core::walkers::find_node_mut(state.active_children_mut(), &anchor)
            {
                match node {
                    PenNode::Rectangle(n) => n.container.stroke = None,
                    PenNode::Frame(n) => n.container.stroke = None,
                    _ => return,
                }
                state.mark_document_changed();
            }
            state.editor_ui.stroke_mode_popover_open = false;
            state.editor_ui.stroke_edit_mode = None;
        }
        ShapeAction::Toggle(_) | ShapeAction::Align(_) => unreachable!(),
    }
    if state.snapshot_for_history() != before {
        state.history_push_past(before);
    }
}
