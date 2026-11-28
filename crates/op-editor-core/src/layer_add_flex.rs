//! Add flex to an eligible Layers selection as a single document edit.

use crate::command_node::build_empty_frame;
use crate::layer_frame_selection::frame_name;
use crate::{
    DocRect, EditorState, IdAllocError, IdAllocator, NodeId, PenNodeExt, SequentialIdAllocator,
};
use jian_ops_schema::node::{
    AlignItems, ContainerProps, LayoutMode, NumberOrExpression, Padding, PenNode, PenNodeBase,
};
use jian_ops_schema::sizing::{SizeLimits, SizingBehavior, SizingKeyword};

const DEFAULT_SPACING: f64 = 10.0;

enum Plan {
    Wrap {
        slot: usize,
        x: f64,
        y: f64,
    },
    Convert {
        slot: usize,
        flex: Flex,
        order: Vec<usize>,
    },
}

struct Flex {
    mode: LayoutMode,
    gap: f64,
    padding: Padding,
    align: Option<AlignItems>,
    fill_cross: bool,
}

impl Flex {
    fn install(self, props: &mut ContainerProps) {
        let horizontal = self.mode == LayoutMode::Horizontal;
        props.layout = Some(self.mode);
        props.gap = (self.gap > 0.0).then_some(NumberOrExpression::Number(self.gap));
        props.padding = Some(self.padding);
        props.align_items = self.align;
        // The main axis hugs the flow. On the cross axis Pen retains the
        // fixed dimension when every sibling filled the same source band.
        if !self.fill_cross || horizontal {
            props.width = None;
        }
        if !self.fill_cross || !horizontal {
            props.height = None;
        }
    }
}

fn stable_basis(base: &PenNodeBase) -> bool {
    base.locked != Some(true)
        && base.visible != Some(false)
        && base.rotation.unwrap_or(0.0).rem_euclid(360.0) == 0.0
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
        && base.pin != Some(true)
        && base.constraints.is_none()
        && base.enabled.is_none()
        && base.mask_type.is_none()
        && base.transition.is_none()
        && base.animations.as_ref().is_none_or(Vec::is_empty)
}

fn fixed_box(node: &PenNode) -> Option<DocRect> {
    let b = node.base();
    let r = DocRect {
        x: b.x.unwrap_or(0.0),
        y: b.y.unwrap_or(0.0),
        w: node.width_px()?,
        h: node.height_px()?,
    };
    let right = r.x + r.w;
    let bottom = r.y + r.h;
    (right > r.x
        && bottom > r.y
        && [r.x, r.y, r.w, r.h, right, bottom]
            .into_iter()
            .all(|n| (n as f32).is_finite()))
    .then_some(r)
}

fn rectangle(node: &PenNode) -> Option<DocRect> {
    let PenNode::Rectangle(r) = node else {
        return None;
    };
    if !stable_basis(&r.base)
        || node.is_auto_layout_container()
        || r.container.limits != SizeLimits::default()
        || r.children.as_ref().is_some_and(|kids| !kids.is_empty())
        || r.state.is_some()
        || r.bindings.is_some()
        || r.events.is_some()
        || r.lifecycle.is_some()
        || r.gestures.is_some()
        || r.route.is_some()
    {
        return None;
    }
    fixed_box(node)
}

fn interval(rect: &DocRect, horizontal: bool) -> (f64, f64) {
    if horizontal {
        (rect.x, rect.x + rect.w)
    } else {
        (rect.y, rect.y + rect.h)
    }
}

fn ordered(boxes: &[DocRect], horizontal: bool) -> Vec<usize> {
    let mut order: Vec<_> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| {
        interval(&boxes[a], horizontal)
            .0
            .total_cmp(&interval(&boxes[b], horizontal).0)
    });
    order
}

fn separated(boxes: &[DocRect], order: &[usize], horizontal: bool) -> bool {
    order.windows(2).all(|pair| {
        interval(&boxes[pair[0]], horizontal).1 <= interval(&boxes[pair[1]], horizontal).0
    })
}

