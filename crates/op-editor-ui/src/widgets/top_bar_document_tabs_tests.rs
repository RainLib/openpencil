use super::editor_state_ext::topbar_button_hover;
use super::test_capture_backend::CaptureBackend;
use super::top_bar::{TopBar, TopBarHit};
use super::top_bar_document_tabs::caption;
use super::top_bar_geometry::estimated_text_width;
use super::top_bar_title::FILE_LABEL_SIZE;
use super::top_bar_tooltip::ALL_TOP_BAR_BUTTONS;
use super::{editor_workspace::top_bar_rect, icons::Icon, PaintCx};
use crate::{Color, Point2D, Rect};
use op_editor_core::editor_ui_state::document_tabs::{
    DocumentTab, DocumentTabId, DocumentTabStrip,
};
use op_editor_core::{EditorUiState, EmbedHost, TopBarButton as B};

const ACTIVE: DocumentTabId = DocumentTabId(u32::MAX);
const CJK_NAME: &str = "品牌设计系统第三期视觉规范设计稿及交互标注.op";

fn bar_with_tabs(names: &[&str]) -> TopBar {
    let mut bar = TopBar::new("not-a-tab.op");
    bar.document_tabs = Some(DocumentTabStrip {
        active: ACTIVE,
        tabs: names
            .iter()
            .enumerate()
            .map(|(i, &title)| DocumentTab {
                id: if i == 0 {
                    ACTIVE
                } else {
                    DocumentTabId((i * 37) as u32)
                },
                title: title.into(),
                edited: i == 0,
            })
            .collect(),
    });
    // Include the optional command buttons and a long branch to exercise
    // the smallest available file capsule at these viewport sizes.
    bar.browser_available = true;
    bar.browser_enabled = true;
    bar.collab.visible = true;
    bar.account_button_visible = true;
    bar.git_branch = Some("users/long-synthetic-branch-name".into());
    bar
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

#[test]
fn real_document_tabs_share_non_colliding_bounds_with_all_existing_chrome() {
    let names = [
        CJK_NAME,
        "roadmap.op",
        "long-long-prototype.op",
        "first draft.op",
        "roadmap.op",
    ];
    for width in [760.0, 820.0, 1280.0] {
        let top = top_bar_rect(width);
        let bar = bar_with_tabs(&names);
        let panels = bar.workspace_bars(top);
        let documents = bar.document_tabs_layout(top).unwrap();
        assert!(
            panels.identity.size.x > 0.0
                && panels.files.size.x > 0.0
                && panels.commands.size.x > 0.0
        );
        assert!(documents.tabs.len() >= 2, "{width}");
        assert_eq!(documents.tabs[0].document.id, ACTIVE);
        assert!(documents.tabs[0].active);
        assert!(bar.button_rect(top, B::FileTitle).is_none());
        let tab_buttons = documents.tabs.iter().flat_map(|tab| {
            [
                B::ActivateDocumentTab(tab.document.id),
                B::CloseDocumentTab(tab.document.id),
            ]
        });
        let controls: Vec<_> = ALL_TOP_BAR_BUTTONS
            .into_iter()
            .chain(tab_buttons)
            .filter_map(|button| bar.button_rect(top, button).map(|rect| (button, rect)))
            .collect();
        for wanted in [
            B::Home,
            B::NewFile,
            B::OpenImportMenu,
            B::ToggleGitPanel,
            B::ToggleFileMenu,
            B::TogglePreview,
        ] {
            assert!(
                controls.iter().any(|(button, _)| *button == wanted),
                "{width} {wanted:?}"
            );
        }
        for (i, &(button, rect)) in controls.iter().enumerate() {
            assert_eq!(
                bar.hit_test(top, center(rect)).map(topbar_button_hover),
                Some(button),
                "{width} {button:?}"
            );
            assert!(!bar.window_drag_at(top, center(rect), estimated_text_width));
            for &(other, bounds) in &controls[i + 1..] {
                let end = (rect.origin.x + rect.size.x).min(bounds.origin.x + bounds.size.x);
                let start = rect.origin.x.max(bounds.origin.x);
                assert!(
                    end <= start + 0.001,
                    "{width}: {button:?} intersects {other:?}"
                );
            }
        }
        for tab in documents.tabs {
            for rect in [tab.activate, tab.close] {
                assert!(documents.viewport.contains(rect.origin));
                assert!(documents.viewport.contains(rect.origin + rect.size));
            }
        }
    }
}

#[test]
fn continuous_scroll_clips_partial_tabs_and_keeps_home_and_new_fixed() {
    let mut bar = bar_with_tabs(&["same.op"; 17]);
    for width in [640.0, 820.0, 1280.0] {
        bar.document_tab_scroll_x = 0.0;
        let top = top_bar_rect(width);
        let initial = bar.document_tabs_layout(top).unwrap();
        let p = center(initial.viewport);
        let (new, home, initial_x) = (
            initial.new_file,
            bar.button_rect(top, B::Home),
            initial.tabs[0].bounds.origin.x,
        );
        assert!(new.is_some());
        assert_eq!(initial.tabs.len(), 17);
        assert_eq!(bar.scroll_document_tabs(top, p, -20.0), Some(0.0));
        assert_eq!(bar.scroll_document_tabs(top, p, 35.5), Some(35.5));
        bar.document_tab_scroll_x = 35.5;
        let scrolled = bar.document_tabs_layout(top).unwrap();
        assert_eq!(scrolled.tabs[0].bounds.origin.x, initial_x - 35.5);
        assert_eq!(
            scrolled.tabs[0].activate.origin.x,
            scrolled.viewport.origin.x
        );
        assert!(scrolled.tabs[0].activate.size.x < 96.0 - 24.0);
        assert_eq!(scrolled.new_file, new);
        assert_eq!(bar.button_rect(top, B::Home), home);
        assert_eq!(
            bar.scroll_document_tabs(top, center(new.unwrap()), 12.0),
            None
        );

        let end = bar.scroll_document_tabs(top, p, 99_999.0).unwrap();
        bar.document_tab_scroll_x = end;
        assert_eq!(bar.scroll_document_tabs(top, p, 5.0), Some(end));
        let last = bar.document_tabs_layout(top).unwrap().tabs[16].document.id;
        assert!(bar
            .button_rect(top, B::ActivateDocumentTab(ACTIVE))
            .is_none());
        let close = bar.button_rect(top, B::CloseDocumentTab(last)).unwrap();
        assert_eq!(
            bar.hit_test(top, center(close)),
            Some(TopBarHit::CloseDocumentTab(last))
        );
        assert_eq!(bar.document_tab_scroll_target(top, ACTIVE), Some(0.0));
    }
}

#[test]
fn tab_drag_uses_edges_and_midpoints_and_never_invents_an_identity() {
    let top = top_bar_rect(1280.0);
    let bar = bar_with_tabs(&["first.op", "middle.op", "last.op"]);
    let layout = bar.document_tabs_layout(top).unwrap();
    let ids: Vec<_> = layout.tabs.iter().map(|tab| tab.document.id).collect();
    let p = center(layout.tabs[1].activate);
    let mut drag = bar.begin_document_tab_drag(top, ids[1], p.x).unwrap();
    assert!(drag.matches(ids.iter().copied()));
    assert!(!drag.matches(ids.iter().rev().copied()));
    assert!(drag.update(p.x + 3.5, 0.0).is_none());
    let left = drag.update(p.x - 200.0, 0.0).unwrap();
    assert_eq!(left.id, ids[1]);
    assert_eq!(left.target_index, 0);
    assert_eq!(
        left.delta_x,
        layout.tabs[0].bounds.origin.x - layout.tabs[1].bounds.origin.x
    );
    assert_eq!(drag.update(p.x + 200.0, 0.0).unwrap().target_index, 2);
}

#[test]
fn actual_titles_close_icons_and_dirty_marker_are_painted_in_their_slots() {
    for width in [760.0, 1280.0] {
        let top = top_bar_rect(width);
        let mut bar = bar_with_tabs(&[CJK_NAME, "roadmap.op", "additional.op"]);
        bar.hover = Some(B::ActivateDocumentTab(DocumentTabId(37)));
        let layout = bar.document_tabs_layout(top).unwrap();
        let mut trace = CaptureBackend::default();
        bar.paint_chrome(
            &mut PaintCx {
                backend: &mut trace,
            },
            top,
        );
        assert!(!trace.texts.iter().any(|(text, _)| text == "not-a-tab.op"));
        for tab in layout
            .tabs
            .into_iter()
            .filter(|tab| tab.title.origin.x < layout.viewport.origin.x + layout.viewport.size.x)
        {
            let (name, _) = trace
                .texts
                .iter()
                .find(|(_, origin)| tab.title.contains(*origin))
                .unwrap();
            assert!(!name.is_empty(), "{width}: {:?}", tab.document);
            assert!(tab.document.title.starts_with(name.chars().next().unwrap()));
            let close = trace.svg_strokes.iter().any(|(path, p, ..)| {
                Icon::Close.paths().contains(&path.as_str()) && tab.close_icon_bounds.contains(*p)
            });
            assert_eq!(close, tab.document.id == DocumentTabId(37));
            assert_eq!(
                trace
                    .round_fills
                    .contains(&(tab.bounds, 14.0, Color::rgb_u8(42, 42, 46))),
                tab.active
            );
        }
        assert_eq!(
            trace
                .round_fills
                .iter()
                .filter(|(rect, r, color)| {
                    *r == 2.0 && rect.size == Point2D::splat(4.0) && *color == bar.theme.primary
                })
                .count(),
            1
        );
    }
    let measure = |text: &str| estimated_text_width(text, FILE_LABEL_SIZE);
    assert!(caption(CJK_NAME, 96.0, measure).ends_with(".op"));
    assert!(caption(CJK_NAME, 27.0, measure).starts_with('品'));
}

#[test]
fn single_file_and_embedded_hosts_keep_their_previous_chrome() {
    let top = top_bar_rect(820.0);
    let mut ui = EditorUiState::default();
    assert!(ui.document_tabs.is_none());
    let standalone = TopBar::for_editor_ui(&ui);
    assert!(standalone.document_tabs_layout(top).is_none());
    assert!(standalone.button_rect(top, B::FileTitle).is_some());
    ui.document_tabs = bar_with_tabs(&["active.op", "another.op"]).document_tabs;
    ui.document_tab_scroll_x = 30.0;
    ui.clear_document_derived();
    assert!(ui.document_tabs.is_some());
    assert_eq!(ui.document_tab_scroll_x, 30.0);
    ui.embed = EmbedHost::VsCode;
    let embedded = TopBar::for_editor_ui(&ui);
    assert!(embedded.document_tabs_layout(top).is_none());
    assert!(embedded.button_rect(top, B::NewFile).is_none());
    ui.embed = EmbedHost::None;
    ui.touch = true;
    assert!(TopBar::for_editor_ui(&ui)
        .document_tabs_layout(top)
        .is_none());
}
