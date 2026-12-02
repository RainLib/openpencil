use op_i18n::{catalog_ready, translate, Locale};

#[test]
fn runtime_catalog_feature_keeps_native_simplified_chinese_embedded() {
    assert!(catalog_ready(Locale::ZhCn));
    assert_eq!(translate(Locale::ZhCn, "effects.addInnerShadow"), "内阴影");
}

#[test]
fn runtime_catalog_feature_keeps_native_thai_embedded() {
    let translated = translate(Locale::Th, "common.cancel");
    assert_eq!(translated, "ยกเลิก");
    assert_ne!(translated, "Cancel");
}