fn infer(boxes: &[DocRect], frame: DocRect) -> Option<(Flex, Vec<usize>)> {
    let first = boxes.first()?;
    let (left, right, top, bottom) = boxes.iter().skip(1).fold(
        (first.x, first.x + first.w, first.y, first.y + first.h),
        |(l, r, t, b), rect| {
            (
                l.min(rect.x),
                r.max(rect.x + rect.w),
                t.min(rect.y),
                b.max(rect.y + rect.h),
            )
        },
    );
    if left < 0.0 || top < 0.0 || right > frame.w || bottom > frame.h {
        return None;
    }
    let (horizontal, order) = if boxes.len() == 1 {
        (false, vec![0])
    } else {
        let rows = ordered(boxes, true);
        let cols = ordered(boxes, false);
        // A clear row or column has disjoint projections along just one
        // axis. Leave ambiguous diagonals and overlaps untouched.
        match (
            separated(boxes, &rows, true),
            separated(boxes, &cols, false),
        ) {
            (true, false) => (true, rows),
            (false, true) => (false, cols),
            _ => return None,
        }
    };
    let gap = if order.len() == 1 {
        DEFAULT_SPACING
    } else {
        order
            .windows(2)
            .map(|pair| {
                interval(&boxes[pair[1]], horizontal).0 - interval(&boxes[pair[0]], horizontal).1
            })
            .sum::<f64>()
            / (order.len() - 1) as f64
    };
    let (near, far) = if horizontal {
        (top, bottom)
    } else {
        (left, right)
    };
    let fill_cross = boxes.len() > 1
        && boxes
            .iter()
            .all(|rect| interval(rect, !horizontal) == (near, far));
    let mut cost = [0.0; 3];
    for rect in boxes {
        let (start, end) = interval(rect, !horizontal);
        let start_error = start - near;
        let end_error = far - end;
        cost[0] += start_error;
        cost[1] += (start_error - end_error).abs() * 0.5;
        cost[2] += end_error;
    }
    // Use the cross-axis alignment that moves the children least. A tie
    // between equivalent alignments keeps the default at the leading edge.
    let align = if cost[1] < cost[0] && cost[1] <= cost[2] {
        Some(AlignItems::Center)
    } else if cost[2] < cost[0] {
        Some(AlignItems::End)
    } else {
        None
    };
    let (right_pad, bottom_pad) = (frame.w - right, frame.h - bottom);
    let padding = if top == bottom_pad && left == right_pad {
        if top == left {
            Padding::Uniform(top)
        } else {
            Padding::XY([top, left])
        }
    } else {
        // Canonical four-side padding serializes top, right, bottom, left.
        Padding::LtrB([top, right_pad, bottom_pad, left])
    };
    Some((
        Flex {
            mode: if horizontal {
                LayoutMode::Horizontal
            } else {
                LayoutMode::Vertical
            },
            gap,
            padding,
            align,
            fill_cross,
        },
        order,
    ))
}

fn plan(state: &EditorState, target: &NodeId) -> Option<Plan> {
    // Preserve-mode imports intentionally render literal positions on the
    // entire document. This local edit must not switch that global mode.
    if state.editor_ui.preserve_authored_geometry
        || state.selection_count() != 1
        || !state.is_selected(target)
    {
        return None;
    }
    let (slot, node) = state
        .active_children()
        .iter()
        .enumerate()
        .find(|(_, n)| n.id_str() == target.as_str())?;
    if let Some(r) = rectangle(node) {
        return Some(Plan::Wrap {
            slot,
            x: r.x - DEFAULT_SPACING,
            y: r.y - DEFAULT_SPACING,
        });
    }
    let PenNode::Frame(frame) = node else {
        return None;
    };
    let props = &frame.container;
    if !stable_basis(&frame.base)
        || props.layout != Some(LayoutMode::None)
        || props.limits != SizeLimits::default()
        || props.padding.is_some()
        || props.justify_content.is_some()
        || props.align_items.is_some()
        || props.sticky_children.is_some()
        || frame.reusable == Some(true)
        || frame.slot.is_some()
        || frame.state.is_some()
        || frame.bindings.is_some()
        || frame.events.is_some()
        || frame.lifecycle.is_some()
        || frame.gestures.is_some()
        || frame.route.is_some()
        || frame.screen.is_some()
        || frame.breakpoint.is_some()
    {
        return None;
    }
    let boxes: Vec<_> = frame
        .children
        .as_ref()?
        .iter()
        .map(|child| {
            let b = child.base();
            // Both origins absent means a grid item, not a source box
            // with an authored absolute origin in the free-form frame.
            (b.x.is_some() || b.y.is_some())
                .then(|| rectangle(child))
                .flatten()
        })
        .collect::<Option<_>>()?;
    let (flex, order) = infer(&boxes, fixed_box(node)?)?;
    Some(Plan::Convert { slot, flex, order })
}

