//! ASCII Motion reference choices reuse the current document's resolved images.
//! Image rows are absent if the document has no linked images to select.

use super::super::{shape_paint, PropertyPanel};
use super::FONT;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Point2D, Rect, Theme};
use accesskit::{Action, Node, NodeId, Role, Toggled, TreeUpdate};
use jian_ops_schema::style::{ShaderEffectBody, ShaderTexture};
use op_editor_core::project_images::{ProjectImages, MAX_PROJECT_IMAGES};
use op_editor_core::{ascii_motion, EditorState};

const BACKGROUND_ID: u64 = 43_596;
const OBJECT_ID: u64 = 43_597;
const IMAGE_ID: u64 = 93_000;
const IMAGE_PITCH: f32 = 28.0;

pub(super) fn owns_focus(id: u64) -> bool {
    matches!(id, BACKGROUND_ID | OBJECT_ID)
        || (IMAGE_ID..IMAGE_ID + MAX_PROJECT_IMAGES as u64).contains(&id)
}

pub(super) struct Sources {
    active: ShaderTexture,
    linked: ProjectImages,
}

impl Sources {
    pub(super) fn for_editor(state: &EditorState, effect: &ShaderEffectBody) -> Self {
        Self {
            active: ascii_motion::source(effect),
            linked: state.project_images.clone(),
        }
    }

    pub(super) fn extra_height(&self) -> f32 {
        if self.linked.is_empty() && self.missing_image().is_none() {
            0.0
        } else {
            26.0 + self.linked.len() as f32 * IMAGE_PITCH
        }
    }

    fn missing_image(&self) -> Option<&str> {
        let ShaderTexture::Image { url } = &self.active else {
            return None;
        };
        self.linked
            .get(url.as_str())
            .is_none()
            .then_some(url.as_str())
    }
}

pub(super) struct Layout {
    source: Rect,
    links: Rect,
    clip_top: f32,
    clip_bottom: f32,
}

impl Layout {
    pub(super) fn new(source: Rect, links: Rect, clip_top: f32, clip_bottom: f32) -> Self {
        Self {
            source,
            links,
            clip_top,
            clip_bottom,
        }
    }

