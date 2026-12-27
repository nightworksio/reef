use super::*;

fn count(from: Option<i64>, to: Option<i64>) -> When {
    When::Count { from, to }
}

#[test]
fn each_condition_is_written_as_one_text_and_read_back() {
    let is_mac = When::Is {
        what: "device".to_owned(),
        value: "mac".to_owned(),
    };
    for (when, text) in [
        (vec![], ""),
        (vec![When::Plural("one".to_owned())], "one"),
        (vec![When::Ordinal("few".to_owned())], "ordinal:few"),
        (vec![count(Some(0), Some(0))], "=0"),
        (vec![count(Some(2), None)], "2..*"),
        (vec![count(None, Some(4))], "*..4"),
        (vec![count(Some(2), Some(4))], "2..4"),
        (
            vec![When::Plural("other".to_owned()), is_mac.clone()],
            "other&device=mac",
        ),
        (
            vec![When::Ordinal("other".to_owned()), is_mac],
            "ordinal:other&device=mac",
        ),
    ] {
        assert_eq!(written(&when), text, "{when:?}");
        assert_eq!(conditions(text), when, "{text}");
    }
}

#[test]
fn a_count_written_alone_is_that_count() {
    assert_eq!(conditions("3"), [count(Some(3), Some(3))]);
    assert_eq!(conditions("=x"), [count(None, None)]);
    // A name that is no category, and no count, is read as no count.
    assert_eq!(conditions("ordinal:lots"), [count(None, None)]);
}

#[test]
fn a_part_of_a_condition_is_a_category_only_where_cldr_names_one() {
    assert_eq!(form("few"), Some(Form::Plural));
    assert_eq!(form("ordinal:two"), Some(Form::Ordinal));
    assert_eq!(form("ordinal:lots"), None);
    assert_eq!(form("lots"), None);
    assert_eq!(form("device=mac"), None);
    assert_eq!(named(""), "the message");
    assert_eq!(named("one"), "`one`");
    assert_eq!(joined("", "one"), "one");
    assert_eq!(joined("one", "device=mac"), "one&device=mac");
}

#[test]
fn one_number_alone_is_a_count_or_a_category_that_is_no_other() {
    let only = |when: &str, into: &str| super::only(when, &into.parse().unwrap());
    for (when, into) in [
        ("=0", "fr"),
        ("one", "nl"),
        ("one", "ro"),
        ("two", "ar"),
        ("zero", "ar"),
        ("device=mac&one", "nl"),
    ] {
        assert!(only(when, into), "{when} {into}");
    }
    for (when, into) in [
        ("", "nl"),
        ("other", "nl"),
        ("one", "fr"),
        ("one", "uk"),
        ("few", "ro"),
        ("two", "nl"),
        ("1..2", "nl"),
        ("1..*", "nl"),
        ("*..*", "nl"),
        ("ordinal:one", "nl"),
        ("device=mac", "nl"),
    ] {
        assert!(!only(when, into), "{when} {into}");
    }
}
