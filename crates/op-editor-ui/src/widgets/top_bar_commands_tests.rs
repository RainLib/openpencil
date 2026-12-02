use super::test_capture_backend::CaptureBackend;
use super::top_bar_commands::{can_share_live, DESKTOP_BUTTONS};
use super::top_bar_tooltip::command_label;
use super::{editor_workspace::top_bar_rect, PaintCx, TopBar};
use crate::{Point2D, Rect};
use op_editor_core::{
    editor_ui_state::document_tabs::{DocumentTab, DocumentTabId, DocumentTabStrip},
    AccountState, AuthenticatedCollabSession, CollabAvailability, CollabConnectionPhase,
    CollabParticipantUi, CollabShareEndpoint, CollabUiAction, CollabUiRole, EditorState, EmbedHost,
    Locale, TopBarButton as B,
};

fn editable() -> EditorState {
    let mut state = EditorState::starter();
    let ui = &mut state.editor_ui;
    ui.home.hide();
    ui.locale = Locale::EnUs;
    ui.account_ui_available = true;
    ui.account = AccountState::SignedIn {
        display_name: "Reserved fixture".into(),
        username: "r284-fixture".into(),
    };
    ui.collab.set_availability(CollabAvailability::Ready);
    let id = DocumentTabId(1);
    ui.document_tabs = Some(DocumentTabStrip {
        active: id,
        tabs: vec![DocumentTab {
            id,
            title: "Reference.op".into(),
            edited: false,
        }],
    });
    op_editor_core::browser_layer::set_sidebar_capability(&mut state, true, false);
    state
}

#[test]
fn desktop_commands_keep_trailing_tools_clear_of_account_and_the_file_capsule() {
    let mut state = editable();
    for fullscreen in [false, true] {
        state.editor_ui.window_fullscreen = fullscreen;
        for width in [640.0, 820.0, 1280.0, 2000.0] {
            let top = top_bar_rect(width);
            let bar = TopBar::for_editor(&state);
            let bars = bar.workspace_bars(top);
            if cfg!(target_os = "macos") && !fullscreen && width == 1280.0 {
                assert_eq!(bars.identity, Rect::xywh(8.0, 7.0, 199.0, 38.0));
                assert!((bars.files.origin.x + bars.files.size.x * 0.5 - 640.0).abs() < 0.01);
                assert!((250.0..380.0).contains(&bars.files.size.x));
                assert_eq!((bars.files.origin.y, bars.files.size.y), (7.0, 38.0));
                assert_eq!(bars.commands, Rect::xywh(1083.0, 7.0, 189.0, 38.0));
            }
            assert!(bars.files.origin.x + bars.files.size.x + 8.0 <= bars.commands.origin.x);
            assert!(bar
                .button_rect(top, B::ActivateDocumentTab(DocumentTabId(1)))
                .is_some());
            let mut last_x = bars.commands.origin.x + bars.commands.size.x;
            for b in DESKTOP_BUTTONS {
                let rect = bar
                    .button_rect(top, b)
                    .unwrap_or_else(|| panic!("{width}: {b:?}"));
                assert!(rect.origin.x + rect.size.x <= last_x + 0.001);
                assert!(rect.origin.x >= bars.commands.origin.x);
                assert_eq!(
                    bar.button_rect_with_measure(top, b, |_, _| 999.0),
                    Some(rect),
                    "command anchors are shared even when the backend's metric differs"
                );
                let center = rect.origin + rect.size / 2.0;
                assert_eq!(
                    bar.hit_test(top, center)
                        .map(super::editor_state_ext::topbar_button_hover),
                    Some(b)
                );
                assert!(!bar.window_drag_at(top, center, |_, _| 0.0));
                last_x = rect.origin.x;
            }
            for hidden in [
                B::ToggleTheme,
                B::ToggleLocale,
                B::OpenAgentSettings,
                B::OpenExportMenu,
                B::ToggleFullscreen,
            ] {
                assert!(bar.button_rect(top, hidden).is_none(), "{hidden:?}");
            }
            for (b, trailing) in [
                (B::BrowserSidebar, 42.0),
                (B::TogglePreview, 70.0),
                (B::OpenAssetCenter, 98.0),
            ] {
                assert_eq!(
                    bar.button_rect(top, b),
                    Some(Rect::xywh(width - trailing, 12.0, 28.0, 28.0))
                );
            }
            assert_eq!(
                super::touch_overlay_geometry::account_anchor(&state, width),
                bar.account_button_rect(top)
            );
            assert_eq!(
                super::touch_overlay_geometry::collaboration_anchor(&state, width),
                bar.collaboration_chip_rect_estimated(top)
            );
        }
    }
}

