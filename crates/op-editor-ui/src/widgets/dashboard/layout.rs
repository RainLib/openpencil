use op_editor_core::{
    editor_ui_state::dashboard::{DashboardTab as Tab, DashboardTarget as Target},
    scene_template_catalog::TemplateScene,
    EditorState,
};

use crate::{Point2D, Rect};

#[derive(Clone, Copy)]
pub(super) struct Control {
    pub target: Target,
    pub rect: Rect,
    pub pinned: bool,
}

pub(super) struct DashboardLayout {
    pub panel: Rect,
    pub body: Rect,
    pub header: f32,
    pub hero: Rect,
    pub files_y: f32,
    pub empty: Rect,
    pub controls: Vec<Control>,
    pub max_scroll: f32,
    pub offset: f32,
}

impl DashboardLayout {
    pub fn new(state: &EditorState, w: f32, h: f32) -> Self {
        let size = Point2D::new((w - 32.0).clamp(0.0, 1100.0), (h - 32.0).clamp(0.0, 720.0));
        let panel = Rect {
            origin: (Point2D::new(w, h) - size) * 0.5,
            size,
        };
        let (x, y) = (panel.origin.x, panel.origin.y);
        let header = 52.0_f32.min(size.y);
        let padding = 20.0_f32.min(size.x * 0.08);
        let body = Rect::xywh(
            x + padding,
            y + header,
            (size.x - padding * 2.0).max(0.0),
            size.y - header,
        );
        let mut controls = Vec::new();
        let close = 26.0_f32.min(size.x * 0.2);
        let right = x + size.x - padding;
        controls.push(Control {
            target: Target::Close,
            rect: Rect::xywh(right - close, y + (header - close) * 0.5, close, close),
            pinned: true,
        });
        let new_width = 92.0_f32.min(size.x * 0.35);
        controls.push(Control {
            target: Target::New,
            rect: Rect::xywh(
                right - close - 8.0 - new_width,
                y + (header - close) * 0.5,
                new_width,
                close,
            ),
            pinned: true,
        });
        let narrow = size.x < 640.0;
        let mut cursor = y + if narrow { 72.0 } else { 112.0 };
        row(
            &mut controls,
            body,
            &mut cursor,
            28.0,
            &[
                (Target::Templates(None), 126.0),
                (Target::Templates(Some(TemplateScene::Web)), 98.0),
                (Target::Templates(Some(TemplateScene::App)), 86.0),
                (Target::Templates(Some(TemplateScene::Slides)), 73.0),
            ],
        );
        cursor += if narrow { 14.0 } else { 28.0 };
        let hero_width = body.size.x.min(768.0);
        let hero = Rect::xywh(x + (size.x - hero_width) * 0.5, cursor, hero_width, 104.0);
        let mut hero_controls = cursor + 56.0;
        row(
            &mut controls,
            hero,
            &mut hero_controls,
            30.0,
            &[(Target::Open, 134.0), (Target::Studio, 112.0)],
        );
        let hero = Rect::xywh(
            hero.origin.x,
            hero.origin.y,
            hero_width,
            (hero_controls + 8.0 - cursor).max(104.0),
        );
        cursor += hero.size.y + 18.0;
        row(
            &mut controls,
            body,
            &mut cursor,
            38.0,
            &[
                (Target::Figma, 164.0),
                (Target::Html, 178.0),
                (Target::Image, 176.0),
            ],
        );
        cursor += if narrow { 34.0 } else { 73.0 };
        let files_y = cursor;
        let bx = body.origin.x;
        let tab_area = Rect::xywh(
            bx + if body.size.x > 323.0 { 56.0 } else { 0.0 },
            body.origin.y,
            (body.size.x - if body.size.x > 323.0 { 56.0 } else { 0.0 }).max(0.0),
            28.0,
        );
        if body.size.x <= 323.0 {
            cursor += 28.0;
        }
        let tab_y = cursor;
        let mut tab_x = tab_area.origin.x;
        let tabs_width: f32 = 75.0 + 62.0 + 122.0 + 8.0;
        let shrink = (tab_area.size.x / tabs_width).min(1.0);
        for (tab, width) in Tab::ALL.into_iter().zip([75.0, 62.0, 122.0]) {
            controls.push(Control {
                target: Target::Tab(tab),
                rect: Rect::xywh(tab_x, tab_y, width * shrink, 28.0),
                pinned: false,
            });
            tab_x += (width + 4.0) * shrink;
        }
        cursor += 28.0;
        if body.size.x < 393.0 {
            cursor += 32.0;
        }
        let modes_y = cursor - 28.0;
        for (index, target) in [Target::Grid, Target::List].into_iter().enumerate() {
            controls.push(Control {
                target,
                rect: Rect::xywh(
                    bx + body.size.x - 56.0 + index as f32 * 28.0,
                    modes_y,
                    28.0,
                    28.0,
                ),
                pinned: false,
            });
        }
        cursor += 16.0;
        let empty = Rect::xywh(bx, cursor, body.size.x, if narrow { 104.0 } else { 172.0 });
        let dashboard = &state.editor_ui.home.dashboard;
        let count = state.editor_ui.recent_files.len();
        if dashboard.tab == Tab::Recents && count > 0 && body.size.x > 0.0 {
            let gap = 14.0;
            let columns = if dashboard.list {
                1
            } else {
                ((body.size.x + gap) / 330.0).floor().max(1.0) as usize
            };
            let card_w = (body.size.x - gap * (columns - 1) as f32) / columns as f32;
            let card_w = if dashboard.list || narrow {
                card_w
            } else {
                card_w.min(338.0)
            };
            let card_h = if dashboard.list {
                46.0
            } else {
                (card_w * 0.79).clamp(132.0, 268.0)
            };
            for i in 0..count {
                controls.push(Control {
                    target: Target::Recent(i),
                    rect: Rect::xywh(
                        bx + (i % columns) as f32 * (card_w + gap),
                        cursor + (i / columns) as f32 * (card_h + gap),
                        card_w,
                        card_h,
                    ),
                    pinned: false,
                });
            }
            cursor += count.div_ceil(columns) as f32 * (card_h + gap) - gap;
        } else {
            cursor += empty.size.y;
        }
        let max_scroll = (cursor + 24.0 - body.origin.y - body.size.y).max(0.0);
        let offset = dashboard.scroll.clamp(0.0, max_scroll);
        for control in controls.iter_mut().filter(|control| !control.pinned) {
            control.rect.origin.y -= offset;
        }
        Self {
            panel,
            body,
            header,
            controls,
            max_scroll,
            offset,
            hero: slide(hero, offset),
            files_y: files_y - offset,
            empty: slide(empty, offset),
        }
    }

