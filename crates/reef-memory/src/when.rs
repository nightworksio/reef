//! The conditions of a variant, written as one short text.
//!
//! A memory line names each variant of a plural message by its conditions, and
//! so does a TMX property. One text per variant keeps a line short and its
//! diff readable:
//!
//! | Conditions | Written |
//! |---|---|
//! | none | the empty text |
//! | plural `one` | `one` |
//! | ordinal `few` | `ordinal:few` |
//! | count 0 to 0, 2 to any, any to 5 | `=0`, `2..*`, `*..5` |
//! | `device` is `iphone` | `is:device=iphone` |
//! | several | each, with `&` between |
//!
//! A `%`, `&` or `=` inside a name is written as `%25`, `%26` or `%3D`, and a
//! plural category that would read as something else is written after
//! `plural:`.

use reef_model::When;

/// `conditions` as one text.
pub(crate) fn write(conditions: &[When]) -> String {
    let written: Vec<String> = conditions.iter().map(one).collect();
    written.join("&")
}

fn one(condition: &When) -> String {
    let end = |end: &Option<i64>| end.map_or_else(|| "*".to_owned(), |end| end.to_string());
    match condition {
        When::Plural(category) => {
            let category = escape(category, false);
            if plain(&category) {
                category
            } else {
                format!("plural:{category}")
            }
        }
        When::Ordinal(category) => format!("ordinal:{}", escape(category, false)),
        When::Count { from, to } if from.is_some() && from == to => format!("={}", end(from)),
        When::Count { from, to } => format!("{}..{}", end(from), end(to)),
        When::Is { what, value } => format!("is:{}={}", escape(what, true), escape(value, false)),
    }
}

/// Whether a plural category, written, reads as one.
fn plain(written: &str) -> bool {
    !(written.is_empty()
        || written.starts_with('=')
        || written.contains("..")
        || written.contains(':'))
}

fn escape(text: &str, name: bool) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '%' => escaped.push_str("%25"),
            '&' => escaped.push_str("%26"),
            '=' if name => escaped.push_str("%3D"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn unescape(text: &str) -> Result<String, String> {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        plain.push_str(rest.get(..at).unwrap_or_default());
        let code = rest.get(at..at + 3).unwrap_or_default();
        plain.push(match code {
            "%25" => '%',
            "%26" => '&',
            "%3D" => '=',
            _ => {
                return Err(format!(
                    "`{text}` has a `%` that is not `%25`, `%26` or `%3D`"
                ));
            }
        });
        rest = rest.get(at + 3..).unwrap_or_default();
    }
    plain.push_str(rest);
    Ok(plain)
}

/// The conditions `text` writes.
///
/// # Errors
///
/// What is wrong with it, for a person.
pub(crate) fn read(text: &str) -> Result<Vec<When>, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    text.split('&').map(condition).collect()
}

fn condition(text: &str) -> Result<When, String> {
    let count = |end: &str| -> Result<Option<i64>, String> {
        if end == "*" {
            return Ok(None);
        }
        end.parse()
            .map(Some)
            .map_err(|_| format!("`{text}` is a count, and `{end}` is no whole number or `*`"))
    };
    if let Some(category) = text.strip_prefix("plural:") {
        return unescape(category).map(When::Plural);
    }
    if let Some(category) = text.strip_prefix("ordinal:") {
        return unescape(category).map(When::Ordinal);
    }
    if let Some(is) = text.strip_prefix("is:") {
        let (what, value) = is.split_once('=').ok_or_else(|| {
            format!("`{text}` has no `=` between what is looked at and its value")
        })?;
        return Ok(When::Is {
            what: unescape(what)?,
            value: unescape(value)?,
        });
    }
    if let Some(exactly) = text.strip_prefix('=') {
        let count = count(exactly)?.ok_or_else(|| format!("`{text}` needs a number"))?;
        return Ok(When::Count {
            from: Some(count),
            to: Some(count),
        });
    }
    if let Some((from, to)) = text.split_once("..") {
        return Ok(When::Count {
            from: count(from)?,
            to: count(to)?,
        });
    }
    unescape(text).map(When::Plural)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn plural(category: &str) -> When {
        When::Plural(category.to_owned())
    }

    #[test]
    fn each_condition_is_written_as_the_table_says() {
        let conditions = [
            (vec![], ""),
            (vec![plural("one")], "one"),
            (vec![When::Ordinal("few".to_owned())], "ordinal:few"),
            (
                vec![When::Count {
                    from: Some(0),
                    to: Some(0),
                }],
                "=0",
            ),
            (
                vec![When::Count {
                    from: Some(2),
                    to: None,
                }],
                "2..*",
            ),
            (
                vec![When::Count {
                    from: None,
                    to: Some(-5),
                }],
                "*..-5",
            ),
            (
                vec![
                    When::Is {
                        what: "device".to_owned(),
                        value: "iphone".to_owned(),
                    },
                    plural("other"),
                ],
                "is:device=iphone&other",
            ),
            (
                vec![When::Is {
                    what: "a=b&c%".to_owned(),
                    value: "x=y".to_owned(),
                }],
                "is:a%3Db%26c%25=x=y",
            ),
            (vec![plural("=1")], "plural:=1"),
            (vec![plural("")], "plural:"),
        ];
        for (when, written) in conditions {
            assert_eq!(write(&when), written);
            assert_eq!(read(written), Ok(when));
        }
    }

    #[test]
    fn a_text_that_is_no_condition_says_why() {
        let wrong = [
            ("=x", "`=x` is a count, and `x` is no whole number or `*`"),
            ("=*", "`=*` needs a number"),
            (
                "1..y",
                "`1..y` is a count, and `y` is no whole number or `*`",
            ),
            (
                "is:device",
                "`is:device` has no `=` between what is looked at and its value",
            ),
            (
                "is:a%2=b",
                "`a%2` has a `%` that is not `%25`, `%26` or `%3D`",
            ),
            (
                "is:a=%zz",
                "`%zz` has a `%` that is not `%25`, `%26` or `%3D`",
            ),
        ];
        for (text, why) in wrong {
            assert_eq!(read(text), Err(why.to_owned()), "{text}");
        }
    }

    fn condition() -> impl Strategy<Value = When> {
        let text = || "[a-z=&%:.*0-9 ]{0,8}";
        prop_oneof![
            text().prop_map(When::Plural),
            text().prop_map(When::Ordinal),
            (any::<Option<i64>>(), any::<Option<i64>>())
                .prop_map(|(from, to)| When::Count { from, to }),
            (text(), text()).prop_map(|(what, value)| When::Is { what, value }),
        ]
    }

    proptest! {
        #[test]
        fn every_list_of_conditions_reads_back_as_itself(
            conditions in proptest::collection::vec(condition(), 0..4)
        ) {
            prop_assert_eq!(read(&write(&conditions)), Ok(conditions));
        }
    }
}
