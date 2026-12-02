//! Chrome-string translation layer.
//!
//! 15 canonical, hand-maintained locale tables. Each per-locale module
//! exposes a single `lookup(key) -> Option<&'static str>`; this module
//! dispatches to the right one given a [`Locale`] variant. Integrity tests
//! keep every direct locale key set and placeholder set aligned with English.
//! Unknown keys fall through to the key itself for debug visibility.
//!
//! Key naming follows the TS app's dot.case convention
//! (`common.untitled`, `rightPanel.design`, `layout.flexLayout`,
//! …) so cross-walking strings between TS and Rust is mechanical.

use crate::Locale;

mod bundled_comments;

// For native and full-table builds these are the same match functions the
// English shards used before the slim Web build started packing the literals.
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
macro_rules! english_shard {
    (match $query:ident { $($key:literal => $value:tt $(,)?)* _ => return $fallback:expr, }) => {
        pub(super) fn lookup($query: &str) -> Option<&'static str> {
            Some(match $query { $($key => $value,)* _ => return $fallback })
        }
    };
}

#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod de;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod de_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod de_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod de_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod en;
#[cfg(all(target_arch = "wasm32", feature = "runtime-locale-catalog", not(test)))]
#[path = "en_packed.rs"]
mod en;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod en_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod en_git;
#[cfg(all(feature = "runtime-locale-catalog", test))]
mod en_packed;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod en_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod es;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod es_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod es_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod es_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod fr;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod fr_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod fr_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod fr_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod hi;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod hi_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod hi_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod hi_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod id;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod id_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod id_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod id_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ja;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ja_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ja_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ja_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ko;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ko_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ko_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ko_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod pt;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod pt_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod pt_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod pt_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ru;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ru_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ru_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod ru_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod th;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod th_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod th_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod th_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod tr;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod tr_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod tr_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod tr_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod vi;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod vi_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod vi_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod vi_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-zh-cn-catalog")),
    test
))]
mod zh_cn;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-zh-cn-catalog")),
    test
))]
mod zh_cn_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-zh-cn-catalog")),
    test
))]
mod zh_cn_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-zh-cn-catalog")),
    test
))]
mod zh_cn_panel;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod zh_tw;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod zh_tw_collab;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod zh_tw_git;
#[cfg(any(
    not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
    test
))]
mod zh_tw_panel;

mod runtime;
pub use runtime::{catalog_ready, catalog_route, install_catalog};

