//! Pen geometry and the shared runtime routes for shadow blend authoring.

use jian_ops_schema::style::BlendMode;
use op_editor_core::PenNodeExt;

use super::*;

const WIDE: (f32, f32) = (1298.0, 900.0);
const COMPACT: (f32, f32) = (820.0, 760.0);

fn open_blend(host: &mut Host) -> blend_picker::Menu {
    host.click(center(host.layout().blend_trigger().unwrap()));
    blend_picker::open_menu(&host.state, host.layout()).expect("open shadow blend list")
}

fn shared_press(host: &mut Host, point: Point2D) {
    let (w, h) = host.size;
    assert!(
        host.press_editor_navigation(point, w, h),
        "menu owns the press before underlying chrome"
    );
}

fn shared_scroll(host: &mut Host, point: Point2D, delta: f32) -> Option<bool> {
    crate::widgets::editor_menus::scroll(&mut host.state, point, delta, host.size, 40)
}

fn almost(a: f32, b: f32) {
    assert!((a - b).abs() < 0.02, "{a} should be {b}");
}

#[test]
fn pen_shadow_blend_trigger_and_group_rows_match_the_measurements() {
    let mut state = selected(WIDE);
    let rail = Rect::xywh(1069.0, 52.0, 221.0, 840.0);
    let row = Rect::xywh(1084.0, 685.0, 140.0, 28.0);
    let layout = Layout::new(rail, row, WIDE, None, Kind::InnerShadow, false).unwrap();
    assert_eq!(layout.trigger(), Rect::xywh(814.0, 632.5, 210.0, 24.0));
    assert_eq!(
        layout.blend_trigger(),
        Some(Rect::xywh(1028.0, 632.5, 24.0, 24.0))
    );
    assert!(blend_picker::trigger(&mut state, layout));
    let menu = blend_picker::open_menu(&state, layout).unwrap();
    assert_eq!(menu.rows().count(), 9);
    for (r, expected_y) in menu.rows().zip([
        629.701, 664.851, 691.451, 718.051, 744.651, 779.801, 806.401, 833.001, 859.601,
    ]) {
        almost(r.bounds.origin.x, 1022.95);
        almost(r.bounds.origin.y, expected_y);
        almost(r.bounds.size.x, 112.1);
        almost(r.bounds.size.y, 26.6);
    }
    assert!(menu.bounds().origin.y + menu.bounds().size.y <= WIDE.1 - EDGE);

    let taller = Layout::new(rail, row, (WIDE.0, 1400.0), None, Kind::InnerShadow, false).unwrap();
    let all: Vec<_> = blend_picker::open_menu(&state, taller)
        .unwrap()
        .rows()
        .collect();
    assert_eq!(
        all.iter()
            .map(|r| blend_picker::label(&state, r.index))
            .collect::<Vec<_>>(),
        [
            "Normal",
            "Darken",
            "Multiply",
            "Color burn",
            "Linear Burn",
            "Lighten",
            "Screen",
            "Color dodge",
            "Linear Dodge",
            "Overlay",
            "Soft light",
            "Hard light",
            "Difference",
            "Exclusion",
            "Hue",
            "Saturation",
            "Color",
            "Luminosity",
        ]
    );
    for (i, pair) in all.windows(2).enumerate() {
        let group_gap = if [0, 4, 8, 11, 13].contains(&i) {
            8.55
        } else {
            0.0
        };
        almost(
            pair[1].bounds.origin.y - pair[0].bounds.origin.y,
            26.6 + group_gap,
        );
    }
    for kind in [
        Kind::DropShadow,
        Kind::LayerBlur,
        Kind::BackgroundBlur,
        Kind::Shader,
    ] {
        let layout = Layout::new(rail, row, WIDE, None, kind, false).unwrap();
        assert_eq!(layout.blend_trigger().is_some(), kind == Kind::DropShadow);
    }
}

#[test]
fn shadow_blend_popup_caps_to_its_own_composer_overlap_on_a_short_viewport() {
    let mut state = selected(COMPACT);
    // The card lives left of this dock but its blend list extends into it.
    let size = (820.0, 480.0);
    let composer = Rect::xywh(590.0, 390.0, 222.0, 82.0);
    let rail = Rect::xywh(591.0, 52.0, 221.0, 420.0);
    let row = Rect::xywh(606.0, 390.0, 140.0, 36.0);
    let layout = Layout::new(rail, row, size, Some(composer), Kind::InnerShadow, false).unwrap();
    assert!(layout.bounds.origin.x + layout.bounds.size.x < composer.origin.x);
    assert!(blend_picker::trigger(&mut state, layout));
    let menu = blend_picker::open_menu(&state, layout).unwrap();
    let bounds = menu.bounds();
    assert!(bounds.origin.x + bounds.size.x > composer.origin.x);
    assert!(bounds.origin.y + bounds.size.y + GAP <= composer.origin.y);
    let start = menu.rows().next().unwrap();
    assert_eq!(start.index, 0);
    blend_picker::menu_key(&mut state, layout, "End", 0);
    let bottom = blend_picker::open_menu(&state, layout).unwrap();
    assert_eq!(
        bottom.bounds(),
        bounds,
        "revealing choices does not move the popup"
    );
    let last = bottom.rows().last().unwrap();
    assert_eq!(last.index, 17);
    almost(last.bounds.size.y, 26.6);
    assert!(last.bounds.origin.y + last.bounds.size.y < composer.origin.y);
}

