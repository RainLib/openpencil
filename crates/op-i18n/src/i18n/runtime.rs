//! Runtime locale catalogs used by the slim browser bundle.
//!
//! The browser host parses JSON before calling this module, keeping
//! `op-i18n` dependency-free. Each accepted lazy catalog is installed once
//! and leaked for the process lifetime so translation keeps returning
//! `&'static str`. The leak is bounded to at most 14 runtime locales.

use crate::Locale;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

type Catalog = HashMap<&'static str, &'static str>;

// Shared with the Rust integrity tests. The exporter checks the same count
// before packaging (tools/export-i18n-catalogs.py).
pub(super) const CANONICAL_KEY_COUNT: usize = 2380;

const ACCEPT_RUNTIME_ZH_CN: bool = cfg!(any(
    all(target_arch = "wasm32", feature = "runtime-zh-cn-catalog"),
    test
));

#[derive(Default)]
struct Registry {
    catalogs: HashMap<Locale, Catalog>,
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Registry::default()))
}

fn lock() -> MutexGuard<'static, Registry> {
    registry()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// Install one parsed lazy-locale catalog.
///
/// Built-in English is immutable, and native translation always uses its
/// embedded tables. Reject a duplicate or unknown key before leaking storage.
/// The startup zh-CN asset must contain the full canonical table. Other lazy
/// locales keep their existing per-key English fallback for missing keys.
pub fn install_catalog(locale: Locale, entries: HashMap<String, String>) -> bool {
    if matches!(locale, Locale::EnUs)
        || entries.is_empty()
        || (locale == Locale::ZhCn
            && (!ACCEPT_RUNTIME_ZH_CN || entries.len() != CANONICAL_KEY_COUNT))
        || entries
            .keys()
            .any(|key| super::en::lookup(key.as_str()).is_none())
    {
        return false;
    }

    let mut registry = lock();
    if registry.catalogs.contains_key(&locale) {
        return false;
    }

    let catalog = entries
        .into_iter()
        .map(|(key, value)| {
            let key: &'static str = Box::leak(key.into_boxed_str());
            let value: &'static str = Box::leak(value.into_boxed_str());
            (key, value)
        })
        .collect();
    registry.catalogs.insert(locale, catalog);
    true
}

/// Whether the active build can translate `locale` without fetching it.
pub fn catalog_ready(locale: Locale) -> bool {
    catalog_embedded(locale) || catalog_installed(locale)
}

/// Stable staged-asset route for a locale catalog.
pub fn catalog_route(locale: Locale) -> String {
    format!("/pkg/assets/i18n/{}.json", locale.code())
}

#[cfg(any(all(target_arch = "wasm32", feature = "runtime-locale-catalog"), test))]
pub(super) fn lookup(locale: Locale, key: &str) -> Option<&'static str> {
    lock()
        .catalogs
        .get(&locale)
        .and_then(|catalog| catalog.get(key))
        .copied()
}

pub(super) fn catalog_installed(locale: Locale) -> bool {
    lock().catalogs.contains_key(&locale)
}

#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
const fn catalog_embedded(_locale: Locale) -> bool {
    true
}

#[cfg(all(target_arch = "wasm32", feature = "runtime-locale-catalog", not(test)))]
const fn catalog_embedded(locale: Locale) -> bool {
    matches!(locale, Locale::EnUs) || (matches!(locale, Locale::ZhCn) && !ACCEPT_RUNTIME_ZH_CN)
}

#[cfg(test)]
pub(super) fn reset_for_test() {
    lock().catalogs.clear();
}

#[cfg(test)]
pub(super) fn test_lock() -> MutexGuard<'static, ()> {
    static TEST_LOCK: Mutex<()> = Mutex::new(());
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}
