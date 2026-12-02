//! R161 action replay through the real native press and AccessKit routes.

use super::WidgetHostNative;
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::{
    document_tabs::{DocumentTab, DocumentTabId, DocumentTabPresentation, DocumentTabStrip},
    editor_chrome_motion::ChromeControl,
    FileAction,
};
use op_editor_core::TopBarButton as B;
use op_editor_ui::widgets::{editor_workspace::top_bar_rect, TopBar};
use op_editor_ui::workspace_accessibility::{self as ax, TOP_BAR_NEW_FILE_ID};

const H: f32 = 900.0;
const A: DocumentTabId = DocumentTabId(101);
const B_ID: DocumentTabId = DocumentTabId(u32::MAX);
const CJK: &str = "设计系统、交互控件与状态列表.op";

fn host() -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.home.hide();
    ui.locale = op_editor_core::Locale::EnUs;
    ui.document_tabs = Some(DocumentTabStrip {
        active: A,
        tabs: vec![
            DocumentTab {
                id: A,
                title: CJK.into(),
                edited: true,
            },
            DocumentTab {
                id: B_ID,
                title: CJK.into(),
                edited: false,
            },
        ],
    });
    host
}

fn press(host: &mut WidgetHostNative, button: B, width: f32) {
    let top = top_bar_rect(width);
    let bar = TopBar::for_editor(host.editor_state());
    if let Some(offset) = bar.document_tab_button_scroll_target(top, button) {
        host.editor_state_mut().editor_ui.document_tab_scroll_x = offset;
    }
    let bar = TopBar::for_editor(host.editor_state());
    let rect = bar
        .button_rect(top, button)
        .unwrap_or_else(|| panic!("{button:?} is not visible at {width}"));
    let p = rect.origin + rect.size * 0.5;
    assert!(!host.workspace_titlebar_drag_at(top, p));
    assert!(host.apply_press(p.x, p.y, width, H));
    host.apply_release();
}

fn take(host: &mut WidgetHostNative) -> Option<FileAction> {
    host.editor_state_mut().editor_ui.pending_file_action.take()
}

fn node(tree: &TreeUpdate, button: B) -> (NodeId, &Node) {
    let (id, node) = tree
        .nodes
        .iter()
        .find(|(id, _)| ax::control_for_id(id.0) == Some(ChromeControl::TopBar(button)))
        .expect("published AX node for visible control");
    (*id, node)
}

#[test]
fn document_tabs_physical_press_queues_activate_close_and_real_new() {
    for width in [760.0, 820.0, 1280.0] {
        let mut host = host();
        press(&mut host, B::ActivateDocumentTab(B_ID), width);
        assert_eq!(take(&mut host), Some(FileAction::ActivateDocumentTab(B_ID)));
        press(&mut host, B::CloseDocumentTab(B_ID), width);
        assert_eq!(take(&mut host), Some(FileAction::CloseDocumentTab(B_ID)));
        press(&mut host, B::CloseDocumentTab(A), width);
        assert_eq!(take(&mut host), Some(FileAction::CloseDocumentTab(A)));
        press(&mut host, B::NewFile, width);
        assert_eq!(take(&mut host), Some(FileAction::New));
        assert_eq!(
            host.editor_state()
                .editor_ui
                .document_tabs
                .as_ref()
                .unwrap()
                .active,
            A
        );
    }
}

#[test]
fn document_tabs_a11y_uses_real_ids_full_titles_and_distinct_close_targets() {
    let mut host = host();
    let tree = host.accessibility_tree_update(1280.0, H);
    let (active_id, active) = node(&tree, B::ActivateDocumentTab(A));
    let (inactive_id, inactive) = node(&tree, B::ActivateDocumentTab(B_ID));
    let (close_id, close) = node(&tree, B::CloseDocumentTab(B_ID));
    assert_eq!(active.role(), Role::Tab);
    assert_eq!(active.label(), Some(CJK));
    assert_eq!(active.is_selected(), Some(true));
    assert!(active.description().is_some_and(|d| d.contains("Edited")));
    assert_eq!(inactive.role(), Role::Tab);
    assert_eq!(inactive.label(), Some(CJK));
    assert_eq!(inactive.is_selected(), Some(false));
    assert_eq!(close.role(), Role::Button);
    assert_eq!(close.label(), Some(format!("Close {CJK}").as_str()));
    assert!(inactive.supports_action(Action::Click) && close.supports_action(Action::Click));
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.role() == Role::TabList && n.children().contains(&active_id)));
    let top = top_bar_rect(1280.0);
    let bar = TopBar::for_editor(host.editor_state());
    let rect = bar.button_rect(top, B::CloseDocumentTab(B_ID)).unwrap();
    let bounds = close.bounds().unwrap();
    assert_eq!(
        (bounds.x0, bounds.y0),
        (f64::from(rect.origin.x), f64::from(rect.origin.y))
    );
    assert_eq!(
        (bounds.x1, bounds.y1),
        (
            f64::from(rect.origin.x) + f64::from(rect.size.x),
            f64::from(rect.origin.y) + f64::from(rect.size.y)
        )
    );

    assert!(host.apply_a11y_action(inactive_id.0, true));
    assert_eq!(take(&mut host), None);
    assert_eq!(host.accessibility_tree_update(1280.0, H).focus, inactive_id);
    assert!(host.apply_a11y_action(inactive_id.0, false));
    assert_eq!(take(&mut host), Some(FileAction::ActivateDocumentTab(B_ID)));
    assert!(host.apply_a11y_action(close_id.0, false));
    assert_eq!(take(&mut host), Some(FileAction::CloseDocumentTab(B_ID)));
    assert!(host.apply_a11y_action(TOP_BAR_NEW_FILE_ID, false));
    assert_eq!(take(&mut host), Some(FileAction::New));

    let strip = host
        .editor_state_mut()
        .editor_ui
        .document_tabs
        .as_mut()
        .unwrap();
    strip.active = B_ID;
    strip.tabs.swap(0, 1);
    let tree = host.accessibility_tree_update(1280.0, H);
    let (same_inactive_id, now_active) = node(&tree, B::ActivateDocumentTab(B_ID));
    assert_eq!(same_inactive_id, inactive_id);
    assert_eq!(now_active.is_selected(), Some(true));

    let strip = host
        .editor_state_mut()
        .editor_ui
        .document_tabs
        .as_mut()
        .unwrap();
    strip.active = A;
    strip.tabs.retain(|tab| tab.id != B_ID);
    assert!(!host.apply_a11y_action(close_id.0, false));
    assert_eq!(take(&mut host), None);
}