#[test]
fn shadow_blend_scrolling_keeps_modal_authority_over_the_inspector() {
    let mut host = Host::new(COMPACT);
    let before = host.state.doc.clone();
    let original_fields = model::shadow(&host.state).unwrap().clone();
    let node_blend = host
        .state
        .selected_node()
        .unwrap()
        .base()
        .blend_mode
        .clone();
    let menu = open_blend(&mut host);
    let rows: Vec<_> = menu.rows().collect();
    let gap = Point2D::new(
        center(menu.bounds()).x,
        (rows[0].bounds.origin.y + rows[0].bounds.size.y + rows[1].bounds.origin.y) * 0.5,
    );
    shared_press(&mut host, gap);
    assert_eq!(host.state.doc, before);
    assert!(blend_picker::open_menu(&host.state, host.layout()).is_some());

    assert_eq!(
        shared_scroll(&mut host, Point2D::splat(2.0), -800.0),
        Some(false)
    );
    assert_eq!(
        shared_scroll(&mut host, center(menu.bounds()), -800.0),
        Some(true)
    );
    assert_eq!(host.state.doc, before, "scrolling does not choose a mode");
    let menu = blend_picker::open_menu(&host.state, host.layout()).unwrap();
    let last = menu.rows().last().unwrap();
    assert_eq!(last.index, 17);
    let point = center(last.bounds);
    assert!(
        point.x > host.rail().origin.x,
        "Pen menu overlaps the Inspector rail"
    );
    assert_eq!(
        shared_scroll(&mut host, point, -1000.0),
        Some(false),
        "the scroll endpoint still owns input"
    );
    shared_press(&mut host, point);
    assert_eq!(model::blend_mode(&host.state), Some(&BlendMode::Luminosity));
    assert_eq!(
        host.state.selected_node().unwrap().base().blend_mode,
        node_blend
    );
    let shadow = model::shadow(&host.state).unwrap();
    assert_eq!(
        (shadow.offset_x, shadow.offset_y, shadow.blur, &shadow.color),
        (
            original_fields.offset_x,
            original_fields.offset_y,
            original_fields.blur,
            &original_fields.color
        )
    );
    assert!(blend_picker::open_menu(&host.state, host.layout()).is_none());

    open_blend(&mut host);
    let field = center(host.layout().field(BLUR));
    shared_press(&mut host, field);
    assert!(
        host.state.editor_ui.effect_param_focus.is_none(),
        "covered field does not receive the dismissal"
    );
    assert!(matches!(
        blend_picker::mode(&host.state),
        BlendPicker::Trigger
    ));
    host.click(field);
    assert_eq!(
        host.state.editor_ui.effect_param_focus.unwrap().field,
        EffectField::Blur
    );
}

#[test]
fn shadow_blend_keyboard_accessibility_and_history_share_the_visible_list() {
    let mut host = Host::new(COMPACT);
    let original = host.state.doc.clone();
    host.key("Tab", false);
    let initial = host.tree();
    let (type_id, _) = Host::node(&initial, Role::ComboBox, "Inner Shadow");
    let (blend_id, trigger) = Host::node(&initial, Role::ComboBox, "Normal");
    assert_eq!(trigger.description(), Some("Blend mode"));
    assert_ne!(type_id, blend_id);
    assert_eq!(initial.focus, type_id);
    host.key("Tab", false);
    assert_eq!(host.tree().focus, blend_id);
    host.key(" ", false);
    let open = host.tree();
    assert!(Host::node(&open, Role::Dialog, "Inner Shadow").1.is_modal());
    let (_, list) = Host::node(&open, Role::ListBox, "Blend mode");
    assert_eq!(list.size_of_set(), Some(18));
    let (normal, item) = Host::node(&open, Role::ListBoxOption, "Normal");
    assert_eq!(item.is_selected(), Some(true));
    assert_eq!(open.focus, normal);
    assert!(open
        .nodes
        .iter()
        .all(|(_, node)| node.label() != Some("Luminosity")));
    assert_eq!(
        accessibility::host_action(&mut host, type_id.0, false),
        Some(false),
        "the type control is covered"
    );
    host.key("PageDown", false);
    assert_ne!(host.tree().focus, normal);
    host.key("End", false);
    let revealed = host.tree();
    let (last, item) = Host::node(&revealed, Role::ListBoxOption, "Luminosity");
    assert_eq!(item.position_in_set(), Some(18));
    assert_eq!(item.is_selected(), Some(false));
    assert_eq!(revealed.focus, last);
    let rect = blend_picker::open_menu(&host.state, host.layout())
        .unwrap()
        .rows()
        .last()
        .unwrap()
        .bounds;
    assert_eq!(
        item.bounds(),
        Some(accesskit::Rect::new(
            rect.origin.x.into(),
            rect.origin.y.into(),
            (rect.origin.x + rect.size.x).into(),
            (rect.origin.y + rect.size.y).into(),
        ))
    );
    host.key("Enter", false);
    let committed = host.tree();
    assert_eq!(
        committed.focus,
        Host::node(&committed, Role::ComboBox, "Luminosity").0
    );
    assert_eq!(model::blend_mode(&host.state), Some(&BlendMode::Luminosity));

    host.key(" ", false);
    let checked = host.tree();
    let (same, item) = Host::node(&checked, Role::ListBoxOption, "Luminosity");
    assert_eq!(item.is_selected(), Some(true));
    assert_eq!(checked.focus, same);
    let rev = host.state.document_revision();
    assert_eq!(
        accessibility::host_action(&mut host, same.0, false),
        Some(true)
    );
    assert_eq!(host.state.document_revision(), rev);
    assert!(host.state.undo());
    assert_eq!(host.state.doc, original);
    assert_eq!(model::kind(&host.state), Some(Kind::InnerShadow));
    assert!(matches!(blend_picker::mode(&host.state), BlendPicker::Idle));
    assert!(host.state.redo());
    assert_eq!(model::blend_mode(&host.state), Some(&BlendMode::Luminosity));
    open_blend(&mut host);
    let rev = host.state.document_revision();
    host.key("Escape", false);
    assert!(
        model::index(&host.state).is_none(),
        "Escape dismisses the entire card"
    );
    assert_eq!(host.state.document_revision(), rev);
}

