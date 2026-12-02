//! Routes Inspector alignment and the standalone Path header groups through shared host input.

use super::{
    alignment_input as alignment, path_appearance::input as appearance,
    path_context::input as context,
};
use crate::widgets::editor_navigation_host::NavigationHost;

pub(crate) use context::press;

pub(crate) fn blur(host: &mut (impl NavigationHost + ?Sized)) {
    alignment::blur(host);
    context::blur(host);
    appearance::blur(host);
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus: bool,
) -> Option<bool> {
    if focus && !appearance::owns_focus(id) {
        appearance::blur(host);
    }
    context::access_action(host, id, focus)
        .or_else(|| alignment::access_action(host, id, focus))
        .or_else(|| appearance::access_action(host, id, focus))
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    mods: (bool, bool, bool),
) -> Option<bool> {
    let (_, _, now) = host.navigation_metrics();
    context::key(host, key, mods, now)
        .or_else(|| alignment::key(host, key, mods))
        .or_else(|| appearance::key(host, key, mods, now))
}
