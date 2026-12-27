use proptest::prelude::*;

use super::*;

/// The slots of `text` as their kinds and what they hold.
fn slots(text: &str, syntax: Syntax) -> Vec<(SlotKind, String)> {
    let abstracted = Abstracted::of(text, syntax);
    (0..abstracted.slots().len())
        .map(|index| {
            let kind = abstracted.slots()[index].kind;
            (kind, abstracted.written(index).to_owned())
        })
        .collect()
}

fn placeholders(texts: &[&str]) -> Vec<(SlotKind, String)> {
    texts
        .iter()
        .map(|text| (SlotKind::Placeholder, (*text).to_owned()))
        .collect()
}

#[test]
fn the_placeholders_of_every_catalog_format_are_slots() {
    let cases = [
        (
            "Hello :name, you have :count_new",
            vec![":name", ":count_new"],
        ),
        (
            "Hi {{ user }} and {{-html}}",
            vec!["{{ user }}", "{{-html}}"],
        ),
        ("{0} of {total}", vec!["{0}", "{total}"]),
        (
            "%s and %1$s, %(name)s, %.2f, %-5d, %lld and %@",
            vec!["%s", "%1$s", "%(name)s", "%.2f", "%-5d", "%lld", "%@"],
        ),
        ("%5d, %05.1f or %12$03d", vec!["%5d", "%05.1f", "%12$03d"]),
        (
            "See @:common.save. Or @.lower:name",
            vec!["@:common.save", "@.lower:name"],
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(
            slots(text, Syntax::Plain),
            placeholders(&expected),
            "{text}"
        );
    }
}

#[test]
fn text_that_only_looks_like_a_placeholder_stays_text() {
    for text in [
        "Note: done",
        "At 10:30",
        "Class::method",
        "Ratio:1",
        "50% off",
        "100%",
        "100%% sure %%s",
        "@:",
        "@.x",
        "{ unclosed",
        "{}",
        "{a\n}",
        "{{a",
        "%1$ off",
        "%$s",
        "%()s",
        "%%s",
        "a_:name",
        "\u{e9}:name",
        "a@.upper:name",
        "@:...",
        "%(name",
        "<",
        "a < b > c",
        "< b>",
        "<b",
    ] {
        let found = slots(text, Syntax::Plain);
        let placeholders: Vec<_> = found
            .into_iter()
            .filter(|(kind, _)| *kind == SlotKind::Placeholder)
            .collect();
        assert_eq!(placeholders, Vec::new(), "{text}");
    }
    assert_eq!(slots("MP3 and 3rd and x2", Syntax::Plain), Vec::new());
    // A tag that meets another `<` before its `>` is no tag; the next one is.
    assert_eq!(
        slots("a <b <i>c</i>", Syntax::Plain),
        [
            (SlotKind::Open, "<i>".to_owned()),
            (SlotKind::Close, "</i>".to_owned()),
        ]
    );
    assert_eq!(slots("At 10:30", Syntax::Plain).len(), 2);
    let numbers = |text: &str| -> Vec<String> {
        let found = slots(text, Syntax::Plain).into_iter();
        found.map(|(_, written)| written).collect()
    };
    assert_eq!(numbers("1..5 and 2,, 3,x 4_ 5."), ["1", "5", "2", "3", "5"]);
}

#[test]
fn what_is_too_long_for_a_placeholder_stays_text() {
    // 128 bytes after the brace are looked at, wherever in the text it is.
    let of = |length: usize| format!("{} {{{}}}", "word ".repeat(40), "a".repeat(length));
    assert_eq!(slots(&of(127), Syntax::Plain).len(), 1);
    assert_eq!(slots(&of(128), Syntax::Plain), Vec::new());
}

#[test]
fn a_slot_ends_where_the_next_one_begins() {
    assert_eq!(
        slots("{a}{b}:c%s%d", Syntax::Plain),
        placeholders(&["{a}", "{b}", ":c", "%s", "%d"])
    );
    assert_eq!(
        slots("%%{a}%%", Syntax::Plain),
        placeholders(&["{a}"]),
        "an escaped percent sign is text"
    );
}

#[test]
fn tags_and_numbers_are_slots_of_their_own_kinds() {
    let text = "<b>1,000.50</b> files<br/> in <1>2</1> folders, 3.";
    assert_eq!(
        slots(text, Syntax::Plain),
        [
            (SlotKind::Open, "<b>".to_owned()),
            (SlotKind::Number, "1,000.50".to_owned()),
            (SlotKind::Close, "</b>".to_owned()),
            (SlotKind::Standalone, "<br/>".to_owned()),
            (SlotKind::Open, "<1>".to_owned()),
            (SlotKind::Number, "2".to_owned()),
            (SlotKind::Close, "</1>".to_owned()),
            (SlotKind::Number, "3".to_owned()),
        ]
    );
}

#[test]
fn in_an_icu_text_the_names_of_its_variables_are_the_slots() {
    let text =
        "{count, plural, offset:1 =0 {No <b>files</b>} one {# file of {name}} other {# files}}";
    assert_eq!(
        slots(text, Syntax::Icu),
        [
            (SlotKind::Placeholder, "count".to_owned()),
            (SlotKind::Number, "0".to_owned()),
            (SlotKind::Open, "<b>".to_owned()),
            (SlotKind::Close, "</b>".to_owned()),
            (SlotKind::Placeholder, "name".to_owned()),
        ]
        .into_iter()
        .filter(|(kind, _)| *kind != SlotKind::Number)
        .collect::<Vec<_>>()
    );
    assert_eq!(
        slots("Hi {user_name}, :x", Syntax::Icu),
        placeholders(&["user_name"])
    );
}

#[test]
fn in_a_messageformat_2_text_markup_is_a_slot_too() {
    let text = ".input {$count :number}\n.match $count\none {{{#link}One{/link} {$count}{#br/}}}\n* {{{$count} items}}";
    let kinds: Vec<SlotKind> = slots(text, Syntax::Mf2)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
    assert_eq!(
        kinds,
        [
            SlotKind::Placeholder,
            SlotKind::Placeholder,
            SlotKind::Open,
            SlotKind::Close,
            SlotKind::Placeholder,
            SlotKind::Standalone,
            SlotKind::Placeholder,
        ]
    );
    assert!(
        slots(text, Syntax::Mf2)
            .iter()
            .all(|(kind, written)| { *kind != SlotKind::Placeholder || written == "count" })
    );
}

#[test]
fn an_expression_of_a_literal_has_no_slot() {
    assert_eq!(slots("Hi {|there|} {:date}", Syntax::Mf2), Vec::new());
}

#[test]
fn a_text_that_does_not_parse_is_scanned_as_a_plain_one() {
    assert_eq!(slots("Hello {name", Syntax::Icu), Vec::new());
    assert_eq!(
        slots("Hello :name {", Syntax::Mf2),
        placeholders(&[":name"])
    );
}

#[test]
fn a_name_is_found_where_it_stands_alone() {
    // `n` is in `{n}` only after `plural`'s other letters.
    assert_eq!(
        slots("{n, plural, one {# x} other {# y}}", Syntax::Icu),
        placeholders(&["n"])
    );
}

#[test]
fn the_normal_form_hides_slots_case_and_spacing() {
    let one = Abstracted::of("  Hello   :name,\tYOU have 3 <b>new</b> ", Syntax::Plain);
    let other = Abstracted::of("hello :user, you have 12 <i>new</i>", Syntax::Plain);
    assert_eq!(one.normal(), other.normal());
    assert_eq!(
        one.skeleton(),
        "  Hello   \u{E000},\tYOU have \u{E004} \u{E001}new\u{E002} "
    );
    assert_eq!(
        Abstracted::of("Straße", Syntax::Plain).normal(),
        "straße".chars().collect::<Vec<_>>()
    );
    assert_eq!(
        Abstracted::of(" ", Syntax::Plain).normal(),
        Vec::<char>::new()
    );
}

#[test]
fn a_slot_is_written_as_it_was_or_as_asked() {
    let text = Abstracted::of("Hi :name, :name!", Syntax::Plain);
    assert_eq!(text.with(|_| None), "Hi :name, :name!");
    assert_eq!(
        text.with(|index| (index == 1).then_some(":user")),
        "Hi :name, :user!"
    );
    assert_eq!(text.text(), "Hi :name, :name!");
    assert_eq!(text.written(7), "");
}

/// A text made of words, white space, placeholders of every style, tags and
/// numbers: what a catalog holds. What is not found inside a word comes after
/// a space, so that renaming the slot before it changes nothing about it.
fn catalog_text() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        "[a-zA-Z]{1,6}",
        "[ \t\n]{1,2}",
        "[.,!?;:%@<>{}]",
        " :[a-z]{1,5}",
        "\\{[a-z0-9]{1,4}\\}",
        "\\{\\{ ?[a-z]{1,4} ?\\}\\}",
        "%[sd@]",
        "%[1-9]\\$s",
        " @:[a-z.]{1,6}",
        "</?[a-z]{1,3}>",
        "<[a-z]{1,3}/>",
        " [0-9]{1,4}([.,][0-9]{1,3})?",
        "[éß€✓]",
    ];
    proptest::collection::vec(piece, 0..12).prop_map(|pieces| pieces.concat())
}

