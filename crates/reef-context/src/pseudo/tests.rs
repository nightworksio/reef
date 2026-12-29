use lunarlight_messageformat::PseudoPreset;

use super::*;

fn plain(text: &str, format: FormatId) -> String {
    let expanded = Pseudo::preset(PseudoPreset::Expanded);
    pseudo(text, Syntax::Plain, format, &expanded).unwrap()
}

fn read(text: &str, syntax: Syntax) -> Result<String, String> {
    let expanded = Pseudo::preset(PseudoPreset::Expanded);
    pseudo(text, syntax, FormatId::IcuJson, &expanded)
}

#[test]
fn what_each_format_gives_a_meaning_is_as_it_was() {
    let laravel = |text| plain(text, FormatId::LaravelPhp);
    assert_eq!(
        laravel("Hi :name, <b>pay</b>"),
        "[Ĥí :name, <b>þáý</b>~~~~]"
    );
    assert_eq!(laravel("Hello :name (:count)"), "[Ĥéļļö :name (:count)~~~]");
    assert_eq!(laravel("Use {other} here"), "[Ûšé {other} ĥéŕé~~~~]");
    assert_eq!(
        plain("Hi {{name}}, $t(terms)", FormatId::I18next),
        "[Ĥí {{name}},~~ $t(terms)]"
    );
    assert_eq!(
        plain("Hi {name}, @:terms", FormatId::VueI18n),
        "[Ĥí {name},~~ @:terms ]"
    );
    assert_eq!(plain("@:terms and", FormatId::VueI18n), "[@:terms áñð~~]");
    assert_eq!(plain("@:terms", FormatId::VueI18n), "@:terms");
    let accented = Pseudo::preset(PseudoPreset::Accented);
    let linked = pseudo("Hi @:terms", Syntax::Plain, FormatId::VueI18n, &accented);
    assert_eq!(linked.unwrap(), "Ĥí @:terms");
    assert_eq!(plain("Hi %1$s\nyou", FormatId::Android), "[Ĥí %1$s\nýöü~~]");
    // A `|` parts the texts of Laravel's alone.
    assert_eq!(laravel("Yes|No"), "[Ýéš~~]|[Ñö~]");
    assert_eq!(plain("Yes|No", FormatId::Po), "[Ýéš|Ñö~~~]");
    // One that does not say how it writes them is read for them all.
    assert_eq!(
        plain("Hi %(name)s \\ you", FormatId::Po),
        "[Ĥí %(name)s \\ ýöü~~~]"
    );
}

#[test]
fn a_link_an_address_and_an_entity_are_as_they_were() {
    assert_eq!(
        plain(
            "See https://beatrax.app/help?a=b, or ask help@beatrax.app.",
            FormatId::Po
        ),
        "[Šéé https://beatrax.app/help?a=b, öŕ ášķ help@beatrax.app.~~~~]"
    );
    assert_eq!(
        read("At https://a.example/x for {name}&nbsp;&#39;s", Syntax::Icu).unwrap(),
        "[Åţ https://a.example/x ƒöŕ~~~ {name}&nbsp;&#39;š~]"
    );
    // What is no entity is text.
    assert_eq!(
        plain("Terms & rights; more", FormatId::Po),
        "[Ţéŕɱš & ŕíĝĥţš; ɱöŕé~~~~~~~]"
    );
    assert_eq!(plain("A &; b", FormatId::Po), "[Å &; ƀ~~]");
}

#[test]
fn a_value_the_app_reads_is_as_it_was() {
    for value in [
        "d-m-Y",
        "https://beatrax.app",
        "a@b.nl",
        "storage/app.png",
        "image/png",
        "15%",
        "^\\d{4}$",
        " ",
    ] {
        assert_eq!(plain(value, FormatId::LaravelPhp), value);
    }
    for (text, written) in [
        ("1 week", "[1 ŵééķ~~]"),
        ("/mo", "[/ɱö~~]"),
        ("and/or", "[áñð/öŕ~~~]"),
    ] {
        assert_eq!(plain(text, FormatId::LaravelPhp), written);
    }
}