/// Translate `key` for `locale`.
///
/// A missing locale entry falls back to English; a key absent from English
/// too is returned unchanged. `'static` keeps widget builders from cloning a
/// `String` per frame.
pub fn translate(locale: Locale, key: &'static str) -> &'static str {
    translate_dynamic(locale, key).unwrap_or(key)
}

/// Translate a key that is only known at run time.
///
/// `translate` cannot serve keys built at run time because its "unknown key
/// falls back to itself" contract needs a `'static` input. Callers that carry
/// a `String` key — the HTML-import diagnostics panel, whose keys come from
/// the importer's warning codes — use this instead and supply their own
/// fallback text when it returns `None`.
pub fn translate_dynamic(locale: Locale, key: &str) -> Option<&'static str> {
    if let Some(copy) = bundled_comments::lookup(locale, key) {
        return Some(copy);
    }
    match (locale, key) {
        (Locale::ZhCn, "bundledLibrary.open") => return Some("打开内置组件库"),
        (_, "bundledLibrary.open") => return Some("Open bundled library"),
        (Locale::ZhCn, "bundledLibrary.title") => return Some("OpenPencil 入门库（只读）"),
        (_, "bundledLibrary.title") => return Some("OpenPencil Starter (read-only)"),
        (Locale::ZhCn, "bundledLibrary.copyName") => return Some("OpenPencil 入门库副本.op"),
        (_, "bundledLibrary.copyName") => return Some("OpenPencil Starter Copy.op"),
        (Locale::ZhCn, "bundledLibrary.readOnly") => {
            return Some("此组件库为只读。请使用“另存为”创建可编辑副本。")
        }
        (_, "bundledLibrary.readOnly") => {
            return Some("This library is read-only. Use Save As to make an editable copy.")
        }
        (Locale::ZhCn, "bundledLibrary.copySaved") => {
            return Some("已保存可编辑副本，可从最近文件中打开。")
        }
        (_, "bundledLibrary.copySaved") => {
            return Some("Editable copy saved. Open it from Recent Files.")
        }
        (Locale::ZhCn, "bundledLibrary.browserCopySaved") => return Some("已下载可编辑副本。"),
        (_, "bundledLibrary.browserCopySaved") => return Some("Editable copy downloaded."),
        (Locale::ZhCn, "bundledLibrary.browserChatUnavailable") => {
            return Some("内置组件库没有独立的聊天服务。")
        }
        (_, "bundledLibrary.browserChatUnavailable") => {
            return Some("Chat is unavailable in the browser library.")
        }
        _ => {}
    }
    if let Some(copy) = linked_pen_copy(locale, key) {
        return Some(copy);
    }
    if let Some(copy) = document_io_copy(locale, key)
        .or_else(|| generator_extra_copy(locale, key))
        .or_else(|| local_mp4_copy(locale, key))
        .or_else(|| composer_model_copy(locale, key))
    {
        return Some(copy);
    }
    let lookup = match locale {
        Locale::EnUs => en::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-zh-cn-catalog")),
            test
        ))]
        Locale::ZhCn => zh_cn::lookup(key),
        #[cfg(all(target_arch = "wasm32", feature = "runtime-zh-cn-catalog", not(test)))]
        Locale::ZhCn => runtime::lookup(locale, key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::ZhTw => zh_tw::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Ja => ja::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Ko => ko::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Fr => fr::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Es => es::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::De => de::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Pt => pt::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Ru => ru::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Hi => hi::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Tr => tr::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Th => th::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Vi => vi::lookup(key),
        #[cfg(any(
            not(all(target_arch = "wasm32", feature = "runtime-locale-catalog")),
            test
        ))]
        Locale::Id => id::lookup(key),
        #[cfg(all(target_arch = "wasm32", feature = "runtime-locale-catalog", not(test)))]
        Locale::ZhTw
        | Locale::Ja
        | Locale::Ko
        | Locale::Fr
        | Locale::Es
        | Locale::De
        | Locale::Pt
        | Locale::Ru
        | Locale::Hi
        | Locale::Tr
        | Locale::Th
        | Locale::Vi
        | Locale::Id => runtime::lookup(locale, key),
    };
    lookup.or_else(|| en::lookup(key))
}

fn linked_pen_copy(locale: Locale, key: &str) -> Option<&'static str> {
    let (en, zh, tw) = match key {
        "leftAssets.linkedLibraries" => (
            "Linked Pen libraries",
            "链接的 Pen 组件库",
            "連結的 Pen 元件庫",
        ),
        "leftAssets.unavailableLibrary" => ("Unavailable", "不可用", "無法使用"),
        "leftAssets.linkedPenNotice" => ("{{message}}", "{{message}}", "{{message}}"),
        "leftAssets.importLinkedPen" => (
            "Add linked Pen library",
            "添加链接的 Pen 组件库",
            "新增連結的 Pen 元件庫",
        ),
        _ => return None,
    };
    Some(match locale {
        Locale::ZhCn => zh,
        Locale::ZhTw => tw,
        _ => en,
    })
}

fn local_mp4_copy(locale: Locale, key: &str) -> Option<&'static str> {
    let (en, zh) = match key {
        "export.localMp4Action" => ("Export via Local Daemon", "通过本机 Daemon 导出"),
        "export.localMp4Start" => (
            "Exporting MP4 via the local daemon…",
            "正在通过本机 Daemon 导出 MP4…",
        ),
        "export.localMp4Done" => (
            "MP4 downloaded from the local daemon",
            "已下载本机 Daemon 导出的 MP4",
        ),
        "export.localMp4NeedLocal" => (
            "Open the editor from your local daemon to use this MP4 option.",
            "请从本机 Daemon 打开编辑器，再使用此 MP4 导出方式。",
        ),
        "export.localMp4Unavailable" => (
            "Local daemon unavailable. No MP4 was downloaded.",
            "本机 Daemon 不可用，未下载 MP4。",
        ),
        "export.localMp4NoEncoder" => (
            "This local daemon has no MP4 encoder.",
            "此本机 Daemon 未提供 MP4 编码器。",
        ),
        "export.localMp4Failed" => (
            "Local daemon MP4 export failed. No MP4 was downloaded.",
            "本机 Daemon 导出失败，未下载 MP4。",
        ),
        _ => return None,
    };
    Some(if locale == Locale::ZhCn { zh } else { en })
}