/// What a slot of `kind` is renamed to.
fn other(kind: SlotKind) -> &'static str {
    match kind {
        SlotKind::Placeholder => "{other}",
        SlotKind::Number => "42",
        SlotKind::Open => "<i>",
        SlotKind::Close => "</i>",
        SlotKind::Standalone => "<hr/>",
    }
}

/// A placeholder's text in another style of the same kind, so a text with
/// its placeholders renamed says the same.
fn renamed(text: &Abstracted) -> String {
    text.with(|index| Some(other(text.slots()[index].kind)))
}

/// Whether the slots of `again` are those of `text` as they were renamed. A
/// renamed slot can make a placeholder of the text around it, as `{other}:a`
/// does where `%s:a` did not, and `{{other}}` where `{{{a}}}` was one in
/// braces: such a text says something else.
fn only_renamed(text: &Abstracted, again: &Abstracted) -> bool {
    let kinds = text.slots().iter().map(|slot| slot.kind);
    let slots = again.slots().iter().enumerate();
    kinds
        .map(|kind| (kind, other(kind)))
        .eq(slots.map(|(index, slot)| (slot.kind, again.written(index))))
}

#[test]
fn a_placeholder_in_braces_of_its_own_is_the_inner_one() {
    let text = Abstracted::of("{{{a}}}", Syntax::Plain);
    assert_eq!(text.skeleton(), "{\u{E000}}");
    let again = Abstracted::of(&renamed(&text), Syntax::Plain);
    assert_eq!(again.text(), "{{other}}");
    assert_eq!(again.skeleton(), "\u{E000}");
    assert!(!only_renamed(&text, &again));
}

