use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::widgets::touch_overlay_geometry::{account_anchor, account_menu_rect};
#[cfg(not(target_arch = "wasm32"))]
use op_editor_core::CollabAvailability;

#[test]
fn legacy_account_menu_still_requires_a_profile() {
    let mut ui = EditorUiState::default();
    assert!(AccountMenu::for_editor_ui(&ui).is_none());
    ui.account = AccountState::signed_in_profile("Test profile".into(), None);
    let menu = AccountMenu::for_editor_ui(&ui).unwrap();
    assert_eq!(
        menu.rows().collect::<Vec<_>>(),
        [Row::Settings, Row::SignOut]
    );
    let bounds = menu.rect_at(Rect::ZERO);
    let (_, settings) = menu.placed_rows(bounds).next().unwrap();
    assert_eq!(
        menu.hit_test(bounds, settings.origin + settings.size / 2.0),
        Some(Row::Settings)
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn desktop_dropdown_gates_account_actions_and_keeps_utility_rows_reachable() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    for (auth, signed_in, collaborative) in [
        (false, false, false),
        (false, true, false), // Stale profile without the auth capability.
        (true, false, true),
        (true, true, true),
    ] {
        let ui = &mut state.editor_ui;
        ui.account_ui_available = auth;
        ui.account = if signed_in {
            AccountState::signed_in_profile("Test profile".into(), Some("test-profile".into()))
        } else {
            AccountState::Anonymous
        };
        ui.collab.set_availability(if collaborative {
            CollabAvailability::Ready
        } else {
            CollabAvailability::Unavailable
        });
        let menu = AccountMenu::for_editor(&state).unwrap();
        let rows: Vec<_> = menu.rows().collect();
        for (row, visible) in [
            (Row::SignIn, auth && !signed_in),
            (Row::Account, auth && signed_in),
            (Row::SignOut, auth && signed_in),
            (Row::Settings, true),
            (Row::Fonts, true),
            (Row::Theme, true),
            (Row::Language, true),
            (Row::Export, true),
            (Row::Collaboration, collaborative),
            (Row::McpToken, false),
        ] {
            assert_eq!(rows.contains(&row), visible, "{row:?}");
        }
        for width in [180.0, 320.0, 640.0, 1280.0] {
            let panel = account_menu_rect(&state, &menu, width);
            let anchor = account_anchor(&state, width);
            assert_eq!(panel.origin.y, anchor.origin.y + anchor.size.y + 6.0);
            assert!(panel.origin.x >= 8.0 && panel.origin.x + panel.size.x <= width - 8.0);
            assert!(panel.origin.y + panel.size.y < 400.0);
            for (row, rect) in menu.placed_rows(panel) {
                assert_eq!(menu.row_at(panel, rect.origin + rect.size / 2.0), Some(row));
            }
        }
    }
}
