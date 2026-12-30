use reef_model::{FormatId, Locale, Message, Variant, When};

use super::*;

pub(crate) fn locale(tag: &str) -> Locale {
    tag.parse().unwrap()
}

/// The checks of a `reef.toml` that says `more` after its project.
pub(crate) fn checks(more: &str) -> Checks {
    let text = format!("[project]\nsource = \"en\"\nlocales = [\"nl\", \"pl\"]\n{more}");
    reef_config::read("reef.toml", &text).unwrap().checks
}

pub(crate) fn plurals(one: &str, other: &str) -> Message {
    let variant = |category: &str, text: &str| Variant {
        when: vec![When::Plural(category.to_owned())],
        text: text.to_owned(),
    };
    Message {
        syntax: Syntax::Plain,
        variants: vec![variant("one", one), variant("other", other)],
    }
}

/// `message`, of a PO file, which holds the messages of any program, as a
/// translation into `into` is held to it.
fn po(message: &Message, into: &str) -> Original {
    Original::of(message, FormatId::Po, &locale(into), None)
}

/// What is found wrong with `texts`, as each problem says it.
fn found(original: &Original, texts: &[(&str, &str)], checks: &Checks) -> Vec<String> {
    let texts: Vec<Said> = texts
        .iter()
        .map(|(when, text)| Said::new(when, text))
        .collect();
    validate(original, &texts, checks)
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn count() -> Message {
    plurals("You have :count invoice", "You have :count invoices")
}

const NONE: [&str; 0] = [];

#[test]
fn a_text_for_each_plural_category_of_the_target_language() {
    let checks = checks("");
    assert_eq!(
        found(
            &po(&count(), "pl"),
            &[
                ("one", "Masz :count fakturę"),
                ("other", "Masz :count faktury"),
                ("two", "x :count")
            ],
            &checks
        ),
        [
            "[few] there is no text for `few` (plurals)",
            "[many] there is no text for `many` (plurals)",
            "[two] no text for `two` is asked for (plurals)",
        ]
    );
    let japanese = po(&count(), "ja");
    assert_eq!(
        found(&japanese, &[("other", "請求書 :count 件")], &checks),
        NONE
    );
}

#[test]
fn the_placeholders_and_tags_of_the_source() {
    let checks = checks("");
    assert_eq!(
        found(
            &po(&count(), "nl"),
            &[
                ("one", "Je hebt :n factuur"),
                ("other", "Je hebt <b>:count</b> facturen")
            ],
            &checks
        ),
        [
            "[one] `:n` is no placeholder of the message (placeholders)",
            "[one] `:count` is missing (placeholders)",
            "[other] `<b>` is not in the message (markup)",
            "[other] `</b>` is not in the message (markup)",
        ]
    );
    let pay = po(&Message::new(Syntax::Plain, "Pay <b>now</b>"), "nl");
    assert_eq!(
        found(&pay, &[("", "Betaal nu")], &checks),
        ["`<b>` is missing (markup)", "`</b>` is missing (markup)"]
    );
}

#[test]
fn no_text_is_no_translation_whatever_the_checks_are_set_to() {
    let lenient = checks("[checks]\nmissing = \"off\"\n");
    let problems = validate(
        &po(&count(), "nl"),
        &[
            Said::new("one", " "),
            Said::new("other", "Je hebt :count facturen"),
        ],
        &lenient,
    );
    let said: Vec<(Check, Severity, String)> = problems
        .iter()
        .map(|problem| (problem.check, problem.severity, problem.to_string()))
        .collect();
    assert_eq!(
        said,
        [(
            Check::Missing,
            Severity::Error,
            "[one] the text is empty (missing)".to_owned()
        )]
    );
    let plain = po(&Message::new(Syntax::Plain, "Hello"), "nl");
    let problems = validate(&plain, &[], &lenient);
    let said: Vec<(Check, Severity, String)> = problems
        .iter()
        .map(|problem| (problem.check, problem.severity, problem.to_string()))
        .collect();
    assert_eq!(
        said,
        [(
            Check::Missing,
            Severity::Error,
            "there is no text for the message (missing)".to_owned()
        )]
    );
    // An empty source may have an empty translation.
    let empty = po(&Message::new(Syntax::Plain, " "), "nl");
    assert_eq!(found(&empty, &[("", "")], &lenient), NONE);
}

/// Each problem `texts` have as a translation of `original`, with its check
/// and how serious it is.
fn judged(original: &Original, texts: &[(&str, &str)], checks: &Checks) -> Vec<String> {
    let texts: Vec<Said> = texts
        .iter()
        .map(|(when, text)| Said::new(when, text))
        .collect();
    let problems = validate(original, &texts, checks);
    let said = problems.iter().map(|problem| {
        let severity = match problem.severity {
            Severity::Error => "error",
            Severity::Warn => "warn",
            Severity::Off => "off",
        };
        format!("{severity}: {problem}")
    });
    said.collect()
}

#[test]
fn a_text_given_twice_or_unasked_fails_its_own_check_and_says_what_it_says() {
    let lenient = checks("[checks]\nmissing = \"warn\"\n");
    // A second `other`, which drops the count and opens a tag, and a `two`
    // Dutch has no use for, which drops it too.
    let texts = [
        ("one", "Je hebt :count factuur"),
        ("other", "Je hebt :count facturen"),
        ("other", "Je hebt <b>facturen"),
        ("two", "Twee facturen"),
    ];
    assert_eq!(
        judged(&po(&count(), "nl"), &texts, &lenient),
        [
            "error: [other] there is more than one text for it (plurals)",
            "error: [other] `:count` is missing (placeholders)",
            "error: [other] `<b>` is not in the message (markup)",
            "error: [two] no text for `two` is asked for (plurals)",
            "error: [two] `:count` is missing (placeholders)",
        ]
    );
    // A condition that is no category fails the syntax of the message: which
    // text the app shows for it is not known.
    let plain = po(&Message::new(Syntax::Plain, "Hello :name"), "nl");
    let texts = [
        ("", "Hallo :name"),
        ("", "Hoi"),
        ("device=mac", "Hallo <i>:naam"),
        ("=1", ""),
    ];
    assert_eq!(
        judged(&plain, &texts, &lenient),
        [
            "error: there is more than one text for it (syntax)",
            "error: `:name` is missing (placeholders)",
            "error: [device=mac] no text for `device=mac` is asked for (syntax)",
            "error: [device=mac] `:naam` is no placeholder of the message (placeholders)",
            "error: [device=mac] `:name` is missing (placeholders)",
            "error: [device=mac] `<i>` is not in the message (markup)",
            "error: [=1] no text for `=1` is asked for (syntax)",
            "error: [=1] the text is empty (missing)",
        ]
    );
    // Each is as serious as its check is set to be.
    let warned = checks("[checks]\nsyntax = \"warn\"\nplurals = \"off\"\n");
    assert_eq!(
        judged(&plain, &[("", "Hallo :name"), ("", "Hallo :name")], &warned),
        ["warn: there is more than one text for it (syntax)"]
    );
    assert_eq!(
        judged(&po(&count(), "nl"), &texts_of_two(), &warned),
        ["error: [two] `:count` is missing (placeholders)"]
    );
}

/// A Dutch translation of the count with a `two` besides, which drops it.
fn texts_of_two() -> [(&'static str, &'static str); 3] {
    [
        ("one", "Je hebt :count factuur"),
        ("other", "Je hebt :count facturen"),
        ("two", "Twee facturen"),
    ]
}

#[test]
fn a_redaction_marker_and_a_length_over_the_limit() {
    let message = Message::new(Syntax::Plain, "Hello");
    let limited = Original::of(
        &message,
        FormatId::Po,
        &locale("nl"),
        Some(Limit::characters(5)),
    );
    assert_eq!(
        found(&limited, &[("", "Hallo [REDACTED:KEY] daar")], &checks("")),
        [
            "the text holds a redaction marker, where something was taken out (placeholders)",
            "the text has 25 characters, more than the 5 it may (length)",
        ]
    );
    // A source that holds one may keep it, and a text at its limit is short
    // enough.
    let marked = po(&Message::new(Syntax::Plain, "[REDACTED:KEY]"), "nl");
    assert_eq!(found(&marked, &[("", "[REDACTED:KEY]")], &checks("")), NONE);
    assert_eq!(found(&limited, &[("", "Hallo")], &checks("")), NONE);
}

#[test]
fn a_length_is_counted_as_its_limit_counts() {
    assert_eq!(
        too_long("ééé", Limit::bytes(5)).as_deref(),
        Some("the text has 6 bytes, more than the 5 its place may hold")
    );
    assert_eq!(too_long("ééé", Limit::bytes(6)), None);
    assert_eq!(too_long("éééé", Limit::characters(4)), None);
    assert_eq!(
        too_long("ééééé", Limit::characters(4)).as_deref(),
        Some("the text has 5 characters, more than the 4 it may")
    );
}

#[test]
fn an_icu_message_reads_and_has_the_arguments_and_categories_it_needs() {
    let source = "{count, plural, one {# file} other {# files}}";
    let icu = Original::of(
        &Message::new(Syntax::Icu, source),
        FormatId::IcuJson,
        &locale("pl"),
        None,
    );
    let checks = checks("");
    assert_eq!(
        found(&icu, &[("", "{count, plural, one {# plik}")], &checks),
        ["the text is no ICU MessageFormat: a case, or } should be here (at byte 28) (syntax)"]
    );
    assert_eq!(
        found(
            &icu,
            &[(
                "",
                "{n, plural, one {# plik} few {# pliki} many {# plików} other {# pliku} two {x}}"
            )],
            &checks
        ),
        [
            "the language has no such category, so the variant is never shown: `two` (plurals)",
            "the source's argument is missing: `count` (placeholders)",
            "the source has no such argument: `n` (placeholders)",
        ]
    );
    let odd =
        "{count, plural, one {# plik} few {# pliki} many {# plików} lots {x} other {# pliku}}";
    assert_eq!(
        found(&icu, &[("", odd)], &checks),
        ["the variant is for neither a number nor a category: `lots` (plurals)"]
    );
    assert_eq!(
        found(&icu, &[("", "{count, date} plików")], &checks),
        ["the argument is taken for something else than in the source: `count` (placeholders)"]
    );
    assert_eq!(
        found(
            &icu,
            &[("", "{count, plural, one {# plik} other {# pliku}}")],
            &checks
        ),
        [
            "the language has this category, and there is no variant for it: `few` (plurals)",
            "the language has this category, and there is no variant for it: `many` (plurals)",
        ]
    );
}

#[test]
fn a_message_of_messageformat_2_keeps_its_markup() {
    let mf2 = Original::of(
        &Message::new(Syntax::Mf2, "Read {#link}the terms{/link}"),
        FormatId::IcuJson,
        &locale("nl"),
        None,
    );
    let checks = checks("");
    assert_eq!(
        found(&mf2, &[("", "Lees {#link}de voorwaarden{/link}")], &checks),
        NONE
    );
    assert_eq!(
        found(&mf2, &[("", "Lees {#a}de voorwaarden")], &checks),
        [
            "the markup is not closed, or closes nothing: `a` (markup)",
            "the source's markup is missing: `link` (markup)",
            "the source has no such markup: `a` (markup)",
        ]
    );
    let broken = found(&mf2, &[("", "Lees {{#link}")], &checks);
    assert_eq!(broken.len(), 1, "{broken:?}");
    assert!(
        broken[0].starts_with("the text is no MessageFormat 2: "),
        "{broken:?}"
    );
}

#[test]
fn each_kind_of_finding_fails_the_check_it_is_about() {
    let checks: Vec<Check> = FINDINGS
        .iter()
        .map(|(kind, ..)| described(*kind).0)
        .collect();
    assert_eq!(
        checks,
        [
            Check::Plurals,
            Check::Plurals,
            Check::Plurals,
            Check::Markup,
            Check::Placeholders,
            Check::Placeholders,
            Check::Placeholders,
            Check::Markup,
            Check::Markup
        ]
    );
}

#[test]
fn a_check_is_as_serious_as_reef_toml_makes_it_for_the_locale() {
    let lenient = checks(
        "[checks]\nplurals = { default = \"error\", locale = { pl = \"warn\" } }\nplaceholders = \"off\"\n",
    );
    let texts = [
        Said::new("one", "Masz :count fakturę"),
        Said::new("other", "Masz faktury"),
    ];
    let warned: Vec<(Check, Severity, bool)> = validate(&po(&count(), "pl"), &texts, &lenient)
        .iter()
        .map(|problem| (problem.check, problem.severity, problem.blocks()))
        .collect();
    assert_eq!(
        warned,
        [
            (Check::Plurals, Severity::Warn, false),
            (Check::Plurals, Severity::Warn, false)
        ]
    );
    let strict = validate(&po(&count(), "pl"), &texts, &checks(""));
    let blocking: Vec<(Check, bool)> = strict
        .iter()
        .map(|problem| (problem.check, problem.blocks()))
        .collect();
    assert_eq!(
        blocking,
        [
            (Check::Plurals, true),
            (Check::Plurals, true),
            (Check::Placeholders, true)
        ]
    );
}

#[test]
fn a_text_the_source_has_none_like_is_held_to_its_first() {
    let variant = |when: Vec<When>, text: &str| Variant {
        when,
        text: text.to_owned(),
    };
    let message = Message {
        syntax: Syntax::Plain,
        variants: vec![
            variant(
                vec![When::Count {
                    from: Some(0),
                    to: Some(0),
                }],
                "No :things",
            ),
            variant(vec![When::Plural("one".to_owned())], "One"),
        ],
    };
    assert_eq!(
        found(
            &po(&message, "nl"),
            &[("=0", "Geen :things"), ("one", "Eén"), ("other", "Meer")],
            &checks("")
        ),
        ["[other] `:things` is missing (placeholders)"]
    );
}

#[test]
fn a_conversion_that_takes_its_value_by_its_place_keeps_its_place() {
    let checks = checks("");
    let original = po(&Message::new(Syntax::Plain, "%s of %s: %d"), "nl");
    let of = |text: &str| found(&original, &[("", text)], &checks);
    assert_eq!(of("%s van %s: %d"), NONE);
    assert_eq!(
        of("%s: %d"),
        ["`%s` is there less often than in the message (placeholders)"]
    );
    assert_eq!(
        of("%s %s van %s: %d"),
        ["`%s` is there more often than in the message (placeholders)"]
    );
    assert_eq!(
        of("%d: %s van %s"),
        [
            "`%d`, `%s`, `%s` are in another order than the message's `%s`, `%s`, `%d`, \
          and each takes the value of its place (placeholders)"
        ]
    );
    assert_eq!(of("%s van %s"), ["`%d` is missing (placeholders)"]);
}

#[test]
fn a_placeholder_with_a_number_or_a_name_may_be_moved_and_repeated() {
    let checks = checks("");
    for (source, text) in [
        ("%1$s of %2$s", "%2$s: %1$s en %1$s"),
        ("%(name)s of %(team)s", "%(team)s: %(name)s en %(name)s"),
        ("{name} of :team", ":team: {name} en {name}"),
    ] {
        let original = po(&Message::new(Syntax::Plain, source), "nl");
        assert_eq!(found(&original, &[("", text)], &checks), NONE, "{text}");
    }
}

#[test]
fn each_form_is_held_to_the_same_form_of_the_source() {
    // Only the form for several names the count, as English often does.
    let message = plurals("An invoice", ":count invoices");
    let checks = checks("");
    let dutch = po(&message, "nl");
    let texts = |one, other| found(&dutch, &[("one", one), ("other", other)], &checks);
    assert_eq!(texts("Een factuur", ":count facturen"), NONE);
    assert_eq!(
        texts("Een factuur", "Facturen"),
        ["[other] `:count` is missing (placeholders)"]
    );
    // English has no form for a few, which is then held to its form for
    // several and not to the one for one.
    let polish = [
        ("one", "Faktura"),
        ("few", "Faktury"),
        ("many", ":count faktur"),
        ("other", ":count faktury"),
    ];
    assert_eq!(
        found(&po(&message, "pl"), &polish, &checks),
        ["[few] `:count` is missing (placeholders)"]
    );
}

/// What is found wrong with `text` as the Dutch for `source`, a message of a
/// catalog of `format`.
fn found_in(format: FormatId, source: &str, text: &str) -> Vec<String> {
    let message = Message::new(Syntax::Plain, source);
    let original = Original::of(&message, format, &locale("nl"), None);
    found(&original, &[("", text)], &checks(""))
}

#[test]
fn a_placeholder_only_its_own_format_writes_is_held_to_the_source() {
    for (format, source, text, expected) in [
        (
            FormatId::I18next,
            "See $t(terms) for {{count}}",
            "Zie $t(voorwaarden) voor {{count}}",
            vec![
                "`$t(terms)` is missing (placeholders)",
                "`$t(voorwaarden)` is no placeholder of the message (placeholders)",
            ],
        ),
        (
            FormatId::Stringsdict,
            "%#@files@ left",
            "Bestanden over",
            vec!["`%#@files@` is missing (placeholders)"],
        ),
        (
            FormatId::Android,
            "Total %1$,d",
            "Totaal",
            vec!["`%1$,d` is missing (placeholders)"],
        ),
        // A message holds the text the app is given, its escapes read: the
        // `\u` of a path is two characters and no escape.
        (
            FormatId::Android,
            r"C:\users holds %1$s",
            r"C:\gebruikers bevat %1$d",
            vec!["`%1$d` takes its value as another kind than in the message (placeholders)"],
        ),
        (
            FormatId::Android,
            "%1$s has %2$d",
            "%1$d heeft %2$d",
            vec!["`%1$d` takes its value as another kind than in the message (placeholders)"],
        ),
    ] {
        assert_eq!(found_in(format, source, text), expected, "{text}");
    }
}

#[test]
fn a_placeholder_written_another_way_is_the_same_one() {
    for (format, source, text) in [
        // Laravel writes the value with a capital first.
        (FormatId::LaravelPhp, "Hello :name", ":Name, hallo"),
        (FormatId::I18next, "Hi {{name}}", "{{ name }}, hoi {{name}}"),
        (FormatId::Xcstrings, "%@ has %d", "%2$d van %1$@"),
        (FormatId::VueI18n, "Pay {name}", "Betaal { name }"),
    ] {
        assert_eq!(found_in(format, source, text), NONE, "{text}");
    }
}

#[test]
fn a_text_whose_placeholders_do_not_read_fails_the_syntax() {
    let problems = found_in(FormatId::VueI18n, "Pay {name}", "Betaal {name} {");
    assert_eq!(problems.len(), 1, "{problems:?}");
    let said = "a placeholder of the text does not read: ";
    assert!(problems[0].starts_with(said), "{problems:?}");
    assert!(problems[0].ends_with(" (syntax)"), "{problems:?}");
    // A source that does not read is not held against its translation.
    let broken = found_in(FormatId::VueI18n, "Pay {name} {", "Betaal {name} {");
    assert_eq!(broken, NONE);
}

#[test]
fn a_percent_sign_is_one_where_nothing_is_formatted() {
    for format in [FormatId::Android, FormatId::Strings] {
        assert_eq!(found_in(format, "Half off", "50 % de korting"), NONE);
        // In a string that is formatted, `% d` takes a value.
        let formatted = found_in(format, "%d off", "%d is 50 % de korting");
        assert_eq!(formatted.len(), 1, "{formatted:?}");
    }
}

#[test]
fn what_another_format_writes_is_held_to_the_source_as_well() {
    // i18next, set to one brace on each side.
    assert_eq!(
        found_in(
            FormatId::I18next,
            "Pay {amount} to {{name}}",
            "Betaal {{name}}"
        ),
        ["`{amount}` is missing (placeholders)"]
    );
}

#[test]
fn a_form_may_say_the_count_another_form_of_the_source_says() {
    let message = plurals("One file", "{{count}} files");
    let original = Original::of(&message, FormatId::I18next, &locale("nl"), None);
    let checks = checks("");
    let texts = [
        ("one", "{{count}} bestand"),
        ("other", "{{count}} bestanden"),
    ];
    assert_eq!(found(&original, &texts, &checks), NONE);
    let texts = [("one", "{{n}} bestand"), ("other", "{{count}} bestanden")];
    assert_eq!(
        found(&original, &texts, &checks),
        ["[one] `{{n}}` is no placeholder of the message (placeholders)"]
    );
}

#[test]
fn a_problem_reads_as_a_check_result() {
    let problem = Problem {
        check: Check::Syntax,
        severity: Severity::Error,
        when: String::new(),
        what: "it does not read".to_owned(),
    };
    assert_eq!(problem.to_string(), "it does not read (syntax)");
    assert!(problem.blocks());
    let warned = Problem {
        severity: Severity::Warn,
        when: "one".to_owned(),
        ..problem
    };
    assert_eq!(
        (warned.to_string(), warned.blocks()),
        ("[one] it does not read (syntax)".to_owned(), false)
    );
}

/// The counts a text is for, from and to, either open.
pub(crate) type Counts = (Option<i64>, Option<i64>);

/// A message of counts alone, as Laravel writes `{1} …|[2,*] …`.
pub(crate) fn counts(texts: &[(Counts, &str)]) -> Message {
    let variants = texts.iter().map(|((from, to), text)| Variant {
        when: vec![When::Count {
            from: *from,
            to: *to,
        }],
        text: (*text).to_owned(),
    });
    Message {
        syntax: Syntax::Plain,
        variants: variants.collect(),
    }
}

#[test]
fn a_catalog_may_split_its_counts_otherwise_than_its_source() {
    let english = counts(&[
        ((Some(1), Some(1)), ":count digit entered"),
        ((Some(2), None), ":count digits entered"),
    ]);
    let original = Original::of(&english, FormatId::LaravelPhp, &locale("pl"), None);
    let polish = [
        ("=1", "wpisana :count cyfra"),
        ("2..4", "wpisane :count cyfry"),
        ("5..*", "wpisanych :count cyfr"),
    ];
    let written = |texts: &[(&str, &str)], checks: &Checks| {
        let texts: Vec<Said> = texts
            .iter()
            .map(|(when, text)| Said::new(when, text))
            .collect();
        let problems = validate_written(&original, &texts, checks);
        problems.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let preset = checks("");
    assert_eq!(written(&polish, &preset), NONE);
    // Asked of an engine, the counts are the source's.
    assert_eq!(
        found(&original, &polish, &preset),
        [
            "[2..*] there is no text for `2..*` (missing)",
            "[2..4] no text for `2..4` is asked for (syntax)",
            "[5..*] no text for `5..*` is asked for (syntax)",
        ]
    );
    // Each of its own is held to the source text, and given once.
    let hostile = [
        ("=1", "wpisana :count cyfra"),
        ("2..4", "wpisane <b>cyfry"),
        ("5..*", "wpisanych :count cyfr"),
        ("5..*", "wpisanych :count cyfr"),
    ];
    assert_eq!(
        written(&hostile, &checks("[checks]\nmissing = \"warn\"\n")),
        [
            "[2..4] `:count` is missing (placeholders)",
            "[2..4] `<b>` is not in the message (markup)",
            "[5..*] there is more than one text for it (syntax)",
        ]
    );
    // A translation without counts of its own is asked for the source's,
    // and a condition that is no count is still not taken.
    assert_eq!(
        written(&[("device=mac", "x :count")], &preset),
        [
            "[=1] there is no text for `=1` (missing)",
            "[2..*] there is no text for `2..*` (missing)",
            "[device=mac] no text for `device=mac` is asked for (syntax)",
        ]
    );
    assert_eq!(
        written(
            &[
                ("=1", "x :count"),
                ("2..4", "y :count"),
                ("device=mac", "z :count")
            ],
            &preset
        ),
        ["[device=mac] no text for `device=mac` is asked for (syntax)"]
    );
}

#[test]
fn a_count_given_more_than_twice_is_said_once_before_what_its_first_text_says() {
    let english = counts(&[
        ((Some(1), Some(1)), ":count digit entered"),
        ((Some(2), None), ":count digits entered"),
    ]);
    let original = Original::of(&english, FormatId::LaravelPhp, &locale("pl"), None);
    let texts: Vec<Said> = [
        ("=1", "wpisana :count cyfra"),
        ("5..*", "wpisanych cyfr"),
        ("5..*", "wpisanych :count cyfr"),
        ("5..*", "wpisanych cyfr!"),
    ]
    .iter()
    .map(|(when, text)| Said::new(when, text))
    .collect();
    let problems = validate_written(&original, &texts, &checks(""));
    assert_eq!(
        problems.iter().map(ToString::to_string).collect::<Vec<_>>(),
        [
            "[5..*] there is more than one text for it (syntax)",
            "[5..*] `:count` is missing (placeholders)",
            "[5..*] `:count` is missing (placeholders)",
        ]
    );
}

/// What is wrong with `texts`, written by a person into a Laravel catalog of
/// `into`.
fn in_laravel(message: &Message, into: &str, texts: &[(&str, &str)]) -> Vec<String> {
    written_in(FormatId::LaravelPhp, message, into, texts)
}

fn written_in(
    format: FormatId,
    message: &Message,
    into: &str,
    texts: &[(&str, &str)],
) -> Vec<String> {
    let original = Original::of(message, format, &locale(into), None);
    let texts = texts.iter().map(|(when, text)| Said::new(when, text));
    let texts: Vec<Said> = texts.collect();
    let problems = validate_written(&original, &texts, &checks(""));
    problems.iter().map(ToString::to_string).collect()
}

#[test]
fn a_language_with_one_form_takes_one_text_for_every_count() {
    let digits = counts(&[
        ((Some(1), Some(1)), ":count digit"),
        ((Some(2), None), ":count digits"),
    ]);
    for message in [count(), digits] {
        let one = [("", ":count fatura")];
        assert_eq!(in_laravel(&message, "tr", &one), NONE);
        // What it says is held to the source all the same.
        assert_eq!(
            in_laravel(&message, "tr", &[("", "fatura")]),
            ["[other] `:count` is missing (placeholders)"]
        );
        // A language with more forms than one lacks them.
        assert_ne!(in_laravel(&message, "nl", &one), NONE);
        // Another library asks for the plural by itself.
        assert_ne!(written_in(FormatId::Android, &message, "ja", &one), NONE);
    }
    let japanese = [("", "{count}件")];
    let files = plurals("{count} file", "{count} files");
    for format in [FormatId::VueI18n, FormatId::LaravelJson] {
        assert_eq!(written_in(format, &files, "ja", &japanese), NONE);
    }
    // A text that is chosen by something else is no count's.
    let device = Message {
        syntax: Syntax::Plain,
        variants: vec![Variant {
            when: vec![When::Is {
                what: "device".to_owned(),
                value: "mac".to_owned(),
            }],
            text: "Click".to_owned(),
        }],
    };
    assert_ne!(in_laravel(&device, "tr", &[("", "Tıkla")]), NONE);
    // Of an engine each form is asked for by its name.
    let asked = Original::of(&count(), FormatId::LaravelPhp, &locale("tr"), None);
    assert_ne!(found(&asked, &[("", ":count fatura")], &checks("")), NONE);
}

#[test]
fn counts_that_cover_every_number_need_no_plural_beside_them() {
    let all = [
        ("=0", "nincs számla"),
        ("=1", ":count számla"),
        ("2..*", ":count számla"),
    ];
    assert_eq!(in_laravel(&count(), "hu", &all), NONE);
    let every = [("*..4", ":count számla"), ("3..*", ":count számla")];
    assert_eq!(in_laravel(&count(), "hu", &every), NONE);
    let from_one = [("=1", ":count számla"), ("2..*", ":count számla")];
    assert_eq!(in_laravel(&count(), "hu", &from_one), NONE);
    for gap in [
        [("=1", ":count számla"), ("3..*", ":count számla")],
        [("=0", ":count számla"), ("2..*", ":count számla")],
        [("=0", ":count számla"), ("1..9", ":count számla")],
    ] {
        assert_eq!(
            in_laravel(&count(), "hu", &gap),
            [
                "[one] there is no text for `one` (plurals)",
                "[other] there is no text for `other` (plurals)",
            ],
            "{gap:?}"
        );
    }
}

#[test]
fn a_text_for_one_number_may_leave_the_count_out() {
    let romanian = [
        ("one", "o factură"),
        ("few", ":count facturi"),
        ("other", ":count de facturi"),
    ];
    assert_eq!(in_laravel(&count(), "ro", &romanian), NONE);
    let few = [romanian[0], ("few", "facturi"), romanian[2]];
    assert_eq!(
        in_laravel(&count(), "ro", &few),
        ["[few] `:count` is missing (placeholders)"]
    );
    // French says `one` of 0 too, and Ukrainian of 21.
    let missing = ["[one] `:count` is missing (placeholders)"];
    let french = [("one", "une facture"), ("other", ":count factures")];
    assert_eq!(in_laravel(&count(), "fr", &french), missing);
    let dutch = [("one", "een factuur"), ("other", ":count facturen")];
    assert_eq!(in_laravel(&count(), "nl", &dutch), NONE);
    // One the message has not may be the count, written wrong.
    let wrong = [("one", ":aantal factuur"), dutch[1]];
    assert_eq!(
        in_laravel(&count(), "nl", &wrong),
        [
            "[one] `:count` is missing (placeholders)",
            "[one] `:aantal` is no placeholder of the message (placeholders)",
        ]
    );
    // No other value may be left out.
    let named = plurals(":name has :count bill", ":name has :count bills");
    let texts = [("one", "een factuur"), ("other", ":name heeft er :count")];
    assert_eq!(
        in_laravel(&named, "nl", &texts),
        ["[one] `:name` is missing (placeholders)"]
    );
    // So it is where only a scan finds the placeholders.
    let files = plurals(
        "{{ count }} file of {{ all }}",
        "{{ count }} files of {{ all }}",
    );
    let texts = [
        ("one", "een bestand"),
        ("other", "{{ count }} van {{ all }}"),
    ];
    assert_eq!(
        found(&po(&files, "nl"), &texts, &checks("")),
        ["[one] `{{ all }}` is missing (placeholders)"]
    );
}

#[test]
fn a_unit_written_against_a_value_is_no_part_of_its_name() {
    let found = |source: &str, text: &str| {
        in_laravel(&Message::new(Syntax::Plain, source), "uk", &[("", text)])
    };
    assert_eq!(found("Backup is :hoursh old", "Копії :hoursгод"), NONE);
    assert_eq!(found("Took :nm", "Заняло :nм"), NONE);
    assert_eq!(
        found("Backup is :hoursh old", "Копії :годин"),
        [
            "`:hoursh` is missing (placeholders)",
            "`:годин` is no placeholder of the message (placeholders)",
        ]
    );
}

#[test]
fn a_name_a_scan_finds_is_the_same_in_capitals() {
    let vue = |text: &str| {
        let message = Message::new(Syntax::Plain, "The :attribute field is required.");
        written_in(FormatId::VueI18n, &message, "nl", &[("", text)])
    };
    assert_eq!(vue(":Attribute is verplicht."), NONE);
    assert_eq!(vue(":ATTRIBUTE is verplicht."), NONE);
    assert_eq!(
        vue(":Attribuut is verplicht."),
        [
            "`:Attribuut` is no placeholder of the message (placeholders)",
            "`:attribute` is missing (placeholders)",
        ]
    );
}

#[test]
fn a_placeholder_ends_where_the_name_the_app_passes_does() {
    let checks = checks("");
    let message = Message::new(Syntax::Plain, "Took :nm by :name");
    let of = |passed: &[&str]| Original {
        passed: passed.iter().map(|&name| name.to_owned()).collect(),
        ..Original::of(&message, FormatId::LaravelPhp, &locale("nl"), None)
    };
    let dutch = [("", "Duurde :nmin door :name")];
    assert_eq!(found(&of(&["n", "name"]), &dutch, &checks), NONE);
    // Not known, each is read to the end of the word.
    assert_eq!(found(&of(&[]), &dutch, &checks).len(), 2);
    // What is wrong is still found.
    for (text, count) in [
        ("Duurde door :name", 1),
        ("Duurde :nmin door :nom", 1),
        ("Duurde :nmin door :name van :wie", 1),
    ] {
        let problems = found(&of(&["n", "name"]), &[("", text)], &checks);
        assert_eq!(problems.len(), count, "{text}: {problems:?}");
    }
}

#[test]
fn a_link_is_kept_and_a_person_may_lead_it_elsewhere() {
    let checks = checks("");
    let message = Message::new(Syntax::Plain, "Read [the guide](https://example.com/en).");
    let original = Original::of(&message, FormatId::LaravelPhp, &locale("nl"), None);
    let of = |text: &str| {
        let texts = [Said::new("", text)];
        let said = |problems: Vec<Problem>| -> Vec<(Check, String)> {
            let each = problems.into_iter();
            each.map(|problem| (problem.check, problem.what)).collect()
        };
        (
            said(validate(&original, &texts, &checks)),
            said(validate_written(&original, &texts, &checks)),
        )
    };
    let elsewhere = "a link leads elsewhere than in the message".to_owned();
    assert_eq!(
        of("Lees [de gids](https://example.com/nl)."),
        (vec![(Check::Markup, elsewhere)], Vec::new())
    );
    let gone = vec![(
        Check::Markup,
        "links: 0 in the text, and 1 in the message".to_owned(),
    )];
    assert_eq!(of("Lees de gids."), (gone.clone(), gone));
}

mod handed;