proptest! {
    #[test]
    fn an_abstracted_text_reads_back_as_itself(text in catalog_text()) {
        let abstracted = Abstracted::of(&text, Syntax::Plain);
        prop_assert_eq!(abstracted.with(|_| None), text.clone());
        let mut end = 0;
        for slot in abstracted.slots() {
            prop_assert!(slot.range.start >= end && slot.range.start < slot.range.end);
            prop_assert!(text.is_char_boundary(slot.range.start) && text.is_char_boundary(slot.range.end));
            end = slot.range.end;
        }
        prop_assert!(end <= text.len());
    }

    #[test]
    fn any_text_reads_back_as_itself_in_every_syntax(text in "\\PC{0,40}") {
        for syntax in [Syntax::Plain, Syntax::Icu, Syntax::Mf2] {
            prop_assert_eq!(Abstracted::of(&text, syntax).with(|_| None), text.clone());
        }
    }

    #[test]
    fn the_skeleton_with_its_slots_put_back_is_the_text(text in catalog_text()) {
        let abstracted = Abstracted::of(&text, Syntax::Plain);
        let mut written = (0..abstracted.slots().len()).map(|index| abstracted.written(index));
        let mut back = String::new();
        for character in abstracted.skeleton().chars() {
            if ('\u{E000}'..='\u{E004}').contains(&character) {
                back.push_str(written.next().unwrap());
            } else {
                back.push(character);
            }
        }
        prop_assert_eq!(back, text);
    }

    #[test]
    fn renamed_placeholders_leave_the_normal_form_as_it_was(text in catalog_text()) {
        let abstracted = Abstracted::of(&text, Syntax::Plain);
        let again = Abstracted::of(&renamed(&abstracted), Syntax::Plain);
        prop_assume!(only_renamed(&abstracted, &again));
        prop_assert_eq!(again.skeleton(), abstracted.skeleton());
        prop_assert_eq!(again.normal(), abstracted.normal());
    }
}
