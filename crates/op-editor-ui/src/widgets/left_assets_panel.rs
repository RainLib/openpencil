//! The editor rail's document origins and UI kit library. Paint, pointer,
//! keyboard and assistive actions are all projections of this layout.

use std::hash::{DefaultHasher, Hash, Hasher};

use op_editor_core::editor_ui_state::left_assets::ComponentOrigin;
use op_editor_core::editor_ui_state::left_assets::{
    LeftAssetsState, LinkedLibraryPickScope, MissingLinkedLibrary,
};
use op_editor_core::{EditorState, LeftPanelTab, PenNodeExt};

use super::{draw_icon, Icon, PaintCx};
use super::{host_canvas_geometry, sidebar_navigation_chrome as chrome, slides_panel_flow};
use crate::layout_scene::{LayoutScene, SceneNode};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout, Theme};

mod input;
pub use input::{
    blur_pointer, host_action, host_hover, host_key, host_press, host_release, scroll, text,
};
mod linked;
pub use linked::{
    file_name as linked_library_file_name, link_picker_at, linked_picker_surface_available,
};
pub mod locate_dialog;
mod placement;
pub use placement::{paint_drop_target, track_component_placement};
mod semantic;
pub use semantic::{extend, is_asset_control};

const HIT_PREFIX: u64 = 0x0007_0000_0000_0000;
pub const SEARCH_ID: u64 = HIT_PREFIX;
pub const IMPORT_ID: u64 = HIT_PREFIX + 1;
const BROWSE_ID: u64 = HIT_PREFIX + 2;
pub const LIST_ID: u64 = HIT_PREFIX + 3;
const CREATE_ID: u64 = HIT_PREFIX + 4;
const CREATE_HINT_ID: u64 = HIT_PREFIX + 5;

const PAD: f32 = 12.0;
const SEARCH_HEIGHT: f32 = 32.0;
const ROW_HEIGHT: f32 = 32.0;
const CREATE_HINT_HEIGHT: f32 = 27.5;
const CREATE_HINT_FONT: f32 = 13.0;
const CARD_GAP: f32 = 8.0;
const CARD_LABEL: f32 = 20.0;
const HEADING_HEIGHT: f32 = 27.0;
const LINK_BUTTON_SIZE: f32 = 24.0;
const FONT: f32 = 12.0;

pub fn tab_active(state: &EditorState) -> bool {
    super::editor_workspace::active(state) && state.editor_ui.slides_panel.tab.is_assets()
}

pub fn owns_point(state: &EditorState, point: Point2D, w: f32, h: f32) -> bool {
    tab_active(state)
        && state.editor_ui.sidebar_open
        && contains(
            host_canvas_geometry::layer_panel_rect_at(state, w, h),
            point,
        )
}

fn available(state: &EditorState, now: u64) -> bool {
    tab_active(state)
        && state.editor_ui.sidebar_open
        && !state.editor_ui.component_browser_open
        && !super::editor_menus::higher_surface(state, now)
}

pub fn search_focused(state: &EditorState) -> bool {
    available(state, state.editor_ui.editor_chrome_motion.sampled_at())
        && state.editor_ui.slides_panel.tab == LeftPanelTab::Components
        && state.editor_ui.left_assets.focus == Some(SEARCH_ID)
        && state.editor_ui.left_assets.scope == Some(state.document_generation())
}

