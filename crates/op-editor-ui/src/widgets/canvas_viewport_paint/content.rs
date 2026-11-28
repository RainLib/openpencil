//! Painting of a node and its descendants before compositing its effects.

use super::*;

pub(super) fn paint_contents<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    is_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
    ordered: bool,
) {
    let viewport_origin = options.viewport_origin;
    let zoom = options.zoom;
    let edit_caret = &options.edit_caret;
    let world_rect = node_world_rect(node, viewport_origin, zoom);
    match &node.kind {
        NodeKind::Frame => {
            let has_children = !node.children.is_empty();
            // Image-fill Frames paint the bitmap behind their
            // children; gradient + solid fall back to the shared
            // fill/stroke painter. Without this branch a Frame whose
            // primary fill is `PenFill::Image { url }` only shows the
            // grey placeholder + its children, never the image.
            if has_children {
                if paint_fill_layers(cx, node, world_rect, zoom) {
                    // Container stroke is deferred until after its children.
                } else if let Some(src) = node.image_src.as_deref() {
                    paint_image_node_without_stroke(
                        cx,
                        node,
                        world_rect,
                        zoom,
                        src,
                        !options.mask_source,
                    );
                } else {
                    paint_node_fill(cx, node, world_rect, zoom, node.fill);
                }
            } else if paint_fill_layers_then_stroke(cx, node, world_rect, zoom) {
                // painted
            } else if let Some(src) = node.image_src.as_deref() {
                paint_image_node(cx, node, world_rect, zoom, src, !options.mask_source);
            } else {
                paint_fill_then_stroke(cx, node, world_rect, zoom, node.fill);
            }
            // `tabs` degrades to a `frame`; retain its tab bar while only
            // the authored/live active panel participates in paint + hits.
            paint_widget_visual(cx, node, world_rect, zoom);
            if let Some(accent) = options.generation_accent.filter(|_| !options.clean_scene) {
                let visually_empty =
                    super::super::canvas_generation_scan::is_placeholder_section(node)
                        || options.reveals.is_some_and(|schedule| {
                            super::super::canvas_generation_scan::is_pending_filled_section(
                                node,
                                schedule.starts,
                                schedule.now_ms,
                            )
                        });
                if visually_empty {
                    let on_deck = options
                        .generating_descendant_ids
                        .is_some_and(|ids| ids.contains(&node.id));
                    let queued = options
                        .queued_shell_ids
                        .is_some_and(|ids| ids.contains(&node.id));
                    if on_deck {
                        super::super::canvas_generation_scan::paint_generation_scan(
                            cx,
                            node,
                            world_rect,
                            zoom,
                            options.now_ms,
                            accent,
                        );
                    } else if queued {
                        super::super::canvas_generation_scan::paint_queued_skeleton(
                            cx, node, world_rect, zoom, accent,
                        );
                    }
                }
            }
            paint_container_children(
                cx,
                node,
                widget_children_to_paint(node),
                options,
                transforms,
                is_hovered,
                hits,
            );
            if has_children {
                paint_node_stroke(cx, node, world_rect, zoom);
            }
        }
        NodeKind::Other(tag) if tag == "icon_font" => crate::widgets::icons::paint_icon_font_node(
            cx.backend,
            node.font_family.as_str(),
            node.text.as_deref().unwrap_or(""),
            world_rect,
            node.fill,
        ),
        NodeKind::Group | NodeKind::Other(_) => {
            // `clipContent` is container-level in the canonical schema
            // (Frame / Group / Rectangle all carry it) — honour it on
            // every recursing container branch, not just Frame.
            paint_container_children(
                cx,
                node,
                &node.children,
                options,
                transforms,
                is_hovered,
                hits,
            );
        }
        NodeKind::Rect => {
            let has_children = !node.children.is_empty();
            // Composite widgets that degrade to `rect` (switch /
            // checkbox / slider / progress / radio_group / number_input
            // / text_area) paint their recognizable static visual on the
            // design surface instead of the bare rect.
            let widget_painted = paint_widget_visual(cx, node, world_rect, zoom);
            if !widget_painted {
                if has_children {
                    if paint_fill_layers(cx, node, world_rect, zoom) {
                        // Container stroke is deferred until after its children.
                    } else if let Some(src) = node.image_src.as_deref() {
                        paint_image_node_without_stroke(
                            cx,
                            node,
                            world_rect,
                            zoom,
                            src,
                            !options.mask_source,
                        );
                    } else {
                        paint_node_fill(cx, node, world_rect, zoom, node.fill);
                    }
                } else if super::rect_join::paint(cx, node, world_rect, options)
                    || paint_fill_layers_then_stroke(cx, node, world_rect, zoom)
                {
                    // painted
                } else if let Some(src) = node.image_src.as_deref() {
                    // Image nodes land as `kind="rect"` (the loader rewrites
                    // their variant so non-image paths keep working). When a
                    // `src` is carried, paint the bitmap; the grey `fill`
                    // remains as the placeholder visible while the decoder
                    // is missing the bytes (corrupt URL / unsupported codec).
                    paint_image_node(cx, node, world_rect, zoom, src, !options.mask_source);
                } else {
                    paint_fill_then_stroke(cx, node, world_rect, zoom, node.fill);
                }
            }
            if options.show_video_badge && !options.clean_scene && node.video.is_some() {
                paint_video_badge(cx, node.bounds, world_rect, zoom);
            }
            // A `rectangle` is a CONTAINER in the canonical schema (it
            // carries `clipContent` like Frame / Group), so models nest
            // content inside one — e.g. an image-area rectangle wrapping
            // the destination photo. Recurse into its children after its
            // own fill, honouring clip; without this every child of a
            // rectangle (nested images, labels, badges) vanished behind
            // the rectangle's fill (measured: a travel page's 7 photos
            // all rendered as blank cards).
            paint_container_children(
                cx,
                node,
                &node.children,
                options,
                transforms,
                is_hovered,
                hits,
            );
            if has_children && !widget_painted {
                paint_node_stroke(cx, node, world_rect, zoom);
            }
        }
        NodeKind::Ellipse => {
            if !node.fill_layers.is_empty() {
                paint_ellipse(cx, node, world_rect, zoom);
            } else if let Some(src) = node.image_src.as_deref() {
                // Image-fill ellipse: paint the bitmap clipped to the
                // ellipse silhouette via skia's `clip_oval`-style
                // approximation (no native clip_oval on the trait, so
                // fall back to the rect-clip path the painter has).
                paint_image_node(cx, node, world_rect, zoom, src, !options.mask_source);
                if let Some(stroke) = node.stroke {
                    cx.backend
                        .stroke_oval(world_rect, stroke.color, stroke.width * zoom);
                }
            } else {
                paint_ellipse(cx, node, world_rect, zoom);
            }
        }
        NodeKind::Polygon => {
            let pts = regular_polygon_points(world_rect, node.polygon_sides);
            let layered = paint_clipped_fill_layers_with(
                cx,
                node,
                world_rect,
                |backend| backend.clip_polygon(&pts),
                |cx, layer| {
                    if !paint_clipped_shape_rich_fill_layer(cx, node, layer, world_rect, zoom) {
                        if let Some(fill) = fill_layer_fallback_color(layer) {
                            // Let the polygon clip provide the only AA edge.
                            cx.backend.fill_rect(world_rect, fill);
                        }
                    }
                },
            );
            if !layered {
                // Image fills paint the bitmap in the AABB underneath the
                // polygon outline; the polygon silhouette is then drawn
                // by the stroke. A perfect clip-to-polygon path lands when
                // `RenderBackend` grows a polygon-clip primitive.
                if let Some(src) = node.image_src.as_deref() {
                    paint_image_node(cx, node, world_rect, zoom, src, !options.mask_source);
                } else if let Some(fill) = node.fill {
                    cx.backend.fill_polygon(&pts, fill);
                }
            }
            if let Some(stroke) = node.stroke {
                cx.backend
                    .stroke_polygon(&pts, stroke.color, stroke.width * zoom);
            }
        }
        NodeKind::Line | NodeKind::Path
            if super::segment_cap::paint(cx, node, world_rect, options) => {}
        NodeKind::Line => {
            // Top-left → bottom-right diagonal across the bounds,
            // stroked at the stroke width (or 1.5 if no stroke).
            let from = Point2D::new(world_rect.origin.x, world_rect.origin.y);
            let to = Point2D::new(
                world_rect.origin.x + world_rect.size.x,
                world_rect.origin.y + world_rect.size.y,
            );
            let (color, width) = match node.stroke {
                Some(s) => (s.color, s.width * zoom),
                None => (
                    node.fill.unwrap_or(crate::Color::BLACK),
                    (1.5_f32).max(zoom),
                ),
            };
            cx.backend.stroke_line(from, to, color, width);
        }
        NodeKind::Path => {
            if let Some(d) = node.svg_path.as_deref() {
                if ordered {
                    shapes::paint_svg_path(cx, node, world_rect, zoom, d, false);
                } else {
                    paint_svg_path_node(cx, node, world_rect, zoom, d);
                }
                return;
            }
            // Bezier-aware: when the path carries anchors with control
            // handles, flatten each cubic segment; otherwise fall back
            // to the straight `points` polyline.
            let polyline = flatten_path_points(node);
            let points = polyline.as_slice();
            // A closed path with a fill paints its enclosed area. Canonical
            // fill stacks share the same ordering/blend compositor as other
            // shapes while retaining the polyline's exact silhouette.
            let world = node
                .path_closed
                .then(|| world_path_points(points, viewport_origin, zoom));
            let layered = world.as_ref().is_some_and(|world| {
                paint_clipped_fill_layers_with(
                    cx,
                    node,
                    world_rect,
                    |backend| backend.clip_polygon(world.as_slice()),
                    |cx, layer| {
                        if !paint_clipped_shape_rich_fill_layer(cx, node, layer, world_rect, zoom) {
                            if let Some(fill) = fill_layer_fallback_color(layer) {
                                // Let the path clip provide the only AA edge.
                                cx.backend.fill_rect(world_rect, fill);
                            }
                        }
                    },
                )
            });
            let filled = node.path_closed && (layered || node.fill.is_some());
            if filled && !layered {
                cx.backend
                    .fill_polygon(world.as_ref().unwrap().as_slice(), node.fill.unwrap());
            }
            // Stroke: an explicit stroke always paints; with no
            // stroke, only an UNfilled path strokes (so it stays
            // visible) — a filled path must not draw an implicit
            // outline.
            let stroke = match node.stroke {
                Some(s) => Some((s.color, s.width * zoom)),
                None if !filled => Some((
                    node.fill.unwrap_or(crate::Color::BLACK),
                    (1.5_f32).max(zoom),
                )),
                None => None,
            };
            if let Some((color, width)) = stroke {
                for pair in points.windows(2) {
                    cx.backend.stroke_line(
                        doc_to_world_point(pair[0], viewport_origin, zoom),
                        doc_to_world_point(pair[1], viewport_origin, zoom),
                        color,
                        width,
                    );
                }
            }
        }
        NodeKind::Text => {
            // text_input / select degrade to a `text` node but carry a
            // widget descriptor — paint the box + value/placeholder +
            // chevron static visual (in world coords) instead of bare
            // text. Painted before the doc-space text transform so its
            // own text runs land at the right spot.
            if paint_widget_visual(cx, node, world_rect, zoom) {
                // painted
            } else {
                let zoom = zoom.max(0.0001);
                cx.backend.save();
                cx.backend.translate(viewport_origin);
                cx.backend.scale(Point2D::new(zoom, zoom), Point2D::ZERO);
                let line_box = options
                    .details
                    .auto_line_boxes
                    .and_then(|boxes| boxes.get(&node.id))
                    .cloned();
                if options.clean_scene {
                    super::super::canvas_viewport_text::paint_text_contents(
                        cx,
                        node,
                        node.bounds,
                        zoom,
                        edit_caret,
                        line_box,
                    );
                } else {
                    paint_text_node_with_line_box(
                        cx,
                        node,
                        node.bounds,
                        zoom,
                        edit_caret,
                        line_box,
                    );
                }
                cx.backend.restore();
            }
        }
    }
}

fn paint_container_children<'a>(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    children: &'a [SceneNode],
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    is_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
) {
    let rect = node_world_rect(node, options.viewport_origin, options.zoom);
    let clip = push_clip_content(cx, node, rect, options.zoom, transforms.len());
    let tracked = node.needs_shader_backdrop.then_some(clip).flatten();
    if let Some(clip) = tracked {
        options.child_clips.borrow_mut().push(clip);
    }
    paint_child_siblings(cx, children, options, transforms, is_hovered, hits);
    if tracked.is_some() {
        options.child_clips.borrow_mut().pop();
    }
    if clip.is_some() {
        cx.backend.restore();
    }
}