    pub fn visible(&self, control: Control) -> bool {
        control.pinned || intersection(self.body, control.rect).is_some()
    }

    pub fn hit(&self, point: Point2D) -> Option<Target> {
        self.controls
            .iter()
            .find(|c| (c.pinned || self.body.contains(point)) && c.rect.contains(point))
            .map(|c| c.target)
    }
}

fn slide(mut rect: Rect, offset: f32) -> Rect {
    rect.origin.y -= offset;
    rect
}

fn row(out: &mut Vec<Control>, bounds: Rect, y: &mut f32, height: f32, specs: &[(Target, f32)]) {
    let gap = 8.0;
    let mut rest = specs;
    while !rest.is_empty() {
        let mut count = 1;
        let mut line = rest[0].1.min(bounds.size.x);
        while let Some((_, width)) = rest.get(count) {
            if line + width + gap > bounds.size.x {
                break;
            }
            line += width + gap;
            count += 1;
        }
        let mut x = bounds.origin.x + (bounds.size.x - line) * 0.5;
        for &(target, width) in &rest[..count] {
            let width = width.min(bounds.size.x);
            out.push(Control {
                target,
                rect: Rect::xywh(x, *y, width, height),
                pinned: false,
            });
            x += width + gap;
        }
        *y += height;
        rest = &rest[count..];
        if !rest.is_empty() {
            *y += gap;
        }
    }
}

pub(super) fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let lo = a.origin.max(b.origin);
    let hi = (a.origin + a.size).min(b.origin + b.size);
    let size = hi - lo;
    (size.x > 0.0 && size.y > 0.0).then_some(Rect { origin: lo, size })
}

pub(super) fn scale_rect(rect: Rect, pivot: Point2D, scale: f32) -> Rect {
    Rect {
        origin: pivot + (rect.origin - pivot) * scale,
        size: rect.size * scale,
    }
}

pub(super) fn label(target: Target) -> &'static str {
    match target {
        Target::Close => "Close Dashboard",
        Target::New => "New File",
        Target::Open => "Open local file",
        Target::Studio => "Open Studio",
        Target::Templates(None) => "Local templates",
        Target::Templates(Some(TemplateScene::Web)) => "Web pages",
        Target::Templates(Some(TemplateScene::App)) => "App UI",
        Target::Templates(Some(TemplateScene::Slides)) => "Slides",
        Target::Templates(Some(_)) => "Templates",
        Target::Figma => "Import from Figma",
        Target::Html => "Import HTML snapshot",
        Target::Image => "Import image / SVG",
        Target::Tab(Tab::Recents) => "Recents",
        Target::Tab(Tab::Drafts) => "Drafts",
        Target::Tab(Tab::DesignSystems) => "Design Systems",
        Target::Grid => "Grid view",
        Target::List => "List view",
        Target::Recent(_) => "Recent file",
    }
}
