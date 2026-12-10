use super::*;

#[test]
fn deepl_is_told_the_variety_of_english_portuguese_and_chinese() {
    let target = |tag: &str| deepl_target(&tag.parse().expect("a language tag"));
    let cases = [
        ("en-GB", "EN-GB"),
        ("en", "EN-US"),
        ("en-US", "EN-US"),
        ("pt-BR", "PT-BR"),
        ("pt", "PT-PT"),
        ("zh-TW", "ZH-HANT"),
        ("zh-Hant", "ZH-HANT"),
        ("zh-HK", "ZH-HANT"),
        ("zh-Hans-HK", "ZH-HANS"),
        ("zh-SG", "ZH-HANS"),
        ("zh", "ZH-HANS"),
        ("nl-BE", "NL"),
    ];
    for (tag, deepl) in cases {
        assert_eq!(target(tag), deepl, "{tag}");
    }
}

#[test]
fn deepl_is_told_a_formality_only_where_the_style_guide_has_one() {
    assert_eq!(deepl_formality(Formality::Any), None);
    assert_eq!(deepl_formality(Formality::Formal), Some("prefer_more"));
    assert_eq!(deepl_formality(Formality::Informal), Some("prefer_less"));
}
