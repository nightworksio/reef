use reef_formats::{Change, Error, File, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant, When,
};

use crate::golden;

fn catalog() -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Android,
        path: "**/res/values-{locale}/*.xml".to_owned(),
        source: Some("**/res/values/*.xml".to_owned()),
        syntax: Syntax::Plain,
        front_matter: vec![],
        states: None,
        namespace: None,
    }
}

fn dutch() -> Locale {
    "nl".parse().expect("it is a tag")
}

/// What `then` answers for the Dutch `strings.xml` that holds `text`.
fn file<T>(text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: vec![dutch()],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog();
    let places = places(&project, &files, &["res/values-nl/strings.xml".to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn read(text: &str) -> Result<Vec<Entry>, Error> {
    let format = reef_formats::format(FormatId::Android).expect("it is a format");
    let catalogs = file(text, |file| format.read(file))?;
    let [Catalog { entries, .. }] = catalogs.as_slice() else {
        panic!("one file is one catalog");
    };
    Ok(entries.clone())
}

fn write(text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::Android).expect("it is a format");
    file(text, |file| format.write(file, changes))
}

fn entry(key: &str, variants: &[(Vec<When>, &str)]) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message {
            syntax: Syntax::Plain,
            variants: variants
                .iter()
                .map(|(when, text)| Variant {
                    when: when.clone(),
                    text: (*text).to_owned(),
                })
                .collect(),
        },
        description: None,
        state: None,
        references: Vec::new(),
    }
}

fn string(key: &str, text: &str) -> Entry {
    entry(key, &[(vec![], text)])
}

fn plural(category: &str) -> Vec<When> {
    vec![When::Plural(category.to_owned())]
}

fn index(at: usize) -> Vec<When> {
    vec![When::Is {
        what: "index".to_owned(),
        value: at.to_string(),
    }]
}

fn put(entry: Entry) -> Change {
    Change::Put {
        locale: dutch(),
        entry,
    }
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: dutch(),
        key: Key::new(key),
    }
}

fn refused(text: &str, change: Change) -> String {
    write(text, &[change])
        .expect_err("it is refused")
        .to_string()
}

const FILE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<resources xmlns:tools="http://schemas.android.com/tools">
    <!-- The app. -->
    <string name="app" translatable="false">Mail</string>
    <string name="hello">Hello, <b>%1$s</b>!</string>
    <string name="dont">Don\'t</string>
    <string name="alias">@string/hello</string>
    <color name="red">#f00</color>
    <plurals name="messages">
        <item quantity="one">%d message</item>
        <item quantity="other">%d messages</item>
    </plurals>
    <string-array name="sizes">
        <item>Small</item>
        <item>Large</item>
    </string-array>
    <string name="hello" product="tablet">Hi</string>
</resources>
"#;

#[test]
fn real_files_are_kept() {
    golden::check(&catalog());
}

#[test]
fn strings_plurals_and_arrays_are_messages() {
    assert_eq!(
        read(FILE),
        Ok(vec![
            string("hello", "Hello, <b>%1$s</b>!"),
            string("dont", "Don't"),
            entry(
                "messages",
                &[
                    (plural("one"), "%d message"),
                    (plural("other"), "%d messages")
                ]
            ),
            entry("sizes", &[(index(0), "Small"), (index(1), "Large")]),
        ])
    );
}

#[test]
fn what_has_no_text_is_no_message() {
    let text = "<resources><plurals name=\"a\"/><string-array name=\"b\"><item>@string/c</item></string-array><string>no name</string></resources>";
    assert_eq!(read(text), Ok(vec![]));
}

#[test]
fn a_changed_text_keeps_its_place_and_style() {
    let changed = write(
        FILE,
        &[
            put(string("dont", "Don't go")),
            put(entry(
                "messages",
                &[
                    (plural("one"), "%d bericht"),
                    (plural("other"), "%d messages"),
                ],
            )),
            put(entry("sizes", &[(index(0), "Klein"), (index(1), "Large")])),
        ],
    )
    .expect("it is written");
    let expected = FILE
        .replace("Don\\'t<", "Don\\'t go<")
        .replace("%d message<", "%d bericht<")
        .replace("Small", "Klein");
    assert_eq!(changed, expected);

    let quoted = "<resources>\n  <string name=\"a\">\n    \"Don't\"\n  </string>\n  <string name=\"b\"><![CDATA[<i>x</i>]]></string>\n  <string name=\"c\">&lt;b>x&lt;/b></string>\n</resources>";
    let changed = write(
        quoted,
        &[
            put(string("a", "Don't  go")),
            put(string("b", "<i>y</i>")),
            put(string("c", "<b>y</b>")),
        ],
    );
    assert_eq!(
        changed,
        Ok(quoted
            .replace("\"Don't\"", "\"Don't  go\"")
            .replace("<i>x", "<i>y")
            .replace("x&lt;", "y&lt;"))
    );
}