fn composer_model_copy(locale: Locale, key: &str) -> Option<&'static str> {
    let (en, zh, tw) = match key {
        "ai.imageModel" => ("Image model", "图像模型", "圖像模型"),
        "ai.svgProvider" => ("SVG provider", "SVG 提供商", "SVG 供應商"),
        "ai.addMoreProviders" => ("Add more providers", "添加更多提供商", "新增更多供應商"),
        "ai.svgProviderUnavailable" => ("Unavailable", "暂不可用", "暫不可用"),
        "ai.generateSvg" => ("Generate SVG", "生成 SVG", "生成 SVG"),
        "ai.svgGenerationNeedsPrompt" => (
            "Write a prompt in the composer first.",
            "请先在输入框写下提示词。",
            "請先在輸入框寫下提示詞。",
        ),
        "ai.svgGenerationBusy" => ("Generating SVG…", "正在生成 SVG…", "正在生成 SVG…"),
        "ai.svgGenerationUnavailable" => (
            "SVG generation is unavailable here.",
            "当前无法生成 SVG。",
            "目前無法生成 SVG。",
        ),
        "ai.svgGenerationPromptTooLong" => (
            "The SVG prompt must be 10,000 characters or fewer.",
            "SVG 提示词不能超过 10,000 个字符。",
            "SVG 提示詞不能超過 10,000 個字元。",
        ),
        "ai.svgGenerationFailed" => (
            "QuiverAI could not generate an SVG. Your draft is unchanged.",
            "QuiverAI 未能生成 SVG，草稿未改动。",
            "QuiverAI 未能生成 SVG，草稿未變更。",
        ),
        "ai.svgGenerationEmpty" => (
            "The SVG returned no editable shapes. The canvas is unchanged.",
            "返回的 SVG 没有可编辑图形，画布未改动。",
            "傳回的 SVG 沒有可編輯圖形，畫布未變更。",
        ),
        "ai.svgGenerationTargetChanged" => (
            "The destination page changed. No SVG was added.",
            "目标页面已变更，未插入 SVG。",
            "目標頁面已變更，未插入 SVG。",
        ),
        "ai.svgGenerationInserted" => {
            ("Editable SVG added", "已插入可编辑 SVG", "已插入可編輯 SVG")
        }
        "ai.noImageModels" => (
            "No image models configured",
            "未配置图像模型",
            "未設定圖像模型",
        ),
        "ai.imageGenerationSettings" => {
            ("Image generation settings", "图像生成设置", "圖像生成設定")
        }
        _ => return None,
    };
    Some(match locale {
        Locale::ZhCn => zh,
        Locale::ZhTw => tw,
        _ => en,
    })
}

fn generator_extra_copy(locale: Locale, key: &str) -> Option<&'static str> {
    let (en, zh) = match key {
        "generator.starterBarChart" => ("Bar chart generator", "条形图生成器"),
        "generator.penScript" => ("Pen script", "Pen 脚本"),
        "generator.penScriptUnsupported" => (
            "Pen script API unsupported. No JavaScript was loaded or run.",
            "不支持 Pen 脚本接口，未加载或执行代码。",
        ),
        "generator.penScriptFile" => ("Script file: {file}", "脚本文件：{file}"),
        "generator.penScriptNoFile" => ("No script file linked.", "未关联脚本文件。"),
        _ => return None,
    };
    Some(if locale == Locale::ZhCn { zh } else { en })
}

fn document_io_copy(locale: Locale, key: &str) -> Option<&'static str> {
    let (english, chinese) = match key {
        "fileMenu.saveConflict" => (
            "Not saved. Review the updated canvas, then retry or use Save As.",
            "画布有更新。请确认后重试保存，或使用「另存为」。",
        ),
        "projectAssets.menu" => ("Link Project Assets…", "关联项目素材…"),
        "projectAssets.linkHint" => (
            "For relative images, use File → Link Project Assets and select the project folder.",
            "要加载相对路径图片，请在文件菜单选择「关联项目素材」，然后选择项目文件夹。",
        ),
        "projectAssets.openFirst" => ("Open the design file first.", "请先打开设计文件。"),
        "projectAssets.none" => (
            "This document has no relative images.",
            "此文档没有相对路径图片。",
        ),
        "projectAssets.wrongFolder" => (
            "Choose the project folder containing this design file and its images.",
            "请选择同时包含当前设计文件及其图片的项目文件夹。",
        ),
        "projectAssets.ambiguous" => (
            "More than one file has this name. Choose a folder with just one copy of this design.",
            "找到了多个同名设计文件，请选择仅包含其中一份的文件夹。",
        ),
        "projectAssets.unresolved" => (
            "Some images are missing or outside the selected folder. Check the project files.",
            "部分图片缺失或不在所选文件夹内，请检查项目文件。",
        ),
        "projectAssets.linked" => ("Project images linked.", "项目图片已关联。"),
        _ => return None,
    };
    Some(if locale == Locale::ZhCn {
        chinese
    } else {
        english
    })
}