#[test]
fn document_tabs_a11y_focus_reveals_an_offscreen_tab_without_switching() {
    let mut host = host();
    let w = 640.0;
    let far = DocumentTabId(42);
    host.editor_state_mut()
        .editor_ui
        .document_tabs
        .as_mut()
        .unwrap()
        .tabs
        .push(DocumentTab {
            id: far,
            title: "Far draft.op".into(),
            edited: false,
        });
    let tree = host.accessibility_tree_update(w, H);
    let (id, hidden) = node(&tree, B::ActivateDocumentTab(far));
    let bounds = hidden.bounds().unwrap();
    assert_eq!(bounds.x0, bounds.x1);
    assert_eq!(hidden.is_selected(), Some(false));
    assert!(host.apply_a11y_action(id.0, true));
    assert_eq!(take(&mut host), None);
    assert!(host.editor_state().editor_ui.document_tab_scroll_x > 100.0);
    let tree = host.accessibility_tree_update(w, H);
    let bounds = node(&tree, B::ActivateDocumentTab(far)).1.bounds().unwrap();
    assert!(bounds.x1 > bounds.x0);
    assert_eq!(tree.focus, id);
    assert!(host.apply_a11y_action(id.0, false));
    assert_eq!(take(&mut host), Some(FileAction::ActivateDocumentTab(far)));
}

#[test]
fn document_tabs_a11y_uses_presented_bounds_without_changing_action_identity() {
    let mut host = host();
    let w = 1280.0;
    let original = host.accessibility_tree_update(w, H);
    let (a, original_a) = node(&original, B::ActivateDocumentTab(A));
    let (b, original_b) = node(&original, B::ActivateDocumentTab(B_ID));
    let a_left = original_a.bounds().unwrap().x0;
    let b_left = original_b.bounds().unwrap().x0;
    let span = (b_left - a_left) as f32;
    host.editor_state_mut().editor_ui.document_tab_presentation = Some(DocumentTabPresentation {
        floating: A,
        pointer_held: false,
        offsets: vec![(A, span), (B_ID, -span)],
    });
    let moving = host.accessibility_tree_update(w, H);
    let (moving_a, moved_a) = node(&moving, B::ActivateDocumentTab(A));
    let (moving_b, moved_b) = node(&moving, B::ActivateDocumentTab(B_ID));
    assert_eq!((moving_a, moving_b), (a, b));
    assert_eq!(moved_a.bounds().unwrap().x0, b_left);
    assert_eq!(moved_b.bounds().unwrap().x0, a_left);

    let (close_id, close) = node(&moving, B::CloseDocumentTab(A));
    let list = moving
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::TabList)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert_eq!(list.x0, a_left);
    assert_eq!(list.x1, close.bounds().unwrap().x1);
    assert!(host.apply_a11y_action(close_id.0, false));
    assert_eq!(take(&mut host), Some(FileAction::CloseDocumentTab(A)));
}

#[test]
fn document_tabs_can_return_from_dashboard_on_the_first_physical_click() {
    let mut host = host();
    press(&mut host, B::Home, 820.0);
    assert!(host.editor_state().editor_ui.home.dashboard.interactive());
    press(&mut host, B::ActivateDocumentTab(B_ID), 820.0);
    assert!(!host.editor_state().editor_ui.home.dashboard.interactive());
    assert_eq!(take(&mut host), Some(FileAction::ActivateDocumentTab(B_ID)));
}
