//! Map winit's input to the live Play session before the editor shortcut table.

use winit::keyboard::{Key, NamedKey};

use crate::DesktopApp;

impl DesktopApp {
    /// Returns false only for the editor, which keeps its existing shortcut ladder.
    pub(crate) fn handle_presenting_key(&mut self, key: &Key, text: Option<&str>) -> bool {
        if !self.host.preview_active() {
            return false;
        }
        if self.zoom_modifier {
            return true;
        }
        if matches!(key, Key::Named(NamedKey::Escape)) {
            self.host.exit_preview();
            return true;
        }
        let deck = self.host.preview_slideshow_active();
        let named = match key {
            Key::Named(NamedKey::ArrowRight) => "ArrowRight",
            Key::Named(NamedKey::ArrowDown) => "ArrowDown",
            Key::Named(NamedKey::ArrowLeft) => "ArrowLeft",
            Key::Named(NamedKey::ArrowUp) => "ArrowUp",
            Key::Named(NamedKey::Enter) => "Enter",
            Key::Named(NamedKey::Backspace) => "Backspace",
            Key::Named(NamedKey::Delete) => "Delete",
            Key::Named(NamedKey::Home) => "Home",
            Key::Named(NamedKey::End) => "End",
            Key::Named(NamedKey::PageUp) => "PageUp",
            Key::Named(NamedKey::PageDown) => "PageDown",
            Key::Named(NamedKey::Space) => " ",
            Key::Named(NamedKey::Tab) if !deck => {
                self.host.preview_focus(self.shift_modifier);
                return true;
            }
            Key::Character(value) if deck => value.as_str(),
            _ => "",
        };
        if deck || (!named.is_empty() && named != " ") {
            self.host.preview_dispatch_key(named, self.shift_modifier);
        } else if let Some(text) = text.or_else(|| key.to_text()) {
            if text.chars().all(|c| !c.is_control()) {
                self.host.preview_dispatch_text(text);
            }
        }
        true
    }
}