/// CLDR-style cardinal plural category.
///
/// The complete category set keeps the API stable as locales are added even
/// though the current 15 locales do not exercise `Zero` or `Two`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

/// Return the locale-aware cardinal plural category for an integer.
pub fn plural_category(locale: Locale, count: i64) -> PluralCategory {
    let n = count.unsigned_abs();
    match locale {
        Locale::Ru => {
            let mod_10 = n % 10;
            let mod_100 = n % 100;
            if mod_10 == 1 && mod_100 != 11 {
                PluralCategory::One
            } else if (2..=4).contains(&mod_10) && !(12..=14).contains(&mod_100) {
                PluralCategory::Few
            } else if mod_10 == 0 || (5..=9).contains(&mod_10) || (11..=14).contains(&mod_100) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        // French and Portuguese use the singular category for the integer
        // values zero and one, and use `many` for non-zero exact millions.
        Locale::Fr | Locale::Pt if n != 0 && n.is_multiple_of(1_000_000) => PluralCategory::Many,
        Locale::Fr | Locale::Pt if n <= 1 => PluralCategory::One,
        // Spanish also has the exact-million `many` category.
        Locale::Es if n != 0 && n.is_multiple_of(1_000_000) => PluralCategory::Many,
        // CLDR cardinal rules for integer Hindi values treat both zero and
        // one as the singular category.
        Locale::Hi if n <= 1 => PluralCategory::One,
        // Chinese, Japanese, Korean, Thai, Vietnamese and Indonesian do not
        // vary cardinal nouns by integer count. Turkish likewise has only
        // the `other` cardinal category.
        Locale::ZhCn
        | Locale::ZhTw
        | Locale::Ja
        | Locale::Ko
        | Locale::Tr
        | Locale::Th
        | Locale::Vi
        | Locale::Id => PluralCategory::Other,
        _ if n == 1 => PluralCategory::One,
        _ => PluralCategory::Other,
    }
}

/// Substitute named placeholders in a translated template.
///
/// Both the canonical `{{name}}` form and the legacy `{name}` form used by
/// missing-font strings are supported. Unknown placeholders remain visible.
pub fn interpolate(template: &str, variables: &[(&str, &str)]) -> String {
    let mut output = String::with_capacity(template.len());
    let mut remaining = template;
    while let Some(open) = remaining.find('{') {
        output.push_str(&remaining[..open]);
        let token = &remaining[open..];
        let (name_start, closing) = if token.starts_with("{{") {
            (2, "}}")
        } else {
            (1, "}")
        };
        let Some(relative_end) = token[name_start..].find(closing) else {
            // Do not reinterpret the second `{` of an unterminated
            // canonical token as the start of a legacy token.
            output.push_str(token);
            return output;
        };
        let name_end = name_start + relative_end;
        let name = &token[name_start..name_end];
        let token_end = name_end + closing.len();
        let replacement = variables
            .iter()
            .find_map(|(candidate, value)| (*candidate == name).then_some(*value));
        if let Some(value) = replacement {
            output.push_str(value);
            remaining = &token[token_end..];
        } else {
            output.push_str(&token[..token_end]);
            remaining = &token[token_end..];
        }
    }
    output.push_str(remaining);
    output
}

/// Translate a key and substitute named placeholders in one call.
pub fn translate_with(locale: Locale, key: &'static str, variables: &[(&str, &str)]) -> String {
    interpolate(translate(locale, key), variables)
}

#[cfg(test)]
mod catalog_integrity_tests;
#[cfg(test)]
mod figma_property_panel_key_tests;
#[cfg(test)]
mod html_import_key_tests;

#[cfg(test)]
#[cfg(test)]
mod home_studio_key_tests;
#[cfg(test)]
mod html_import_warning_key_tests;
#[cfg(test)]
mod missing_fonts_key_tests;
#[cfg(test)]
mod preview_device_key_tests;
#[cfg(test)]
mod prompt_center_key_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vector_fidelity_property_keys;
#[cfg(test)]
mod workspace_key_tests;