#[test]
fn drop_shadow_blend_accepts_linear_modes_through_semantic_row_actions() {
    let mut host = Host::new(WIDE);
    host.click(center(host.layout().trigger()));
    let menu = type_picker::open_menu(&host.state, host.layout()).unwrap();
    host.click(center(menu.row(Kind::DropShadow)));
    assert_eq!(model::kind(&host.state), Some(Kind::DropShadow));
    let id = Host::node(&host.tree(), Role::ComboBox, "Normal").0;
    assert_eq!(
        accessibility::host_action(&mut host, id.0, false),
        Some(true)
    );
    for _ in 0..5 {
        host.key("ArrowDown", false);
    }
    let (burn, _) = Host::node(&host.tree(), Role::ListBoxOption, "Linear Burn");
    assert_eq!(
        accessibility::host_action(&mut host, burn.0, true),
        Some(true)
    );
    assert_eq!(host.tree().focus, burn);
    assert_eq!(
        accessibility::host_action(&mut host, burn.0, false),
        Some(true)
    );
    assert_eq!(model::blend_mode(&host.state), Some(&BlendMode::LinearBurn));
    assert_eq!(model::kind(&host.state), Some(Kind::DropShadow));
    open_blend(&mut host);
    for _ in 0..4 {
        host.key("ArrowDown", false);
    }
    let dodge = Host::node(&host.tree(), Role::ListBoxOption, "Linear Dodge").0;
    assert_eq!(
        accessibility::host_action(&mut host, dodge.0, false),
        Some(true)
    );
    assert_eq!(
        model::blend_mode(&host.state),
        Some(&BlendMode::LinearDodge)
    );
    open_blend(&mut host);
    assert!(host.dismiss_editor_navigation());
    assert!(model::index(&host.state).is_none());
}

#[test]
fn shadow_blend_droplet_tint_tracks_authored_mode_even_without_picker_focus() {
    use crate::widgets::test_capture_backend::CaptureBackend;

    let mut host = Host::new(WIDE);
    let paint_droplet = |host: &Host| {
        let mut backend = CaptureBackend::default();
        let panel = PropertyPanel::for_selection(&host.state).unwrap();
        blend_picker::paint_trigger(
            &mut PaintCx {
                backend: &mut backend,
            },
            &host.state,
            &panel.theme,
            host.layout(),
        );
        (backend, panel.theme)
    };
    let (normal, theme) = paint_droplet(&host);
    assert!(normal.round_fills.is_empty());
    assert_eq!(normal.svg_strokes[0].2, 16.0);
    assert_eq!(normal.svg_strokes[0].3, theme.muted_foreground);
    assert!(model::set_blend_mode(
        &mut host.state,
        BlendMode::LinearDodge
    ));
    assert!(matches!(blend_picker::mode(&host.state), BlendPicker::Idle));
    let (changed, theme) = paint_droplet(&host);
    assert_eq!(changed.svg_strokes[0].3, theme.primary);
    assert_eq!(
        changed.round_fills[0].0,
        host.layout().blend_trigger().unwrap()
    );
    assert_eq!(changed.round_fills[0].2, theme.primary.with_alpha(0.18));
    assert!(host.state.undo());
    assert!(paint_droplet(&host).0.round_fills.is_empty());
}
