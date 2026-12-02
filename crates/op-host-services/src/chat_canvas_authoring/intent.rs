//! High-confidence creation of primitive layers in the free editor. Questions,
//! document edits and device/page briefs retain their existing routes.

pub fn requests_native_layers(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    let clauses: Vec<_> = lower
        .split(['\n', '.', '!', '?', '。', '！', '？', ';', '；'])
        .map(str::trim)
        .filter_map(affirmative)
        .collect();
    let Some(first) = clauses.first() else {
        return false;
    };
    const QUESTION: &[&str] = &[
        "how ",
        "why ",
        "what ",
        "explain ",
        "tell me ",
        "show me how",
        "can you explain",
        "can you tell me",
        "could you explain",
        "could you tell me",
        "怎么",
        "如何",
        "请问",
        "请解释",
        "能不能解释",
    ];
    if QUESTION.iter().any(|prefix| first.starts_with(prefix)) {
        return false;
    }
    let brief = clauses.join(" ");
    let words: Vec<_> = brief.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let has = |candidates: &[&str]| words.iter().any(|word| candidates.contains(word));
    let includes = |phrases: &[&str]| phrases.iter().any(|phrase| brief.contains(phrase));
    if has(&[
        "edit",
        "redesign",
        "restyle",
        "replace",
        "delete",
        "remove",
        "resize",
        "rename",
        "reorder",
        "move",
        "animate",
        "image",
        "images",
        "svg",
        "gradient",
        "gradients",
    ]) || includes(&[
        "删除",
        "替换",
        "重排",
        "缩放已有",
        "移动已有",
        "修改已有",
        "重新设计",
        "自动布局",
        "auto-layout",
        "auto layout",
    ]) {
        return false;
    }
    if clauses
        .iter()
        .any(|clause| crate::chat_intent::has_new_screen_creation_signal(clause))
        || includes(&[
            "website",
            "dashboard",
            "landing page",
            "mobile app",
            "web app",
            "设计一套",
            "整页",
            "网站",
            "应用界面",
        ])
    {
        return false;
    }
    let creates = has(&["add", "create", "draw", "insert", "make", "place", "append"])
        || includes(&[
            "创建",
            "添加",
            "绘制",
            "画一个",
            "画两个",
            "画出",
            "插入",
            "生成",
        ]);
    let shapes = has(&[
        "frame",
        "frames",
        "rectangle",
        "rectangles",
        "ellipse",
        "ellipses",
        "circle",
        "circles",
        "polygon",
        "polygons",
    ]) || includes(&[
        "矩形",
        "椭圆",
        "圆形",
        "画框",
        "边框",
        "多边形",
        "文本框",
        "文字图层",
    ]);
    let canvas = has(&[
        "canvas", "editable", "layer", "layers", "node", "nodes", "shape", "shapes",
    ]) || includes(&["画布", "图层", "可编辑", "节点", "形状"]);
    let direct = [
        "draw ",
        "create ",
        "add ",
        "insert ",
        "place ",
        "请画",
        "画一个",
        "画两个",
        "绘制",
    ]
    .iter()
    .any(|prefix| first.starts_with(prefix));
    creates && ((shapes && (canvas || direct)) || (canvas && has(&["text"])))
}

fn affirmative(clause: &str) -> Option<&str> {
    const NEGATION: &[&str] = &[
        "do not ", "don't ", "never ", "without ", "不要", "别", "无需",
    ];
    if NEGATION.iter().any(|prefix| clause.starts_with(prefix)) {
        return None;
    }
    let end = [
        " but do not ",
        ", do not ",
        " but don't ",
        " without ",
        "，不要",
        "，但不要",
    ]
    .iter()
    .filter_map(|marker| clause.find(marker))
    .min()
    .unwrap_or(clause.len());
    let rest = clause[..end].trim();
    (!rest.is_empty()).then_some(rest)
}

/// A single explicitly canvas-native desktop page can be drawn in place.
/// Device apps, existing designs and asset-backed briefs retain the design workflow.
pub fn requests_canvas_page(prompt: &str) -> bool {
    let lower = prompt.trim().to_lowercase();
    let brief = lower
        .split(['.', '!', '?', '。', '！', '？', ';', '；', '\n'])
        .map(str::trim)
        .filter_map(affirmative)
        .collect::<Vec<_>>()
        .join(" ");
    let starts = [
        "create ",
        "draw ",
        "design ",
        "make ",
        "build ",
        "please create ",
        "please design ",
        "创建",
        "绘制",
        "设计",
        "请在画布",
        "在画布",
        "请设计",
        "请创建",
        "生成",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix));
    let includes = |items: &[&str]| items.iter().any(|item| brief.contains(item));
    let canvas = includes(&[
        "on the canvas",
        "on this canvas",
        "on my canvas",
        "editable",
        "画布",
        "可编辑",
    ]);
    let page = includes(&[
        "landing page",
        "desktop page",
        "desktop dashboard",
        "desktop screen",
        "桌面页面",
        "桌面端页面",
        "着陆页",
        "落地页",
        "桌面仪表盘",
    ]);
    let singular = includes(&[
        "a single",
        "one ",
        "a desktop",
        "a landing page",
        "一个",
        "一张",
        "单页",
        "一页",
    ]);
    starts
        && page
        && canvas
        && singular
        && !includes(&[
            "mobile",
            "responsive",
            "two pages",
            "screens",
            "several",
            "multiple",
            "multi-page",
            "another page",
            "existing",
            "redesign",
            "photograph",
            "photo",
            "image",
            "screenshot",
            "svg",
            "website at",
            "http://",
            "https://",
            "移动端",
            "响应式",
            "多页",
            "现有",
            "参考图",
            "图片",
            "照片",
        ])
}
