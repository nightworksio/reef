//! What is checked before a proposal becomes a translation (AGENTS.md,
//! rule 3).

use reef_config::{Check, Checks, ContextPreset, Severity};
use reef_context::{Audience, Plan};
use reef_engines::{Problem, Said, accept, validate};
use reef_model::ContextLevel;

use super::*;

/// The payload of `message` into `target`, as a language model is given it. It
/// is from a PO file, which holds the messages of any program.
fn payload_of(message: Message, target: &str, max_length: Option<u32>) -> Payload {
    payload_in(FormatId::Po, message, target, max_length)
}

fn payload_in(
    format: FormatId,
    message: Message,
    target: &str,
    max_length: Option<u32>,
) -> Payload {
    let catalog = Catalog {
        path: "lang/en/app.php".to_owned(),
        locale: locale("en"),
        namespace: None,
        entries: vec![entry("app.message", message, None)],
    };
    let target = locale(target);
    let subject = Subject {
        catalog: &catalog,
        format,
        entry: &catalog.entries[0],
        target: &target,
        translations: None,
        max_length,
    };
    let plan = Plan::preset(ContextPreset::Standard, Audience::Llm, ContextLevel::Memory);
    reef_context::assemble(&subject, &Material::default(), &plan, &redactor())
}

fn checks(more: &str) -> Checks {
    config(more).checks
}