#[test]
fn a_new_message_is_written_as_the_others_are() {
    let text = "<resources>\r\n\t<string name='a'>A</string>\r\n\t<plurals name='p'>\r\n\t\t\t<item quantity='other'>P</item>\r\n\t</plurals>\r\n</resources>\r\n";
    let written = write(
        text,
        &[
            put(string("b", " It's @ 5 & <b>up</b> ")),
            put(entry("c", &[(plural("one"), "1"), (plural("other"), "n")])),
            put(entry("d", &[(index(0), "x")])),
        ],
    )
    .expect("it is written");
    assert_eq!(
        written,
        text.replace(
            "\t</plurals>\r\n",
            "\t</plurals>\r\n\t<string name='b'>\\u0020It\\'s @ 5 &amp; <b>up</b>\\u0020</string>\r\n\t<plurals name='c'>\r\n\t\t\t<item quantity='one'>1</item>\r\n\t\t\t<item quantity='other'>n</item>\r\n\t</plurals>\r\n\t<string-array name='d'>\r\n\t\t\t<item>x</item>\r\n\t</string-array>\r\n"
        )
    );
    let format = reef_formats::format(FormatId::Android).expect("it is a format");
    let empty = format.empty(&dutch(), &dutch());
    assert_eq!(
        write(&empty, &[put(string("a", "b"))]),
        Ok(empty.replace(
            "<resources>\n",
            "<resources>\n    <string name=\"a\">b</string>\n"
        ))
    );
    assert_eq!(
        write("<resources/>", &[put(string("a", "b"))]),
        Ok("<resources>\n    <string name=\"a\">b</string>\n</resources>".to_owned())
    );
    assert_eq!(
        write("<resources></resources>", &[put(string("a", "b"))]),
        Ok("<resources>\n    <string name=\"a\">b</string></resources>".to_owned())
    );
    assert_eq!(
        write("<resources/>", &[put(string("_new.name2", "b"))]),
        Ok("<resources>\n    <string name=\"_new.name2\">b</string>\n</resources>".to_owned())
    );
}

#[test]
fn plural_categories_and_items_come_and_go() {
    let text = "<resources>\n    <plurals name=\"p\" tools:x=\"y\">\n        <item quantity=\"one\">1</item>\n        <item quantity=\"other\">n</item>\n    </plurals>\n    <string-array name=\"a\">\n        <item>0</item>\n        <item>1</item>\n    </string-array>\n</resources>";
    let few = entry(
        "p",
        &[
            (plural("one"), "1"),
            (plural("few"), "f"),
            (plural("other"), "n"),
            (plural("zero"), "z"),
        ],
    );
    let written = write(text, &[put(few.clone())]).expect("it is written");
    assert_eq!(
        written,
        text.replace(
            "<item quantity=\"one\">1</item>",
            "<item quantity=\"zero\">z</item>\n        <item quantity=\"one\">1</item>\n        <item quantity=\"few\">f</item>"
        )
    );
    let only = entry("p", &[(plural("many"), "m")]);
    assert_eq!(
        write(text, &[put(only)]),
        Ok(text.replace(
            "        <item quantity=\"one\">1</item>\n        <item quantity=\"other\">n</item>\n",
            "        <item quantity=\"many\">m</item>\n"
        ))
    );
    let other = entry("p", &[(plural("other"), "n")]);
    assert_eq!(
        write(text, &[put(other)]),
        Ok(text.replace("        <item quantity=\"one\">1</item>\n", ""))
    );
    assert_eq!(
        write(text, &[put(entry("a", &[(index(0), "0")]))]),
        Ok(text.replace("        <item>1</item>\n", ""))
    );
    assert_eq!(
        write(
            text,
            &[put(entry(
                "a",
                &[(index(0), "0"), (index(1), "1"), (index(2), "2")]
            ))]
        ),
        Ok(text.replace("<item>1</item>", "<item>1</item>\n        <item>2</item>"))
    );
    let one_line = "<resources>\n    <plurals name=\"p\"><item quantity=\"one\">1</item></plurals>\n</resources>";
    assert_eq!(
        write(
            one_line,
            &[put(entry(
                "p",
                &[(plural("one"), "1"), (plural("other"), "n")]
            ))]
        ),
        Ok(one_line.replace(
            "1</item>",
            "1</item>\n    <item quantity=\"other\">n</item>"
        ))
    );
    let empty = "<resources>\n    <plurals name=\"p\"/>\n    <string name=\"s\" />\n    <string-array name=\"a\"><item/></string-array>\n</resources>";
    assert_eq!(
        write(empty, &[put(entry("p", &[(plural("other"), "n")])), put(string("s", "x")), put(entry("a", &[(index(0), "y")]))]),
        Ok("<resources>\n    <plurals name=\"p\">\n        <item quantity=\"other\">n</item>\n    </plurals>\n    <string name=\"s\">x</string>\n    <string-array name=\"a\">\n        <item>y</item>\n    </string-array>\n</resources>".to_owned())
    );
}