fn clear_origin(mut node: PenNode) -> PenNode {
    let b = node.base_mut();
    b.x = None;
    b.y = None;
    node
}

impl EditorState {
    pub fn can_add_flex_layout(&self, target: &NodeId) -> bool {
        plan(self, target).is_some()
    }

    /// Revalidate the current single selection and return the selected
    /// frame on success. Only wrapping a leaf uses the supplied allocator.
    pub fn add_flex_layout(
        &mut self,
        target: &NodeId,
        allocator: &mut dyn IdAllocator,
    ) -> Result<Option<NodeId>, IdAllocError> {
        self.apply_add_flex_layout(target, |state| {
            allocator.allocate(&mut state.collect_node_ids())
        })
    }

    pub fn add_flex_layout_sequential(
        &mut self,
        target: &NodeId,
        next_node_id: &mut u64,
    ) -> Result<Option<NodeId>, IdAllocError> {
        self.apply_add_flex_layout(target, |state| {
            let mut allocator = SequentialIdAllocator::for_document(&state.doc, *next_node_id)?;
            let id = allocator.allocate(&mut state.collect_node_ids())?;
            *next_node_id = allocator.next_counter();
            Ok(id)
        })
    }

    fn apply_add_flex_layout(
        &mut self,
        target: &NodeId,
        allocate: impl FnOnce(&Self) -> Result<NodeId, IdAllocError>,
    ) -> Result<Option<NodeId>, IdAllocError> {
        let Some(plan) = plan(self, target) else {
            return Ok(None);
        };
        let (id, before) = match plan {
            Plan::Wrap { slot, x, y } => {
                let id = allocate(self)?;
                let name = frame_name(self.active_children());
                let before = self.snapshot_for_history();
                let mut props = ContainerProps::default();
                Flex {
                    mode: LayoutMode::Vertical,
                    gap: DEFAULT_SPACING,
                    padding: Padding::Uniform(DEFAULT_SPACING),
                    align: None,
                    fill_cross: false,
                }
                .install(&mut props);
                let mut wrapper = build_empty_frame(
                    PenNodeBase {
                        id: id.as_str().into(),
                        name: Some(name),
                        x: Some(x),
                        y: Some(y),
                        ..Default::default()
                    },
                    props,
                );
                let roots = self.active_children_mut();
                wrapper.children = Some(vec![clear_origin(roots.remove(slot))]);
                roots.insert(slot, PenNode::Frame(wrapper));
                self.editor_ui.collapsed_layers.insert(id.clone());
                (id, before)
            }
            Plan::Convert { slot, flex, order } => {
                let before = self.snapshot_for_history();
                let PenNode::Frame(frame) = &mut self.active_children_mut()[slot] else {
                    unreachable!("validated source frame");
                };
                let fill_axis = flex
                    .fill_cross
                    .then_some(flex.mode == LayoutMode::Horizontal);
                flex.install(&mut frame.container);
                let mut old: Vec<_> = frame
                    .children
                    .take()
                    .expect("validated source children")
                    .into_iter()
                    .map(Some)
                    .collect();
                frame.children = Some(
                    order
                        .into_iter()
                        .map(|slot| {
                            let mut node =
                                clear_origin(old[slot].take().expect("unique source slot"));
                            if let (Some(horizontal), PenNode::Rectangle(rect)) =
                                (fill_axis, &mut node)
                            {
                                let size = if horizontal {
                                    &mut rect.container.height
                                } else {
                                    &mut rect.container.width
                                };
                                *size = Some(SizingBehavior::Keyword(SizingKeyword::FillContainer));
                            }
                            node
                        })
                        .collect(),
                );
                (target.clone(), before)
            }
        };
        self.set_single_selection(id.clone());
        self.history_push_past(before);
        Ok(Some(id))
    }
}

#[cfg(test)]
#[path = "layer_add_flex_tests.rs"]
mod tests;