#[test]
fn desktop_commands_share_matches_document_authority_runtime_and_owner_capabilities() {
    let mut state = editable();
    assert!(can_share_live(&state));
    state.editor_ui.collab.pending_action = Some(CollabUiAction::Start);
    assert!(!can_share_live(&state));
    state.editor_ui.collab.pending_action = None;
    let bundle = editable().into_bundled_library();
    assert!(!can_share_live(&bundle));
    assert!(TopBar::for_editor(&bundle)
        .button_rect(top_bar_rect(1280.0), B::OpenCollaboration)
        .is_none());
    state
        .editor_ui
        .collab
        .set_availability(CollabAvailability::SignInRequired);
    assert!(!can_share_live(&state));
    state
        .editor_ui
        .collab
        .set_availability(CollabAvailability::Ready);
    state.editor_ui.account = AccountState::Anonymous;
    assert!(!can_share_live(&state));
    state.editor_ui.account = editable().editor_ui.account;
    state.editor_ui.embed = EmbedHost::VsCode;
    assert!(!can_share_live(&state));
    state.editor_ui.embed = EmbedHost::None;

    for (phase, role, endpoint, share) in [
        (
            CollabConnectionPhase::Active,
            CollabUiRole::Owner,
            true,
            true,
        ),
        (
            CollabConnectionPhase::Active,
            CollabUiRole::Owner,
            false,
            false,
        ),
        (
            CollabConnectionPhase::Active,
            CollabUiRole::Editor,
            true,
            false,
        ),
        (
            CollabConnectionPhase::Active,
            CollabUiRole::Viewer,
            true,
            false,
        ),
        (
            CollabConnectionPhase::Ended,
            CollabUiRole::Owner,
            true,
            false,
        ),
    ] {
        state.editor_ui.collab.set_authenticated_session(
            phase,
            AuthenticatedCollabSession {
                session_name: "Fixture".into(),
                role,
                share_endpoint: endpoint
                    .then(|| CollabShareEndpoint::new("fixture.test:43120").unwrap()),
            },
            vec![],
        );
        assert_eq!(
            can_share_live(&state),
            share,
            "{phase:?}, {role:?}, {endpoint}"
        );
        let bar = TopBar::for_editor(&state);
        assert_eq!(bar.desktop_share_label.is_some(), share);
        assert!(bar
            .button_rect(top_bar_rect(1280.0), B::OpenCollaboration)
            .is_some());
    }
}

