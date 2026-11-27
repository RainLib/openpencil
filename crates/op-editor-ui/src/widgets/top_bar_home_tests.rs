//! Workspace/file group geometry and the real Studio and Import targets.

use super::top_bar::*;
use crate::Point2D;

#[test]
fn file_group_keeps_studio_and_import_separate_in_both_host_chromes() {
    let rect = super::editor_workspace::top_bar_rect(820.0);
    for native in [false, true] {
        let bar = TopBar::new("Untitled").with_traffic_controls(native);
        let file = bar.file_menu_rect_for(rect);
        let home = bar.home_button_rect(rect);
        let import = bar.import_button_rect(rect);
        let buttons = [
            (file, TopBarHit::ToggleFileMenu),
            (home, TopBarHit::Home),
            (import, TopBarHit::OpenImportMenu),
        ];
        assert_eq!(file.origin.x, PAD + bar.left_inset());
        for (r, hit) in buttons {
            assert_eq!(r.origin.y, 12.0);
            assert_eq!(bar.hit_test(rect, r.origin + r.size * 0.5), Some(hit));
        }
        assert_eq!(file.origin.x + file.size.x + ACTION_GAP, home.origin.x);
        assert_eq!(home.origin.x + home.size.x + ACTION_GAP, import.origin.x);
        assert_eq!(
            bar.hit_test(rect, Point2D::new(home.origin.x - 2.0, 26.0)),
            None
        );
    }
}
