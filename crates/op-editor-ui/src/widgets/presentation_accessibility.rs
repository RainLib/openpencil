//! Expose only live Play controls when the presentation owns the viewport.

use accesskit::{Action, Node, Role, TreeUpdate};
use op_editor_core::{
    editor_ui_state::groups::PreviewState, preview_slideshow::SlideshowToolbarButton as Button,
};

use super::PresentationShell;
use crate::accessibility::{assemble_tree_update, PlacedWidget};
use crate::widgets::{LayoutBox, LayoutCx, PaintCx, Widget, WidgetId, ROOT_WIDGET_ID};
use crate::Rect;

const BUTTONS: [Button; 6] = [
    Button::Exit,
    Button::Fullscreen,
    Button::Zoom,
    Button::Previous,
    Button::Next,
    Button::Replay,
];
const FIRST_ID: u64 = 42_200;

pub fn button_for_id(target: u64) -> Option<Button> {
    BUTTONS
        .get(usize::try_from(target.checked_sub(FIRST_ID)?).ok()?)
        .copied()
}

fn id(button: Button) -> WidgetId {
    let index = match button {
        Button::Exit => 0,
        Button::Fullscreen => 1,
        Button::Zoom => 2,
        Button::Previous => 3,
        Button::Next => 4,
        Button::Replay => 5,
    };
    WidgetId::new(FIRST_ID + index)
}

struct PlayControl {
    button: Button,
    label: &'static str,
    rect: Rect,
    enabled: bool,
}

impl Widget for PlayControl {
    fn id(&self) -> WidgetId {
        id(self.button)
    }

    fn layout(&self, _: &LayoutCx) -> LayoutBox {
        LayoutBox { rect: self.rect }
    }

    fn paint(&self, _: &mut PaintCx<'_>, _: Rect) {}

    fn access_node(&self) -> Node {
        let mut node = Node::new(Role::Button);
        node.set_label(self.label);
        node.add_action(Action::Focus);
        if self.enabled {
            node.add_action(Action::Click);
        } else {
            node.set_disabled();
        }
        node
    }
}

pub fn tree(shell: PresentationShell, preview: &PreviewState, fullscreen: bool) -> TreeUpdate {
    let controls: Vec<_> = shell
        .button_rects()
        .map(|(button, rect)| PlayControl {
            button,
            label: match button {
                Button::Exit if shell.deck => "Exit presentation",
                Button::Exit => "Exit preview",
                Button::Fullscreen if fullscreen => "Exit fullscreen",
                Button::Fullscreen => "Fullscreen",
                Button::Zoom if preview.slideshow_zoom.actual_size() => "Fit slide",
                Button::Zoom => "Actual size",
                Button::Previous if shell.routed => "Previous screen",
                Button::Next if shell.routed => "Next screen",
                Button::Previous => "Previous slide",
                Button::Next => "Next slide",
                Button::Replay => "Replay motion",
            },
            rect,
            enabled: shell.button_enabled(preview, button),
        })
        .collect();
    let placed: Vec<_> = controls
        .iter()
        .map(|c| PlacedWidget::new(c, c.rect))
        .collect();
    assemble_tree_update(
        shell.stage,
        &placed,
        preview.toolbar_focus.map_or(ROOT_WIDGET_ID, id),
    )
}

pub fn target(
    shell: PresentationShell,
    preview: &mut PreviewState,
    target: u64,
    is_focus: bool,
) -> Option<Button> {
    let button = button_for_id(target)?;
    if !shell.button_rects().any(|(control, _)| control == button) {
        return None;
    }
    if is_focus || shell.button_enabled(preview, button) {
        preview.toolbar_focus = Some(button);
        Some(button)
    } else {
        None
    }
}