#[test]
fn desktop_commands_paint_authorized_share_and_real_identity_without_plan_chrome() {
    let state = editable();
    let bar = TopBar::for_editor(&state);
    let paint = |bar: &TopBar, w| {
        let mut backend = CaptureBackend::default();
        bar.paint_chrome(
            &mut PaintCx {
                backend: &mut backend,
            },
            top_bar_rect(w),
        );
        backend
    };
    let wide = paint(&bar, 1280.0);
    assert!(wide.texts.iter().any(|(label, _)| label == "R"));
    let share = bar.collaboration_chip_rect_estimated(top_bar_rect(1280.0));
    assert!(wide
        .texts
        .iter()
        .any(|(label, p)| label == "Share" && share.contains(*p)));
    assert!(wide.texts.iter().all(|(label, _)| label != "Free"));
    assert_eq!(
        command_label(&state.editor_ui, &bar, B::OpenCollaboration),
        "Share live session"
    );
    let narrow = paint(&bar, 320.0);
    assert!(narrow.texts.iter().all(|(label, _)| label != "Share"));
    let share = bar.collaboration_chip_rect_estimated(top_bar_rect(320.0));
    let origin = share.origin + (share.size - Point2D::splat(14.0)) * 0.5;
    assert!(narrow.svg_strokes.iter().any(|(path, p, size, _, _)| {
        super::icons::Icon::Share.paths().contains(&path.as_str()) && *p == origin && *size == 14.0
    }));
    let review = state.into_bundled_library();
    assert!(paint(&TopBar::for_editor(&review), 1280.0)
        .texts
        .iter()
        .all(|(label, _)| label != "Share" && label != "Free"));
}

#[test]
fn collapsed_account_projects_only_current_peers_and_keeps_the_chevron() {
    let mut state = editable();
    let set_roster = |state: &mut EditorState, n: usize| {
        let people = (0..=n)
            .map(|i| {
                CollabParticipantUi::new(
                    format!("client-{i}"),
                    char::from(b'A' + i as u8).to_string(),
                    0x3B82F6FF,
                    CollabUiRole::Owner,
                    i == 0,
                )
            })
            .collect();
        state.editor_ui.collab.set_authenticated_session(
            CollabConnectionPhase::Active,
            AuthenticatedCollabSession {
                session_name: "Local fixture".into(),
                role: CollabUiRole::Owner,
                share_endpoint: None,
            },
            people,
        );
    };
    let capture = |bar: &TopBar, w| {
        let mut backend = CaptureBackend::default();
        bar.paint_chrome(
            &mut PaintCx {
                backend: &mut backend,
            },
            top_bar_rect(w),
        );
        backend
    };
    set_roster(&mut state, 0);
    let bar = TopBar::for_editor(&state);
    assert!(bar.collab.avatars.is_empty());
    assert!(capture(&bar, 640.0)
        .texts
        .iter()
        .any(|(text, _)| text == "R"));

    set_roster(&mut state, 5);
    let bar = TopBar::for_editor(&state);
    assert_eq!(bar.collab.avatars.len(), 3);
    assert_eq!(bar.collab.participant_overflow, 2);
    assert!(bar.collab.avatars.iter().all(|peer| !peer.is_self));
    let rect = bar.account_button_rect(top_bar_rect(640.0));
    let trace = capture(&bar, 640.0);
    for label in ["B", "C", "D", "+2"] {
        assert!(
            trace
                .texts
                .iter()
                .any(|(text, p)| text == label && rect.contains(*p)),
            "{label}"
        );
    }
    assert!(trace.svg_strokes.iter().any(|(path, p, _, _, _)| {
        rect.contains(*p)
            && super::icons::Icon::ChevronDown
                .paths()
                .contains(&path.as_str())
    }));
    assert!(trace
        .texts
        .iter()
        .all(|(text, _)| text != "A" && text != "R"));
    let narrow = capture(&bar, 320.0);
    let rect = bar.account_button_rect(top_bar_rect(320.0));
    assert!(narrow
        .texts
        .iter()
        .any(|(text, p)| text == "B" && rect.contains(*p)));

    state
        .editor_ui
        .collab
        .set_phase(CollabConnectionPhase::Idle);
    state.editor_ui.account = AccountState::Anonymous;
    state.editor_ui.account_ui_available = false;
    let bar = TopBar::for_editor(&state);
    assert!(bar.collab.avatars.is_empty());
    let rect = bar.account_button_rect(top_bar_rect(640.0));
    let trace = capture(&bar, 640.0);
    assert!(trace.svg_strokes.iter().any(|(path, p, _, _, _)| {
        rect.contains(*p) && super::icons::Icon::User.paths().contains(&path.as_str())
    }));
}