    fn segments(&self) -> [(u64, &'static str, ShaderTexture, Rect); 2] {
        let r = self.source;
        let width = r.size.x.min(132.0);
        let background = (width - 2.0).max(0.0) * (79.0 / 130.0);
        let object = (width - 2.0 - background).max(0.0);
        let left = r.origin.x + r.size.x - width;
        [
            (
                BACKGROUND_ID,
                "Background",
                ShaderTexture::Backdrop,
                Rect::xywh(left, r.origin.y, background, r.size.y),
            ),
            (
                OBJECT_ID,
                "Object",
                ShaderTexture::Object,
                Rect::xywh(left + background + 2.0, r.origin.y, object, r.size.y),
            ),
        ]
    }

    fn images<'a>(&self, values: &'a Sources) -> impl Iterator<Item = (u64, &'a str, Rect)> + 'a {
        let r = self.links;
        values
            .linked
            .as_map()
            .into_iter()
            .flat_map(|map| map.keys())
            .enumerate()
            .map(move |(i, name)| {
                let rect = Rect::xywh(
                    r.origin.x,
                    r.origin.y + (i + 1) as f32 * IMAGE_PITCH,
                    r.size.x,
                    r.size.y,
                );
                (IMAGE_ID + i as u64, name.as_str(), rect)
            })
    }

    fn intersects_clip(&self, r: Rect) -> bool {
        r.origin.y < self.clip_bottom && r.origin.y + r.size.y > self.clip_top
    }

    fn fully_visible(&self, r: Rect) -> bool {
        r.origin.y >= self.clip_top && r.origin.y + r.size.y <= self.clip_bottom
    }

    pub(super) fn hit(&self, values: &Sources, p: Point2D) -> Option<ShaderTexture> {
        if p.y < self.clip_top || p.y >= self.clip_bottom {
            return None;
        }
        self.segments()
            .into_iter()
            .find_map(|(_, _, texture, rect)| rect.contains(p).then_some(texture))
            .or_else(|| {
                self.images(values).find_map(|(_, url, rect)| {
                    rect.contains(p)
                        .then(|| ShaderTexture::Image { url: url.into() })
                })
            })
    }

    pub(super) fn by_id(&self, values: &Sources, id: u64) -> Option<ShaderTexture> {
        self.segments()
            .into_iter()
            .find_map(|(key, _, texture, rect)| {
                (id == key && self.fully_visible(rect)).then_some(texture)
            })
            .or_else(|| {
                self.images(values).find_map(|(key, url, rect)| {
                    (id == key && self.fully_visible(rect))
                        .then(|| ShaderTexture::Image { url: url.into() })
                })
            })
    }

    pub(super) fn paint(&self, cx: &mut PaintCx<'_>, values: &Sources, theme: &Theme) {
        if self.intersects_clip(self.source) {
            shape_paint::text(cx, self.source, "Source", 0.0, FONT, theme.muted_foreground);
            for (_, label, texture, rect) in self.segments() {
                paint_choice(cx, theme, rect, label, values.active == texture);
            }
        }
        if values.extra_height() == 0.0 {
            return;
        }
        if self.intersects_clip(self.links) {
            let title = if let Some(url) = values.missing_image() {
                format!("Image not linked · {url}")
            } else {
                "Linked project images".to_owned()
            };
            shape_paint::text(cx, self.links, &title, 0.0, FONT, theme.muted_foreground);
        }
        for (_, url, rect) in self
            .images(values)
            .filter(|(_, _, r)| self.intersects_clip(*r))
        {
            paint_choice(cx, theme, rect, url, is_active_image(values, url));
        }
    }

    pub(super) fn extend(
        &self,
        tree: &mut TreeUpdate,
        values: &Sources,
        panel: &PropertyPanel,
        logical: Rect,
        children: &mut Vec<NodeId>,
    ) {
        let mut modes = Vec::new();
        for (id, label, texture, rect) in self
            .segments()
            .into_iter()
            .filter(|(_, _, _, rect)| self.fully_visible(*rect))
        {
            let n = button(
                tree,
                id,
                label,
                values.active == texture,
                panel.physical_rect(logical, rect),
            );
            modes.push(n);
        }
        let before_rows = children.first().is_some_and(|id| id.0 == super::CLOSE_ID) as usize;
        drop(children.splice(before_rows..before_rows, modes));
        for (id, url, rect) in self
            .images(values)
            .filter(|(_, _, rect)| self.fully_visible(*rect))
        {
            children.push(button(
                tree,
                id,
                &format!("Image · {url}"),
                is_active_image(values, url),
                panel.physical_rect(logical, rect),
            ));
        }
    }
}

fn is_active_image(values: &Sources, url: &str) -> bool {
    matches!(&values.active, ShaderTexture::Image {url: active} if active.as_str() == url)
}

fn paint_choice(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, label: &str, current: bool) {
    shape_paint::surface(cx, theme, rect);
    if current {
        cx.backend.stroke_round_rect(rect, 6.0, theme.primary, 1.0);
    }
    let fitted = text_metrics::fit_chrome(cx.backend, label, (rect.size.x - 12.0).max(0.0), FONT);
    shape_paint::text(
        cx,
        rect,
        &fitted,
        6.0,
        FONT,
        if current {
            theme.foreground
        } else {
            theme.muted_foreground
        },
    );
}

fn button(tree: &mut TreeUpdate, id: u64, label: &str, current: bool, r: Rect) -> NodeId {
    let end = r.origin + r.size;
    let mut node = Node::new(Role::Button);
    node.set_label(label);
    node.set_bounds(accesskit::Rect::new(
        r.origin.x.into(),
        r.origin.y.into(),
        end.x.into(),
        end.y.into(),
    ));
    node.set_toggled(if current {
        Toggled::True
    } else {
        Toggled::False
    });
    node.add_action(Action::Focus);
    node.add_action(Action::Click);
    let id = NodeId(id);
    tree.nodes.push((id, node));
    id
}
