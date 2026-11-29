use super::Locale;

pub(super) fn lookup(locale: Locale, key: &str) -> Option<&'static str> {
    let (en, zh) = match key {
        "bundledComments.title" => ("Local comments", "本地评论"),
        "bundledComments.threadTitle" => ("Local comment", "本地评论"),
        "bundledComments.profileOnly" => ("Only in this app profile", "仅保存在当前应用配置中"),
        "bundledComments.browserProfileOnly" => {
            ("Only in this browser profile", "仅保存在当前浏览器配置中")
        }
        "bundledComments.refresh" => ("Refresh local comments", "刷新本地评论"),
        "bundledComments.retry" => ("Retry local comments", "重试本地评论"),
        "bundledComments.saving" => ("Saving local comments…", "正在保存本地评论…"),
        "bundledComments.saveFailed" => (
            "Not saved. Retry, or close to discard.",
            "未保存。可重试，或关闭后放弃。",
        ),
        "bundledComments.loadFailed" => (
            "Could not load. Use Refresh to retry.",
            "未能读取，点击刷新重试。",
        ),
        "bundledComments.unavailable" => ("Local comments unavailable", "本地评论不可用"),
        "bundledComments.limit" => (
            "Local comment storage limit reached.",
            "已达到本地评论的存储上限。",
        ),
        "bundledComments.invalid" => (
            "Could not apply this local comment edit.",
            "未能应用此本地评论编辑。",
        ),
        "bundledComments.discardTitle" => ("Unsaved local comments", "本地评论尚未保存"),
        "bundledComments.discardBody" => (
            "Local comments could not be saved. Discard the unsaved changes and close?",
            "无法保存本地评论。要放弃未保存的更改并关闭吗？",
        ),
        _ => return None,
    };
    Some(if locale == Locale::ZhCn { zh } else { en })
}
