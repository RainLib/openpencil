use super::editor_state_ext::topbar_button_hover;
use super::test_capture_backend::CaptureBackend;
use super::top_bar::{DocumentTabOverflow, TopBar, TopBarHit};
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
        assert_eq!(documents.overflow.is_some(), width < 1280.0);
        let tab_buttons = documents.tabs.iter().flat_map(|tab| {
            [
                B::ActivateDocumentTab(tab.document.id),
                B::CloseDocumentTab(tab.document.id),
            ]
        });
        let controls: Vec<_> = ALL_TOP_BAR_BUTTONS
            .into_iter()
            .chain(tab_buttons)
            .chain([B::MoreDocumentTabs])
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
            assert!(panels.files.contains(tab.bounds.origin));
            assert!(panels.files.contains(tab.bounds.origin + tab.bounds.size));
        }
    }
}

#[test]
fn overflow_pages_keep_active_visible_and_reveal_every_real_id() {
    let mut bar = bar_with_tabs(&["same.op"; 17]);
    for width in [760.0, 820.0, 1280.0] {
        let top = top_bar_rect(width);
        // Also exercise a stale view offset left by a closed document.
        bar.document_tab_page_start = Some(DocumentTabId(74_384));
        let expected_overflow = bar.button_rect(top, B::MoreDocumentTabs).unwrap();
        let mut visited = std::collections::HashSet::new();
        for _ in 0..17 {
            let documents = bar.document_tabs_layout(top).unwrap();
            assert_eq!(documents.tabs.iter().filter(|tab| tab.active).count(), 1);
            visited.extend(documents.tabs.iter().map(|tab| tab.document.id));
            let Some((rect, DocumentTabOverflow::PageFrom(next))) = documents.overflow else {
                panic!("{width} should browse without replacing the active tab");
            };
            assert_eq!(rect, expected_overflow);
            assert_eq!(
                bar.hit_test(top, center(rect)),
                Some(TopBarHit::MoreDocumentTabs(DocumentTabOverflow::PageFrom(
                    next
                )))
            );
            bar.document_tab_page_start = Some(next);
        }
        assert_eq!(visited.len(), 17, "{width}");
    }
}

#[test]
fn very_narrow_window_keeps_active_new_and_the_overflow_route() {
    let top = top_bar_rect(640.0);
    let bar = bar_with_tabs(&[CJK_NAME, "another.op", "third.op"]);
    let docs = bar.document_tabs_layout(top).unwrap();
    assert_eq!(docs.tabs.len(), 1);
    assert_eq!(docs.tabs[0].document.id, ACTIVE);
    assert_eq!(
        docs.overflow.unwrap().1,
        DocumentTabOverflow::Activate(DocumentTabId(37))
    );
    assert!(docs.new_file.is_some());
    assert!(bar.button_rect(top, B::OpenImportMenu).is_some());
    assert!(bar.button_rect(top, B::ToggleFileMenu).is_some());
}

#[test]
fn actual_titles_close_icons_and_dirty_marker_are_painted_in_their_slots() {
    for width in [760.0, 1280.0] {
        let top = top_bar_rect(width);
        let bar = bar_with_tabs(&[CJK_NAME, "roadmap.op", "additional.op"]);
        let layout = bar.document_tabs_layout(top).unwrap();
        let mut trace = CaptureBackend::default();
        bar.paint_chrome(
            &mut PaintCx {
                backend: &mut trace,
            },
            top,
        );
        assert!(!trace.texts.iter().any(|(text, _)| text == "not-a-tab.op"));
        for tab in layout.tabs {
            let (name, _) = trace
                .texts
                .iter()
                .find(|(_, origin)| tab.title.contains(*origin))
                .unwrap();
            assert!(!name.is_empty(), "{width}: {:?}", tab.document);
            assert!(tab.document.title.starts_with(name.chars().next().unwrap()));
            assert!(trace.svg_strokes.iter().any(|(path, p, ..)| {
                Icon::Close.paths().contains(&path.as_str()) && tab.close.contains(*p)
            }));
            assert_eq!(
                trace
                    .round_fills
                    .contains(&(tab.bounds, 7.0, Color::rgb_u8(42, 42, 46))),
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
    assert!(standalone.button_rect(top, B::MoreDocumentTabs).is_none());
    ui.document_tabs = bar_with_tabs(&["active.op", "another.op"]).document_tabs;
    ui.document_tab_page_start = Some(ACTIVE);
    ui.clear_document_derived();
    assert!(ui.document_tabs.is_some());
    assert_eq!(ui.document_tab_page_start, None);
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