fn t(state: &EditorState, key: &'static str) -> &'static str {
    super::editor_state_ext::translate(&state.editor_ui, key)
}

#[derive(Clone)]
enum Item {
    Heading,
    LinkedHeading(LinkedLibraryPickScope),
    Caption,
    CreateHint,
    Create(bool),
    Origin(ComponentOrigin),
    LinkedLibrary(String),
    MissingLibrary {
        alias: String,
        relative_uri: String,
        target: Option<MissingLinkedLibrary>,
    },
    Kit(String),
    Browse,
    Import,
}

impl Item {
    fn id(&self) -> Option<u64> {
        Some(match self {
            Self::Heading | Self::Caption | Self::CreateHint => return None,
            Self::LinkedHeading(scope) => linked::picker_id(*scope),
            Self::Browse => BROWSE_ID,
            Self::Import => IMPORT_ID,
            Self::Create(_) => CREATE_ID,
            Self::Origin(ComponentOrigin::Linked(target)) => linked::row_id(false, target),
            Self::Origin(origin) => row_id(false, origin.local_id()?.as_str()),
            Self::LinkedLibrary(_) => return None,
            Self::MissingLibrary { target, .. } => linked::missing_row_id(target.as_ref()?),
            Self::Kit(id) => row_id(true, id),
        })
    }

    fn icon(&self) -> Option<Icon> {
        Some(match self {
            Self::Heading | Self::Caption | Self::CreateHint => return None,
            Self::LinkedHeading(_) => return None,
            Self::Browse | Self::Kit(_) => Icon::Library,
            Self::LinkedLibrary(_) | Self::MissingLibrary { .. } => Icon::Library,
            Self::Import => Icon::Upload,
            Self::Create(_) | Self::Origin(_) => Icon::Component,
        })
    }

    fn is_link_picker(&self) -> bool {
        matches!(self, Self::LinkedHeading(_))
    }

    fn is_heading(&self) -> bool {
        matches!(self, Self::Heading) || self.is_link_picker()
    }

    fn is_bound_picker_target(&self) -> bool {
        if matches!(
            self,
            Self::MissingLibrary {
                target: Some(_),
                ..
            }
        ) {
            return true;
        }
        self.is_link_picker()
    }
}

fn row_id(kit: bool, key: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    key.hash(&mut hash);
    HIT_PREFIX | (1 << 47) | ((hash.finish() & ((1 << 46) - 1)) << 1) | u64::from(kit)
}

struct Row {
    item: Item,
    title: String,
    detail: Option<String>,
    offset: f32,
    height: f32,
    card: Option<(String, usize)>,
}

impl Row {
    fn hint_rect(rect: Rect) -> Rect {
        Rect::xywh(
            rect.origin.x + 2.0,
            rect.origin.y + 8.0,
            (rect.size.x - 4.0).max(0.0),
            rect.size.y - 8.0,
        )
    }

    fn target_rect(&self, rect: Rect) -> Option<Rect> {
        if self.item.is_link_picker() {
            (rect.size.x >= LINK_BUTTON_SIZE).then(|| {
                Rect::xywh(
                    rect.origin.x + rect.size.x - LINK_BUTTON_SIZE,
                    rect.origin.y + (rect.size.y - LINK_BUTTON_SIZE) * 0.5,
                    LINK_BUTTON_SIZE,
                    LINK_BUTTON_SIZE,
                )
            })
        } else {
            let mut rect = rect;
            if self.card.is_some() {
                rect.size.y -= CARD_GAP;
            }
            Some(rect)
        }
    }
}

struct Panel {
    body: Rect,
    title: Rect,
    search: Option<Rect>,
    list: Rect,
    rows: Vec<Row>,
    max_scroll: f32,
    offset: f32,
}

impl Panel {
    fn resolve(state: &EditorState, w: f32, h: f32) -> Option<Self> {
        let rail = host_canvas_geometry::layer_panel_rect_at(state, w, h);
        Self::new(state, rail)
    }

    fn new(state: &EditorState, rail: Rect) -> Option<Self> {
        if !tab_active(state) || rail.size.x <= 0.0 || rail.size.y <= 0.0 {
            return None;
        }
        let body = slides_panel_flow::layers_content_rect(state, rail);
        if body.size.x < 20.0 || body.size.y < 1.0 {
            return None;
        }
        let title = Rect::xywh(
            body.origin.x,
            body.origin.y,
            body.size.x,
            chrome::TITLE_HEIGHT.min(body.size.y),
        );
        let components = state.editor_ui.slides_panel.tab == LeftPanelTab::Components;
        let bottom = body.origin.y + body.size.y;
        let mut y = title.origin.y + title.size.y + if components { 12.0 } else { 8.0 };
        let x = body.origin.x + PAD.min(body.size.x / 8.0);
        let width = (body.origin.x + body.size.x - x) - (x - body.origin.x);
        let search = (components && bottom - y >= SEARCH_HEIGHT)
            .then(|| Rect::xywh(x, y, width, SEARCH_HEIGHT));
        if search.is_some() {
            y += SEARCH_HEIGHT + 8.0;
        }
        let list = Rect::xywh(x, y, width, (bottom - y - 6.0).max(0.0));
        let mut panel = Self {
            body,
            title,
            search,
            list,
            rows: Vec::new(),
            max_scroll: 0.0,
            offset: 0.0,
        };
        if components {
            panel.components(state);
        } else {
            panel.libraries(state);
        }
        panel.max_scroll = (panel.rows_height() - list.size.y).max(0.0);
        if state.editor_ui.left_assets.scope == Some(state.document_generation()) {
            panel.offset = if components {
                state.editor_ui.left_assets.component_scroll.offset
            } else {
                state.editor_ui.left_assets.library_scroll.offset
            }
            .clamp(0.0, panel.max_scroll);
        }
        Some(panel)
    }

    fn rows_height(&self) -> f32 {
        self.rows
            .last()
            .map_or(0.0, |last| last.offset + last.height)
    }

    fn push(&mut self, item: Item, title: impl Into<String>, detail: Option<String>) {
        let height = if matches!(item, Item::CreateHint) {
            CREATE_HINT_HEIGHT
        } else if item.is_heading() {
            HEADING_HEIGHT
        } else {
            ROW_HEIGHT
        };
        self.rows.push(Row {
            item,
            title: title.into(),
            detail,
            offset: self.rows_height(),
            height,
            card: None,
        });
    }

    fn card_width(&self) -> f32 {
        if self.list.size.x >= 140.0 {
            (self.list.size.x - CARD_GAP) * 0.5
        } else {
            self.list.size.x
        }
    }

    fn components(&mut self, state: &EditorState) {
        let ui = &state.editor_ui.left_assets;
        let query = if ui.scope == Some(state.document_generation()) {
            ui.search.text().trim()
        } else {
            ""
        };
        let terms = query.to_lowercase();
        let mut origins: Vec<_> = ComponentOrigin::document_catalog(state)
            .into_iter()
            .filter_map(|(origin, node, preview)| {
                let label = node
                    .base()
                    .name
                    .as_deref()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or(node.id_str());
                let folded = label.to_lowercase();
                terms
                    .split_whitespace()
                    .all(|term| folded.contains(term))
                    .then_some((origin, label, folded, preview))
            })
            .collect();
        origins.sort_unstable_by(|left, right| {
            left.2.cmp(&right.2).then_with(|| {
                left.0
                    .local_id()
                    .map(|id| id.as_str())
                    .cmp(&right.0.local_id().map(|id| id.as_str()))
            })
        });
        let enabled = state.can_create_selected_component() && !input::browser_library(state);
        self.push(
            Item::Create(enabled),
            t(state, "property.createComponent"),
            None,
        );
        if state.selection.is_empty() && !input::browser_library(state) {
            self.push(Item::CreateHint, t(state, "leftAssets.noOrigins"), None);
        }
        let start = self.rows.len();
        let top = self.rows_height() + 12.0;
        let height = self.card_width() + CARD_LABEL + CARD_GAP;
        let cols = if self.list.size.x >= 140.0 { 2 } else { 1 };
        for (index, (origin, label, _, preview)) in origins.into_iter().enumerate() {
            self.rows.push(Row {
                item: Item::Origin(origin),
                title: label.to_owned(),
                detail: None,
                offset: top + (index / cols) as f32 * height,
                height,
                card: Some((preview.to_owned(), index % cols)),
            });
        }
        self.linked_components(state, &terms);
        if self.rows.len() == start && !query.is_empty() {
            self.push(Item::Caption, t(state, "leftAssets.noMatches"), None);
        }
    }

    fn libraries(&mut self, state: &EditorState) {
        self.linked_libraries(state);
        self.push(Item::Import, t(state, "leftAssets.import"), None);
        self.push(Item::Browse, t(state, "leftAssets.browse"), None);
        self.push(Item::Caption, t(state, "leftAssets.kitsAreCopies"), None);
        for (built_in, label) in [(true, "leftAssets.builtIn"), (false, "leftAssets.imported")] {
            self.push(Item::Heading, t(state, label), None);
            let start = self.rows.len();
            for kit in state.ui_kits.iter().filter(|kit| kit.built_in == built_in) {
                self.push(
                    Item::Kit(kit.id.clone()),
                    &kit.name,
                    Some(kit.components.len().to_string()),
                );
            }
            if !built_in && self.rows.len() == start {
                self.push(Item::Caption, t(state, "leftAssets.noImported"), None);
            }
        }
    }

    fn visible_rows(&self) -> impl Iterator<Item = (&Row, Rect)> {
        self.rows.iter().filter_map(|row| {
            let y = self.list.origin.y + row.offset - self.offset;
            let (x, width) = if let Some((_, col)) = row.card.as_ref() {
                let width = self.card_width();
                (self.list.origin.x + *col as f32 * (width + CARD_GAP), width)
            } else {
                (self.list.origin.x, self.list.size.x)
            };
            let rect = Rect::xywh(x, y, width, row.height);
            (self.list.size.y > 0.0
                && y + row.height > self.list.origin.y
                && y < self.list.origin.y + self.list.size.y)
                .then_some((row, rect))
        })
    }

    fn clip_to_list(&self, rect: Rect) -> Option<Rect> {
        let top = rect.origin.y.max(self.list.origin.y);
        let bottom = (rect.origin.y + rect.size.y).min(self.list.origin.y + self.list.size.y);
        (bottom > top).then(|| Rect::xywh(rect.origin.x, top, rect.size.x, bottom - top))
    }

    fn hit(&self, point: Point2D) -> Option<u64> {
        if self.search.is_some_and(|r| contains(r, point)) {
            return Some(SEARCH_ID);
        }
        if !contains(self.list, point) {
            return None;
        }
        self.visible_rows()
            .find(|(row, rect)| {
                row.target_rect(*rect)
                    .is_some_and(|rect| contains(rect, point))
            })
            .and_then(|(row, _)| row.item.id())
    }
}

fn contains(rect: Rect, point: Point2D) -> bool {
    point.x >= rect.origin.x
        && point.x < rect.origin.x + rect.size.x
        && point.y >= rect.origin.y
        && point.y < rect.origin.y + rect.size.y
}

/// Draw the active asset body under the shared tab row and card clip.
pub fn paint(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    scene: &LayoutScene,
    scene_cache: &mut op_pen_loader::SceneBuildCache,
    rail: Rect,
    theme: &Theme,
    now: u64,
) -> bool {
    if !tab_active(state) {
        return false;
    }
    let tab = state.editor_ui.slides_panel.tab;
    let ui = &state.editor_ui.left_assets;
    let in_scope = ui.scope == Some(state.document_generation());
    let colors = chrome::SidebarColors::new(theme);
    let cx = &mut PaintCx { backend };
    let labels = slides_panel_flow::tab_row_desc(state);
    if let Some(tabs) = slides_panel_flow::tab_row(state, rail) {
        tabs.paint(cx, theme, state.editor_ui.slides_panel.hover, &labels);
    }
    let Some(panel) = Panel::new(state, rail) else {
        return true;
    };
    cx.backend.fill_rect(panel.body, colors.surface);
    chrome::paint_title(cx, panel.title, labels.label(tab), theme, true);
    if let Some(search) = panel.search {
        let focused = search_focused(state);
        cx.backend
            .fill_round_rect(search, 8.0, colors.tab_wash.with_alpha(0.3));
        cx.backend.stroke_round_rect(
            search,
            8.0,
            if focused { theme.primary } else { colors.edge },
            1.0,
        );
        let icon = 14.0_f32.min(search.size.x / 4.0);
        draw_icon(
            cx.backend,
            Icon::Search,
            search.origin + Point2D::new(8.0, (SEARCH_HEIGHT - icon) * 0.5),
            icon,
            colors.muted_ink,
            1.5,
        );
        let empty = Default::default();
        let input = if in_scope { &ui.search } else { &empty };
        let x = search.origin.x + 26.0;
        let field = Rect::xywh(
            x,
            search.origin.y,
            (search.size.x - 30.0).max(0.0),
            search.size.y,
        );
        super::property_panel_text_input::paint_text_input_view(
            cx,
            theme,
            input,
            field,
            FONT,
            2.0,
            jian_widgets::centered_text_baseline_y(field, FONT),
            now,
            t(state, "leftAssets.search"),
            focused,
        );
    }
    if panel.list.size.y <= 0.0 {
        return true;
    }
    let active = scene.active_page();
    let wanted = panel.visible_rows().filter_map(|(row, rect)| {
        (rect.origin.y + rect.size.x > panel.list.origin.y)
            .then(|| row.card.as_ref().map(|(id, _)| id.as_str()))
            .flatten()
    });
    let previews = scene_cache.component_previews(state, scene, wanted);
    cx.backend.save();
    cx.backend.clip_rect(panel.list);
    for (row, rect) in panel.visible_rows() {
        if let Some((id, _)) = row.card.as_ref() {
            let node = active
                .and_then(|page| page.find(id))
                .or_else(|| previews.find(id));
            paint_card(cx, theme, node, row, rect, in_scope.then_some(ui));
            continue;
        }
        if matches!(row.item, Item::CreateHint) {
            let hint = Row::hint_rect(rect);
            let title =
                super::file_menu::truncate_to_width(cx, &row.title, CREATE_HINT_FONT, hint.size.x);
            draw_label(
                cx,
                &title,
                hint.origin.x,
                jian_widgets::centered_text_baseline_y(hint, CREATE_HINT_FONT),
                CREATE_HINT_FONT,
                colors.muted_ink,
                400,
            );
            continue;
        }
        if let Item::Create(enabled) = row.item {
            let ui = in_scope.then_some(ui);
            let alpha = if !enabled {
                0.5
            } else if ui.is_some_and(|ui| ui.hover == Some(CREATE_ID)) {
                0.9
            } else {
                1.0
            };
            cx.backend
                .fill_round_rect(rect, 8.0, theme.foreground.with_alpha(alpha));
            let ink = theme.canvas_surface;
            let text =
                TextLayout::single_run(&row.title, "system-ui", FONT, ink.to_jian(), Point2D::ZERO)
                    .with_font_weight(600);
            let width = cx.backend.measure_text_weighted(&row.title, FONT, 600);
            let x = rect.origin.x + ((rect.size.x - width - 17.0) * 0.5).max(5.0);
            draw_icon(
                cx.backend,
                Icon::Component,
                Point2D::new(x, rect.origin.y + 9.0),
                14.0,
                ink,
                1.5,
            );
            let y = jian_widgets::centered_text_baseline_y(rect, FONT);
            cx.backend.draw_text(&text, Point2D::new(x + 17.0, y));
            if ui.is_some_and(|ui| ui.focus == Some(CREATE_ID) && ui.keyboard_focus) {
                crate::workspace_accessibility::paint_focus(cx.backend, rect, 8.0, theme);
            }
            continue;
        }
        let mut trailing = 0.0;
        if let (Some(id), Some(target)) = (row.item.id(), row.target_rect(rect)) {
            if in_scope && ui.hover == Some(id) {
                cx.backend.fill_round_rect(target, 6.0, colors.row_hover);
            }
            if row.item.is_link_picker() {
                draw_icon(
                    cx.backend,
                    Icon::Plus,
                    target.origin + Point2D::new(5.0, 5.0),
                    14.0,
                    colors.muted_ink,
                    1.5,
                );
                trailing = target.size.x;
            }
            if in_scope && ui.focus == Some(id) && ui.keyboard_focus {
                crate::workspace_accessibility::paint_focus(cx.backend, target, 6.0, theme);
            }
        }
        if matches!(row.item, Item::MissingLibrary { .. }) {
            let size = 12.0_f32.min(rect.size.x * 0.2);
            draw_icon(
                cx.backend,
                Icon::AlertTriangle,
                rect.origin + Point2D::new(rect.size.x - size - 6.0, (rect.size.y - size) * 0.5),
                size,
                theme.destructive,
                1.4,
            );
            trailing = size + 12.0;
        }
        let (inset, ink, weight) = if let Some(icon) = row.item.icon() {
            let size = 15.0_f32.min(rect.size.x * 0.25);
            draw_icon(
                cx.backend,
                icon,
                rect.origin + Point2D::new(7.0, (rect.size.y - size) * 0.5),
                size,
                colors.muted_ink,
                1.5,
            );
            (30.0, colors.ink, 400)
        } else {
            (
                5.0,
                colors.muted_ink,
                if row.item.is_heading() { 600 } else { 400 },
            )
        };
        let detail_width = row
            .detail
            .as_ref()
            .map_or(0.0, |count| count.len() as f32 * 7.0 + 8.0);
        let title = super::file_menu::truncate_to_width(
            cx,
            &row.title,
            FONT,
            (rect.size.x - inset - detail_width - trailing - 8.0).max(0.0),
        );
        let y = jian_widgets::centered_text_baseline_y(rect, FONT);
        draw_label(cx, &title, rect.origin.x + inset, y, FONT, ink, weight);
        if let Some(detail) = row.detail.as_ref().filter(|_| rect.size.x > 64.0) {
            draw_label(
                cx,
                detail,
                rect.origin.x + rect.size.x - detail_width,
                y,
                FONT,
                colors.muted_ink,
                400,
            );
        }
    }
    cx.backend.restore();
    true
}

fn paint_card(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    node: Option<&SceneNode>,
    row: &Row,
    rect: Rect,
    ui: Option<&LeftAssetsState>,
) {
    let thumb = Rect::xywh(rect.origin.x, rect.origin.y, rect.size.x, rect.size.x);
    let id = row.item.id();
    let hover = ui.is_some_and(|ui| ui.hover == id);
    let colors = chrome::SidebarColors::new(theme);
    cx.backend.fill_round_rect(
        thumb,
        6.0,
        if hover {
            colors.tab_wash
        } else {
            theme.canvas_surface
        },
    );
    if let Some(node) = node {
        let bounds = node.visual_bounds();
        let size = (thumb.size.x - 16.0).max(1.0);
        let zoom = size / bounds.size.x.max(bounds.size.y);
        if zoom.is_finite() && zoom > 0.0 {
            let origin =
                thumb.origin + (thumb.size - bounds.size * zoom) * 0.5 - bounds.origin * zoom;
            cx.backend.save();
            cx.backend.clip_round_rect(thumb, 6.0);
            super::canvas_viewport_paint::paint_node(cx, node, origin, zoom, thumb);
            cx.backend.restore();
        }
    } else {
        draw_icon(
            cx.backend,
            Icon::Component,
            thumb.origin + thumb.size * 0.5 - Point2D::splat(9.0),
            18.0,
            colors.muted_ink,
            1.5,
        );
    }
    if ui.is_some_and(|ui| ui.focus == id && ui.keyboard_focus) {
        crate::workspace_accessibility::paint_focus(cx.backend, thumb, 6.0, theme);
    }
    let title = super::file_menu::truncate_to_width(cx, &row.title, FONT, rect.size.x);
    let label = Rect::xywh(
        thumb.origin.x,
        thumb.origin.y + thumb.size.y,
        thumb.size.x,
        CARD_LABEL,
    );
    draw_label(
        cx,
        &title,
        label.origin.x,
        jian_widgets::centered_text_baseline_y(label, FONT),
        FONT,
        colors.ink,
        400,
    );
}

fn draw_label(
    cx: &mut PaintCx<'_>,
    label: &str,
    x: f32,
    y: f32,
    size: f32,
    ink: Color,
    weight: u16,
) {
    cx.backend.draw_text(
        &TextLayout::single_run(label, "system-ui", size, ink.to_jian(), Point2D::ZERO)
            .with_font_weight(weight),
        Point2D::new(x, y),
    );
}

#[cfg(test)]
mod tests;
