use super::*;

#[test]
fn only_a_format_that_has_one_way_to_write_a_placeholder_says_it() {
    for (format, expected) in [
        (FormatId::LaravelPhp, Some(Style::Laravel)),
        (FormatId::LaravelJson, Some(Style::Laravel)),
        (FormatId::I18next, Some(Style::I18next)),
        (FormatId::VueI18n, Some(Style::VueI18n)),
        (FormatId::Android, Some(Style::AndroidText)),
        (FormatId::Xcstrings, Some(Style::Apple)),
        (FormatId::Strings, Some(Style::Apple)),
        (FormatId::Stringsdict, Some(Style::Apple)),
        (FormatId::Po, None),
        (FormatId::Xliff, None),
        (FormatId::Markdown, None),
    ] {
        assert_eq!(style(format, Syntax::Plain), expected, "{format:?}");
        assert_eq!(style(format, Syntax::Icu), None, "{format:?}");
    }
}
