use super::{ascii_for_slug, Table};
use crate::action_surface::naming::{normalize_ascii_slug, normalize_slug};

#[test]
fn packed_transliterations_match_every_unicode_scalar() {
    let table = Table::embedded();
    let mut out = String::new();
    for ch in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
        out.clear();
        let known = table.visit(ch, |part| out.push_str(part));
        assert_eq!(
            known.then_some(out.as_str()),
            deunicode::deunicode_char(ch),
            "U+{:04X}",
            u32::from(ch),
        );
    }
}

#[test]
fn packed_slugs_match_upstream_at_translation_boundaries() {
    // Unknown scalars are separators, while mapped empty graphemes are not.
    // Retain DEL and C0 placement, which the upstream prefix treats differently.
    let inputs = [
        "",
        "a!@#b",
        "a\tZ\u{7f}_b",
        "._Café / 登录 送信ボタン 로그인",
        "🧪 ⚒\u{fe0f} Ελληνικά العربية",
        "☃中 国",
        "中国x🅶",
        "界\u{10ffff}가",
        "x\u{200d}yé",
        "a\té\tB",
        "x\u{7f}é",
        "\u{7f}\u{10ffff}",
        "가각힣",
    ];
    for raw in inputs {
        let original = if raw.is_ascii() {
            raw.to_owned()
        } else {
            deunicode::deunicode(raw)
        };
        let packed = if raw.is_ascii() {
            raw.to_owned()
        } else {
            ascii_for_slug(raw)
        };
        let expected = normalize_ascii_slug(&original);
        assert_eq!(normalize_ascii_slug(&packed), expected, "{raw:?}");
        assert_eq!(normalize_slug(raw), expected, "{raw:?}");
    }
}
