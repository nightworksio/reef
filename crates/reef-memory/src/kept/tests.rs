use super::*;

fn written(text: &str, style: Option<Style>) -> Vec<(SlotKind, &str)> {
    let kept = kept(text, Syntax::Plain, style).into_iter();
    kept.map(|slot| (slot.kind, &text[slot.range])).collect()
}

fn values(text: &str, style: Option<Style>) -> Vec<&str> {
    written(text, style)
        .into_iter()
        .map(|(_, written)| written)
        .collect()
}

#[test]
fn a_placeholder_is_read_as_its_format_writes_it() {
    for (style, text, expected) in [
        (
            Style::I18next,
            "See $t(terms, { \"n\": {{n}} }) for {{count}}",
            vec!["$t(terms, { \"n\": {{n}} })", "{{count}}"],
        ),
        (Style::Apple, "%#@files@ left", vec!["%#@files@"]),
        (Style::AndroidText, "Total %1$,d", vec!["%1$,d"]),
        // The text is the message as the app has it: a `\` is itself.
        (Style::AndroidText, r"C:\users %1$,d", vec!["%1$,d"]),
        (Style::VueI18n, "%{name} pays", vec!["%{name}"]),
    ] {
        assert_eq!(values(text, Some(style)), expected, "{text}");
    }
}

#[test]
fn what_the_format_does_not_write_is_scanned_for() {
    // i18next, set to one brace on each side.
    assert_eq!(
        written("Pay <b>{amount}</b>", Some(Style::I18next)),
        [
            (SlotKind::Open, "<b>"),
            (SlotKind::Placeholder, "{amount}"),
            (SlotKind::Close, "</b>")
        ]
    );
    // One that does not read at all is scanned whole.
    assert_eq!(
        values("{{count}} of {{", Some(Style::I18next)),
        ["{{count}}"]
    );
    assert_eq!(values("Hi :name, 3 new", None), [":name"]);
}

#[test]
fn two_that_overlap_are_kept_as_one_of_the_kind_that_starts_first() {
    // The brace is read up to its `}`, and the key of the link past it.
    assert_eq!(values("{@:a} b", Some(Style::Laravel)), ["{@:a}"]);
    assert_eq!(
        written("<a href=\":url\">", Some(Style::Laravel)),
        [(SlotKind::Open, "<a href=\":url\">")]
    );
}
