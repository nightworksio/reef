use super::*;

#[test]
fn a_placeholder_and_a_tag_are_kept_and_put_back() {
    let protected = Protected::of("Pay <b>now</b>, :name & co", Syntax::Plain, None);
    assert_eq!(
        protected.marked(Markup::Xml).expect("it can be sent"),
        "Pay <x id=\"0\">&lt;b&gt;</x>now<x id=\"1\">&lt;/b&gt;</x>, <x id=\"2\">:name</x> &amp; co"
    );
    assert_eq!(
        protected.marked(Markup::Html).expect("it can be sent"),
        "Pay <span translate=\"no\" class=\"notranslate\" id=\"0\">&lt;b&gt;</span>now\
         <span translate=\"no\" class=\"notranslate\" id=\"1\">&lt;/b&gt;</span>, \
         <span translate=\"no\" class=\"notranslate\" id=\"2\">:name</span> &amp; co"
    );
    let answered = "Betaal <x id='0'>&lt;b&gt;</x>nu<x id=\"1\"/>, <x id=\"2\">:naam</x> &amp; co";
    assert_eq!(protected.restored(answered), "Betaal <b>nu</b>, :name & co");
}

#[test]
fn numbers_are_translated_with_the_text() {
    let protected = Protected::of("2 files", Syntax::Plain, None);
    assert_eq!(
        protected.marked(Markup::Xml).expect("it can be sent"),
        "2 files"
    );
}

#[test]
fn the_syntax_of_an_icu_message_is_kept_and_its_texts_are_translated() {
    let text = "{count, plural, one {# file} other {# files}}";
    let protected = Protected::of(text, Syntax::Icu, None);
    let marked = protected.marked(Markup::Xml).expect("it can be sent");
    assert_eq!(
        marked,
        "<x id=\"0\">{count, plural, one {#</x> file<x id=\"1\">} other {#</x> files<x id=\"2\">}}</x>"
    );
    let answered = marked
        .replace(" files", " bestanden")
        .replace(" file", " bestand");
    assert_eq!(
        protected.restored(&answered),
        "{count, plural, one {# bestand} other {# bestanden}}"
    );
}

#[test]
fn a_message_of_messageformat_2_and_one_that_does_not_read() {
    let protected = Protected::of("Hello {$name}!", Syntax::Mf2, None);
    assert_eq!(
        protected.marked(Markup::Xml).expect("it can be sent"),
        "Hello <x id=\"0\">{$name}</x>!"
    );
    let broken = Protected::of("Hello {name", Syntax::Icu, None);
    assert_eq!(
        broken.marked(Markup::Xml).expect("it can be sent"),
        "Hello {name"
    );
}

#[test]
fn what_does_not_come_back_as_it_went_is_left_for_the_checks() {
    let protected = Protected::of("Hi :name", Syntax::Plain, None);
    for (answered, restored) in [
        ("Hoi <x id=\"7\">:name</x>", "Hoi <x id=\"7\">:name</x>"),
        ("Hoi <x>:name</x>", "Hoi <x>:name</x>"),
        ("Hoi <x id=\"0\">:name", "Hoi <x id=\"0\">:name"),
        ("Hoi < 3 <", "Hoi < 3 <"),
        ("Hoi <1>", "Hoi <1>"),
        ("&#233;&#xE9;&quot;&apos;&nbsp;&lt;&gt;", "éé\"'\u{a0}<>"),
        (
            "&bogus; & &#xZZ; &#99999999;",
            "&bogus; & &#xZZ; &#99999999;",
        ),
    ] {
        assert_eq!(protected.restored(answered), restored, "{answered}");
    }
}

#[test]
fn what_is_kept_side_by_side_is_kept_as_one() {
    let protected = Protected::of("Pay <b>:amount</b> now", Syntax::Plain, None);
    assert_eq!(
        protected.marked(Markup::Xml).expect("it can be sent"),
        "Pay <x id=\"0\">&lt;b&gt;:amount&lt;/b&gt;</x> now"
    );
    assert_eq!(
        protected.restored("Betaal <x id=\"0\"></x> nu"),
        "Betaal <b>:amount</b> nu"
    );
}

#[test]
fn a_character_no_markup_can_hold_is_named_and_not_left_out() {
    for text in ["Pay\u{1} now", "Pay {a\u{1}b}"] {
        let error = Protected::of(text, Syntax::Plain, None)
            .marked(Markup::Xml)
            .expect_err("a control character");
        assert!(error.to_string().starts_with("U+0001"), "{error}");
    }
}