#[test]
fn a_message_of_a_syntax_is_written_in_it() {
    assert_eq!(
        read("{n, plural, one {# day} other {# days}}", Syntax::Icu).unwrap(),
        "[{n, plural, one {# ðáý~~} other {# ðáýš~~}}]"
    );
    assert_eq!(read("Hi {$name}", Syntax::Mf2).unwrap(), "[Ĥí~ {$name}]");
}

#[test]
fn a_text_that_cannot_be_written_says_why() {
    assert!(read("{n, plural", Syntax::Icu).is_err());
    assert!(read("{$name", Syntax::Mf2).is_err());
    let long = "a ".repeat(40_000);
    for format in [FormatId::LaravelPhp, FormatId::Po] {
        let expanded = Pseudo::preset(PseudoPreset::Expanded);
        assert!(pseudo(&long, Syntax::Plain, format, &expanded).is_err());
    }
    // `%` before an accented letter alone is no placeholder; before `s` it is.
    let percent = Pseudo::new(false, 0, "%", "").unwrap();
    assert_eq!(
        pseudo("save", Syntax::Plain, FormatId::Po, &percent),
        Err("its placeholders would not be those of its source".to_owned())
    );
    // Every mark there is stands in the text already.
    let marks: String = ('\u{E000}'..='\u{F8FF}').collect();
    let expanded = Pseudo::preset(PseudoPreset::Expanded);
    let linked = format!("{marks} https://beatrax.app");
    assert_eq!(
        pseudo(&linked, Syntax::Plain, FormatId::LaravelPhp, &expanded),
        Err("it has too many placeholders".to_owned())
    );
}

/// What a page shows of `text` marked `7`, and what is marked in it.
fn shown(text: &str, syntax: Syntax, format: FormatId) -> (String, Vec<String>) {
    let marked = marked(text, syntax, format, "7").unwrap();
    let reading = lunarlight_textmark::read(&marked);
    let plain = reading.plain().to_owned();
    let marks = reading.marks().iter().map(|mark| {
        assert_eq!(mark.name(), "7");
        plain[mark.plain()].to_owned()
    });
    let marks = marks.collect();
    (plain, marks)
}

#[test]
fn a_marked_text_shows_what_it_did_and_says_which_it_is() {
    for (text, syntax, format, marks) in [
        (
            "Hi {{name}}",
            Syntax::Plain,
            FormatId::I18next,
            &["Hi {{name}}"][..],
        ),
        // After a link the mark would be part of the key it links to.
        ("Hi @:terms", Syntax::Plain, FormatId::VueI18n, &["Hi"]),
        (
            "@:terms and",
            Syntax::Plain,
            FormatId::VueI18n,
            &["@:terms and"],
        ),
        ("@:terms", Syntax::Plain, FormatId::VueI18n, &[]),
        // Laravel shows one of them, without its condition.
        (
            "{0} None|[1,*] :count days",
            Syntax::Plain,
            FormatId::LaravelPhp,
            &["None", ":count days"],
        ),
        (
            "{n, plural, one {# day} other {# days}}",
            Syntax::Icu,
            FormatId::IcuJson,
            &["{n, plural, one {# day} other {# days}}"],
        ),
        (
            ".input {$n :number} .match $n one {{One}} * {{Many}}",
            Syntax::Mf2,
            FormatId::IcuJson,
            &["One", "Many"],
        ),
        // No text for a person.
        ("https://beatrax.app", Syntax::Plain, FormatId::Po, &[]),
    ] {
        let (plain, found) = shown(text, syntax, format);
        assert_eq!(plain, text);
        assert_eq!(found, marks, "{text}");
    }
}

#[test]
fn a_text_that_cannot_be_marked_says_why() {
    let unread = marked("{n, plural", Syntax::Icu, FormatId::IcuJson, "7");
    assert!(unread.is_err_and(|why| !why.is_empty()));
    let nameless = marked("Save it", Syntax::Plain, FormatId::Po, "");
    assert!(nameless.is_err());
}
