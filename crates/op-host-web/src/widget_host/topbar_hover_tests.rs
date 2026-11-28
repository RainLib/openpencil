use super::WidgetHost;
use op_editor_core::TopBarButton;
use op_editor_ui::widgets::{TopBar, TopBarHit, TOP_BAR_HEIGHT};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend, TextLayout};

#[test]
fn web_cursor_move_ignores_topbar_traffic_cluster() {
    let mut host = WidgetHost::new();
    host.last_viewport_w = 1440.0;
    host.last_viewport_h = 900.0;
    let topbar = Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(host.last_viewport_w, TOP_BAR_HEIGHT),
    };
    let traffic = TopBar::traffic_cluster_rect(topbar);
    let over = Point2D::new(
        traffic.origin.x + traffic.size.x / 2.0,
        traffic.origin.y + traffic.size.y / 2.0,
    );

    host.apply_cursor_move(over.x, over.y);

    assert!(!host.editor_state.editor_ui.topbar_traffic_hover);
}

#[test]
fn web_topbar_file_group_has_no_traffic_gap_and_sidebar_lives_on_rail() {
    let mut host = WidgetHost::new();
    host.last_viewport_w = 1440.0;
    host.last_viewport_h = 900.0;
    assert!(host.editor_state.editor_ui.sidebar_open);

    let topbar = host.top_bar_rect(1440.0);
    let bar = host.top_bar();
    let file = bar
        .button_rect(topbar, TopBarButton::ToggleFileMenu)
        .unwrap();
    assert!(file.origin.x < TopBar::traffic_cluster_rect(topbar).size.x);
    assert!(bar
        .button_rect(topbar, TopBarButton::ToggleSidebar)
        .is_none());

    let toolbar = op_editor_ui::widgets::Toolbar::for_editor(&host.editor_state);
    let sidebar = toolbar.sidebar_button_rect(
        op_editor_ui::widgets::host_canvas_geometry::toolbar_rect_for(
            &host.editor_state,
            1440.0,
            900.0,
        ),
    );
    let p = sidebar.origin + sidebar.size * 0.5;
    assert!(host.apply_press(p.x, p.y, 1440.0, 900.0));
    assert!(!host.editor_state.editor_ui.sidebar_open);
}

#[test]
fn web_topbar_preview_button_press_is_routed_and_leaves_no_half_state() {
    let mut host = WidgetHost::new();
    host.last_viewport_w = 1440.0;
    host.last_viewport_h = 900.0;
    assert!(!host.editor_state.editor_ui.preview.mode);
    // The canvas Preview (Play) button graduated out of the
    // experimental-features gate (2026-07) — it's a regular always-on
    // button now, no opt-in flag needed before probing for its hit target.

    let topbar_rect = host.top_bar_rect(host.last_viewport_w);
    let topbar = host.top_bar();
    let mut point = None;
    let mut x = topbar_rect.origin.x;
    while x < topbar_rect.origin.x + topbar_rect.size.x {
        let p = Point2D::new(x, TOP_BAR_HEIGHT / 2.0);
        if topbar.hit_test(topbar_rect, p) == Some(TopBarHit::TogglePreview) {
            point = Some(p);
            break;
        }
        x += 1.0;
    }
    let point = point.expect("preview button point");

    assert!(host.apply_press(point.x, point.y, 1440.0, 900.0));

    // Entering preview needs a live CanvasKit context: the session's text
    // measurement is the browser's own Canvas2D (`BrowserMeasure::new(op_ck)`),
    // which a headless test cannot supply — `OpCk` is a wasm-bindgen bridge to
    // a JS object. So this asserts the half of the contract that IS reachable
    // here: the button routes, the press is consumed, and a host that could not
    // build the session stays consistently in design mode rather than flipping
    // the flag with no runtime behind it. The native twin
    // (`preview_input::toggle_preview`) covers the state transition itself, and
    // ties the flag to a successful session the same way.
    assert!(
        !host.editor_state.editor_ui.preview.mode,
        "no renderer, so preview must not report itself active"
    );
    assert!(
        host.preview.is_none(),
        "and no session may exist behind that flag"
    );
}

/// The browser host has no deadline scheduler, so the dwell has to be
/// observable for `tooltip_pump` to know it owes a rAF repaint. Without
/// that the tooltip would appear only if the user moved the mouse again
/// after waiting.
#[test]
fn web_topbar_hover_reports_a_pending_tooltip_until_it_is_due() {
    const DWELL: u64 = op_editor_ui::widgets::top_bar_tooltip::TOOLTIP_DWELL_MS;
    let mut host = WidgetHost::new();
    host.last_viewport_w = 1440.0;
    host.last_viewport_h = 900.0;
    assert!(!host.top_bar_tooltip_pending());

    host.set_now_ms(1_000);
    let file = host
        .top_bar()
        .button_rect(host.top_bar_rect(1440.0), TopBarButton::ToggleFileMenu)
        .unwrap();
    let center = file.origin + file.size * 0.5;
    host.apply_cursor_move(center.x, center.y);
    assert_eq!(
        host.editor_state.editor_ui.topbar_button_hover,
        Some(TopBarButton::ToggleFileMenu)
    );
    assert_eq!(
        host.editor_state.editor_ui.topbar_hover_since_ms,
        Some(1_000)
    );
    assert!(host.top_bar_tooltip_pending());

    // Once due the existing coalescer owns the finite tooltip animation.
    host.set_now_ms(1_000 + DWELL);
    assert!(!host.top_bar_tooltip_pending());
}

#[test]
fn dwell_wake_survives_a_clock_advance_but_not_leaving_the_button_row() {
    let mut host = WidgetHost::new();
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.set_topbar_button_hover(Some(TopBarButton::TogglePreview), 1_000);
    let due = 1_000 + op_editor_ui::widgets::top_bar_tooltip::TOOLTIP_DWELL_MS;
    assert_eq!(host.top_bar_tooltip_wake_deadline_ms(), Some(due));
    host.set_now_ms(due + 5);
    assert_eq!(host.top_bar_tooltip_wake_deadline_ms(), Some(due));
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.set_topbar_button_hover(Some(TopBarButton::ToggleTheme), due + 5);
    assert_eq!(host.top_bar_tooltip_wake_deadline_ms(), Some(due + 5));
    host.editor_state_mut()
        .editor_ui
        .set_topbar_button_hover(None, due + 12);
    assert_eq!(host.top_bar_tooltip_wake_deadline_ms(), None);
}

#[derive(Default)]
struct CaptureBackend {
    ovals: Vec<Rect>,
}

impl RenderBackend for CaptureBackend {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {}
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn fill_oval(&mut self, rect: Rect, _: Color) {
        self.ovals.push(rect);
    }
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

#[test]
fn web_topbar_does_not_paint_traffic_dots() {
    let mut host = WidgetHost::new();
    let mut backend = CaptureBackend::default();

    host.paint_editor(&mut backend, 1440.0, 900.0);

    let traffic = TopBar::traffic_cluster_rect(host.top_bar_rect(1440.0));
    let traffic_size_marks = backend
        .ovals
        .iter()
        .filter(|r| {
            traffic.contains(r.origin + r.size * 0.5) && r.size.x >= 11.0 && r.size.y >= 11.0
        })
        .count();
    assert_eq!(traffic_size_marks, 0);
}