/// What is found wrong with `texts`, as each problem says it.
fn found(payload: &Payload, texts: &[(&str, &str)], checks: &Checks) -> Vec<String> {
    let texts: Vec<Said> = texts
        .iter()
        .map(|(when, text)| Said::new(when, text))
        .collect();
    validate(payload, &texts, Guides::default(), checks)
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn count() -> Message {
    plurals(
        Syntax::Plain,
        "You have :count invoice",
        "You have :count invoices",
    )
}

#[test]
fn a_text_for_each_plural_category_of_the_target_language() {
    let payload = payload_of(count(), "pl", None);
    let checks = checks("");
    assert_eq!(
        found(
            &payload,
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
    let japanese = payload_of(count(), "ja", None);
    assert_eq!(
        found(&japanese, &[("other", "請求書 :count 件")], &checks),
        [] as [&str; 0]
    );
}

#[test]
fn the_placeholders_and_tags_of_the_source() {
    let payload = payload_of(count(), "nl", None);
    let checks = checks("");
    assert_eq!(
        found(
            &payload,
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
    let pay = payload_of(Message::new(Syntax::Plain, "Pay <b>now</b>"), "nl", None);
    assert_eq!(
        found(&pay, &[("", "Betaal nu")], &checks),
        ["`<b>` is missing (markup)", "`</b>` is missing (markup)"]
    );
}

#[test]
fn no_text_is_no_translation_whatever_the_checks_are_set_to() {
    let payload = payload_of(count(), "nl", None);
    let lenient = checks("[checks]\nmissing = \"off\"\n");
    assert_eq!(
        found(
            &payload,
            &[
                ("one", " "),
                ("other", "Je hebt :count facturen"),
                ("other", "nog een")
            ],
            &lenient
        ),
        [
            "[one] the text is empty (missing)",
            "[other] there is more than one text for it (plurals)",
            "[other] `:count` is missing (placeholders)",
        ]
    );
    let plain = payload_of(Message::new(Syntax::Plain, "Hello"), "nl", None);
    assert_eq!(
        found(&plain, &[("device=mac", "Hallo")], &lenient),
        [
            "there is no text for the message (missing)",
            "[device=mac] no text for `device=mac` is asked for (syntax)",
        ]
    );
}

#[test]
fn a_redaction_marker_and_a_length_over_the_limit() {
    let payload = payload_of(Message::new(Syntax::Plain, "Hello"), "nl", Some(5));
    assert_eq!(
        found(&payload, &[("", "Hallo [REDACTED:KEY] daar")], &checks("")),
        [
            "the text holds a redaction marker, where something was taken out (placeholders)",
            "the text has 25 characters, more than the 5 it may (length)",
        ]
    );
}

#[test]
fn an_icu_message_reads_and_has_the_arguments_and_categories_it_needs() {
    let source = "{count, plural, one {# file} other {# files}}";
    let payload = payload_of(Message::new(Syntax::Icu, source), "pl", None);
    let checks = checks("");
    assert_eq!(
        found(&payload, &[("", "{count, plural, one {# plik}")], &checks),
        ["the text is no ICU MessageFormat: a case, or } should be here (at byte 28) (syntax)"]
    );
    assert_eq!(
        found(
            &payload,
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
        found(&payload, &[("", odd)], &checks),
        ["the variant is for neither a number nor a category: `lots` (plurals)"]
    );
    assert_eq!(
        found(&payload, &[("", "{count, date} plików")], &checks),
        ["the argument is taken for something else than in the source: `count` (placeholders)"]
    );
}

#[test]
fn a_message_of_messageformat_2_keeps_its_markup() {
    let payload = payload_of(
        Message::new(Syntax::Mf2, "Read {#link}the terms{/link}"),
        "nl",
        None,
    );
    let checks = checks("");
    assert_eq!(
        found(
            &payload,
            &[("", "Lees {#link}de voorwaarden{/link}")],
            &checks
        ),
        [] as [&str; 0]
    );
    assert_eq!(
        found(&payload, &[("", "Lees {#a}de voorwaarden")], &checks),
        [
            "the markup is not closed, or closes nothing: `a` (markup)",
            "the source's markup is missing: `link` (markup)",
            "the source has no such markup: `a` (markup)",
        ]
    );
}

#[test]
fn a_check_is_as_serious_as_reef_toml_makes_it_for_the_locale() {
    let payload = payload_of(count(), "pl", None);
    let lenient = checks(
        "[checks]\nplurals = { default = \"error\", locale = { pl = \"warn\" } }\nplaceholders = \"off\"\n",
    );
    let proposal = Proposal {
        engine: "a".to_owned(),
        texts: vec![
            Said::new("one", "Masz fakturę"),
            Said::new("other", "Masz :count faktury"),
        ],
        confidence: None,
        note: None,
    };
    let translation =
        accept(&payload, proposal.clone(), Guides::default(), &lenient).expect("only warned of");
    let warnings: Vec<(Check, Severity, bool)> = translation
        .warnings()
        .iter()
        .map(|problem| (problem.check, problem.severity, problem.blocks()))
        .collect();
    assert_eq!(
        warnings,
        [
            (Check::Plurals, Severity::Warn, false),
            (Check::Plurals, Severity::Warn, false)
        ]
    );
    assert_eq!(translation.texts().len(), 2);
    let problems: Vec<Problem> =
        accept(&payload, proposal, Guides::default(), &checks("")).expect_err("it fails");
    assert!(problems.iter().any(Problem::blocks));
}

#[test]
fn a_translation_is_the_variants_of_a_message() {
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
                "No places",
            ),
            variant(
                vec![When::Count {
                    from: Some(2),
                    to: None,
                }],
                "Places",
            ),
            variant(vec![When::Ordinal("few".to_owned())], "3rd place"),
            variant(
                vec![
                    When::Plural("one".to_owned()),
                    When::Is {
                        what: "device".to_owned(),
                        value: "mac".to_owned(),
                    },
                ],
                "One place on a Mac",
            ),
        ],
    };
    let payload = payload_of(message, "nl", None);
    let texts = [
        ("=0", "Geen plekken"),
        ("2..*", "Plekken"),
        ("ordinal:other", "3e plek"),
        ("one&device=mac", "Eén plek op een Mac"),
        ("other&device=mac", "Plekken op een Mac"),
    ];
    let proposal = Proposal {
        engine: "a".to_owned(),
        texts: texts
            .iter()
            .rev()
            .map(|(when, text)| Said::new(when, text))
            .collect(),
        confidence: Some(70),
        note: Some("n".to_owned()),
    };
    let translation =
        accept(&payload, proposal, Guides::default(), &checks("")).expect("it passes");
    assert_eq!(
        (
            translation.engine(),
            translation.confidence(),
            translation.note()
        ),
        ("a", Some(70), Some("n"))
    );
    let variants = translation.variants();
    let whens: Vec<&[When]> = variants
        .iter()
        .map(|variant| variant.when.as_slice())
        .collect();
    let is_mac = When::Is {
        what: "device".to_owned(),
        value: "mac".to_owned(),
    };
    assert_eq!(
        whens,
        [
            &[When::Count {
                from: Some(0),
                to: Some(0)
            }][..],
            &[When::Count {
                from: Some(2),
                to: None
            }],
            &[When::Ordinal("other".to_owned())],
            &[When::Plural("one".to_owned()), is_mac.clone()],
            &[When::Plural("other".to_owned()), is_mac],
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
    let payload = payload_of(message, "nl", None);
    assert_eq!(
        found(
            &payload,
            &[("=0", "Geen :things"), ("one", "Eén"), ("other", "Meer")],
            &checks("")
        ),
        ["[other] `:things` is missing (placeholders)"]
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
}

#[test]
fn a_conversion_that_takes_its_value_by_its_place_keeps_its_place() {
    let checks = checks("");
    let payload = payload_of(Message::new(Syntax::Plain, "%s of %s: %d"), "nl", None);
    let of = |text: &str| found(&payload, &[("", text)], &checks);
    assert_eq!(of("%s van %s: %d"), [] as [&str; 0]);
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
        let payload = payload_of(Message::new(Syntax::Plain, source), "nl", None);
        assert_eq!(
            found(&payload, &[("", text)], &checks),
            [] as [&str; 0],
            "{text}"
        );
    }
}

#[test]
fn each_form_is_held_to_the_same_form_of_the_source() {
    // Only the form for several names the count, as English often does.
    let message = plurals(Syntax::Plain, "An invoice", ":count invoices");
    let payload = payload_of(message, "nl", None);
    let checks = checks("");
    let texts = |one, other| found(&payload, &[("one", one), ("other", other)], &checks);
    assert_eq!(
        texts("Een factuur", ":count facturen"),
        Vec::<String>::new()
    );
    assert_eq!(
        texts("Een factuur", "Facturen"),
        ["[other] `:count` is missing (placeholders)"]
    );

    // English has no form for a few, which is then held to its form for
    // several and not to the one for one.
    let message = plurals(Syntax::Plain, "An invoice", ":count invoices");
    let polish = [
        ("one", "Faktura"),
        ("few", "Faktury"),
        ("many", ":count faktur"),
        ("other", ":count faktury"),
    ];
    assert_eq!(
        found(&payload_of(message, "pl", None), &polish, &checks),
        ["[few] `:count` is missing (placeholders)"]
    );
}

/// What is found wrong with `text` as the Dutch for `source`, a message of a
/// catalog of `format`.
fn found_in(format: FormatId, source: &str, text: &str) -> Vec<String> {
    let message = Message::new(Syntax::Plain, source);
    let payload = payload_in(format, message, "nl", None);
    found(&payload, &[("", text)], &checks(""))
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
        assert_eq!(found_in(format, source, text), [] as [&str; 0], "{text}");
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
    assert_eq!(broken, [] as [&str; 0]);
}

#[test]
fn a_percent_sign_is_one_where_nothing_is_formatted() {
    for format in [FormatId::Android, FormatId::Strings] {
        let plain = found_in(format, "Half off", "50 % de korting");
        assert_eq!(plain, [] as [&str; 0]);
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
    let message = plurals(Syntax::Plain, "One file", "{{count}} files");
    let payload = payload_in(FormatId::I18next, message, "nl", None);
    let checks = checks("");
    let texts = [
        ("one", "{{count}} bestand"),
        ("other", "{{count}} bestanden"),
    ];
    assert_eq!(found(&payload, &texts, &checks), [] as [&str; 0]);
    let texts = [("one", "{{n}} bestand"), ("other", "{{count}} bestanden")];
    assert_eq!(
        found(&payload, &texts, &checks),
        ["[one] `{{n}}` is no placeholder of the message (placeholders)"]
    );
}

#[test]
fn an_engine_is_held_to_the_counts_it_was_asked_for() {
    let count = |from: Option<i64>, to: Option<i64>, text: &str| Variant {
        when: vec![When::Count { from, to }],
        text: text.to_owned(),
    };
    let english = Message {
        syntax: Syntax::Plain,
        variants: vec![
            count(Some(1), Some(1), ":count digit entered"),
            count(Some(2), None, ":count digits entered"),
        ],
    };
    let payload = payload_in(FormatId::LaravelPhp, english, "pl", None);
    let polish = [
        ("=1", "wpisana :count cyfra"),
        ("2..4", "wpisane :count cyfry"),
        ("5..*", "wpisanych :count cyfr"),
    ];
    // What a translator may write in a catalog is no answer to what the
    // engine was asked for.
    let texts: Vec<Said> = polish
        .iter()
        .map(|(when, text)| Said::new(when, text))
        .collect();
    let problems = validate(&payload, &texts, Guides::default(), &checks(""));
    let said: Vec<(String, bool)> = problems
        .iter()
        .map(|problem| (problem.to_string(), problem.blocks()))
        .collect();
    assert_eq!(
        said,
        [
            (
                "[2..*] there is no text for `2..*` (missing)".to_owned(),
                true
            ),
            (
                "[2..4] no text for `2..4` is asked for (syntax)".to_owned(),
                true
            ),
            (
                "[5..*] no text for `5..*` is asked for (syntax)".to_owned(),
                true
            ),
        ]
    );
}
