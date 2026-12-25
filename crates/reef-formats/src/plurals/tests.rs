use super::*;

fn locale(tag: &str) -> Locale {
    tag.parse().unwrap()
}

#[test]
fn laravel_chooses_between_the_plurals_it_counts() {
    for format in [FormatId::LaravelPhp, FormatId::LaravelJson] {
        assert_eq!(
            categories(format, Syntax::Plain, &locale("pl")),
            Some(["one", "few", "many"].as_slice())
        );
        assert_eq!(
            categories(format, Syntax::Plain, &locale("nl")),
            Some(["one", "other"].as_slice())
        );
        assert_eq!(categories(format, Syntax::Icu, &locale("pl")), None);
    }
    assert_eq!(categories(FormatId::Po, Syntax::Plain, &locale("pl")), None);
    assert_eq!(
        categories(FormatId::I18next, Syntax::Plain, &locale("pl")),
        None
    );
}