#[test]
fn a_message_is_taken_out_with_its_line() {
    assert_eq!(
        write(FILE, &[remove("dont"), remove("nothing"), remove("app")]),
        Ok(FILE.replace("    <string name=\"dont\">Don\\'t</string>\n", ""))
    );
    let one_line =
        "<resources><string name=\"a\">A</string><string name=\"b\">B</string></resources>";
    assert_eq!(
        write(one_line, &[remove("a")]),
        Ok("<resources><string name=\"b\">B</string></resources>".to_owned())
    );
    // A line goes with its end and the space before that, but not where
    // something else is on it.
    let shared = "<resources>\r\n  <string name=\"a\">A</string> \t\r\n  <string name=\"b\">B</string><string name=\"c\">C</string>\r\n  <string name=\"d\">D</string> <!-- d -->\r\n</resources>";
    for (key, line) in [
        ("a", "  <string name=\"a\">A</string> \t\r\n"),
        ("b", "<string name=\"b\">B</string>"),
        ("c", "<string name=\"c\">C</string>"),
        ("d", "<string name=\"d\">D</string>"),
    ] {
        assert_eq!(write(shared, &[remove(key)]), Ok(shared.replace(line, "")));
    }
    assert_eq!(
        write(FILE, &[put(string("new", "x")), remove("new")]),
        Ok(FILE.to_owned())
    );
}

#[test]
fn what_the_file_cannot_hold_is_refused() {
    let refusals = [
        (
            put(string("app", "x")),
            "`app` cannot be written: it is marked `translatable=\"false\"`",
        ),
        (
            put(string("alias", "x")),
            "`alias` cannot be written: it stands for another resource",
        ),
        (
            put(string("a b", "x")),
            "`a b` cannot be written: Android does not allow that name",
        ),
        (
            put(string("1a", "x")),
            "`1a` cannot be written: Android does not allow that name",
        ),
        (
            put(entry(
                "e",
                &[(
                    vec![When::Is {
                        what: "device".to_owned(),
                        value: "0".to_owned(),
                    }],
                    "x",
                )],
            )),
            "`e` cannot be written: Android keeps only plurals and the items of an array apart",
        ),
        (
            put(entry("e", &[])),
            "`e` cannot be written: a message needs a text",
        ),
        (
            put(entry("messages", &[(vec![], "x")])),
            "`messages` cannot be written: it is a `<plurals>` in the file",
        ),
        (
            put(entry("e", &[(vec![When::Ordinal("one".to_owned())], "x")])),
            "`e` cannot be written: Android keeps only plurals and the items of an array apart",
        ),
        (
            put(entry("e", &[(vec![], "x"), (vec![], "y")])),
            "`e` cannot be written: Android keeps only plurals and the items of an array apart",
        ),
        (
            put(entry("e", &[(plural("one"), "x"), (plural("one"), "y")])),
            "`e` cannot be written: it has two texts for one plural category",
        ),
        (
            put(entry("e", &[(plural("one"), "x"), (plural("lots"), "y")])),
            "`e` cannot be written: each text of a plural needs one of CLDR's categories",
        ),
        (
            put(entry("e", &[(plural("one"), "x"), (index(1), "y")])),
            "`e` cannot be written: each text of a plural needs one of CLDR's categories",
        ),
        (
            put(entry("e", &[(index(1), "x")])),
            "`e` cannot be written: the items of an array are counted from 0, in order",
        ),
        (
            Change::Remove {
                locale: "de".parse().expect("it is a tag"),
                key: Key::new("dont"),
            },
            "`dont` cannot be written: it belongs in another file",
        ),
    ];
    for (change, error) in refusals {
        assert_eq!(refused(FILE, change), error);
    }
}

#[test]
fn what_is_not_resources_is_an_error() {
    for (text, error) in [
        ("<layout/>", "line 1: the root element is not `<resources>`"),
        (
            "<resources>\n<string>",
            "line 2: the text ends with an element open",
        ),
    ] {
        assert_eq!(read(text).expect_err(text).to_string(), error);
        assert_eq!(write(text, &[]).expect_err(text).to_string(), error);
    }
}
