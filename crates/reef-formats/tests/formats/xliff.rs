use reef_formats::{Change, Error, File, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, State, StateMap, Syntax,
    Variant,
};

use crate::golden;

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Xliff,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        states: None,
        front_matter: vec![],
        namespace: None,
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("**/translations/*.{locale}.xlf"));
}

#[test]
fn real_files_of_the_source_language_are_kept() {
    golden::check(&CatalogFiles {
        source: Some("**/Fixtures/*.xlf".to_owned()),
        ..catalog("**/Fixtures/{locale}/*.xlf")
    });
}

fn locale(tag: &str) -> Locale {
    tag.parse().expect("it is a tag")
}

/// What `then` answers for `messages.<name>.xlf` in a project whose source is
/// English.
fn file<T>(catalog: &CatalogFiles, name: &str, text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: locale("en"),
        locales: vec![locale("nl"), locale("ja")],
        catalogs: vec![],
        roots: vec![],
    };
    let places = places(&project, catalog, &[format!("messages.{name}.xlf")]);
    then(&File {
        files: catalog,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn read_as(name: &str, text: &str) -> Result<Vec<Catalog>, Error> {
    let format = reef_formats::format(FormatId::Xliff).expect("it is a format");
    file(&catalog("messages.{locale}.xlf"), name, text, |file| {
        format.read(file)
    })
}

/// The source entries and the Dutch ones of `text`.
fn read(text: &str) -> (Vec<Entry>, Vec<Entry>) {
    let mut catalogs = read_as("nl", text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(catalogs.len(), 2);
    let dutch = catalogs.pop().expect("there is a Dutch one");
    let english = catalogs.pop().expect("there is an English one");
    assert_eq!((english.locale, dutch.locale), (locale("en"), locale("nl")));
    (english.entries, dutch.entries)
}

fn write_as(name: &str, text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::Xliff).expect("it is a format");
    file(&catalog("messages.{locale}.xlf"), name, text, |file| {
        format.write(file, changes)
    })
}

fn write(text: &str, changes: &[Change]) -> String {
    write_as("nl", text, changes).unwrap_or_else(|error| panic!("{error}"))
}

fn refused(text: &str, change: Change) -> String {
    write_as("nl", text, &[change])
        .expect_err("it is refused")
        .to_string()
}

fn entry(key: &str, text: &str) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Plain, text),
        description: None,
        state: None,
        references: vec![],
    }
}

fn with(entry: Entry, description: Option<&str>, state: Option<&str>) -> Entry {
    Entry {
        description: description.map(str::to_owned),
        state: state.map(State::new),
        ..entry
    }
}

fn put(tag: &str, entry: &Entry) -> Change {
    Change::Put {
        locale: locale(tag),
        entry: entry.clone(),
    }
}

#[test]
fn only_xliffs_own_markup_is_written_as_markup() {
    let written = write(
        ONE,
        &[put(
            "nl",
            &entry(
                "bye",
                "<b>1 < 2</b> <x id=\"1\"/><x/> <g id=\"2\">a</g > <xliff:ph id=\"3\">b</xliff:ph>",
            ),
        )],
    );
    assert!(
        written.contains(
            "<target>&lt;b>1 &lt; 2&lt;/b> <x id=\"1\"/><x/> <g id=\"2\">a</g > <xliff:ph id=\"3\">b</xliff:ph></target>"
        ),
        "{written}"
    );
}

fn remove(tag: &str, key: &str) -> Change {
    Change::Remove {
        locale: locale(tag),
        key: Key::new(key),
    }
}

const ONE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2">
    <file source-language="en" target-language="nl" datatype="plaintext" original="file.ext">
        <body>
            <trans-unit id="1" resname="hello">
                <source>Hello &amp; welcome</source>
                <target state="needs-review-translation">Hallo &amp; welkom</target>
                <note>On the first page.</note>
                <note from="dev">Be kind.</note>
            </trans-unit>
            <group id="g">
                <trans-unit id="bye">
                    <source>Click <x id="1"/> to <g id="2">leave</g></source>
                    <target>Klik <x id="1"/> om <g id="2">weg te gaan</g></target>
                </trans-unit>
            </group>
            <trans-unit id="new">
                <source>New</source>
            </trans-unit>
            <trans-unit id="empty">
                <source>Empty</source>
                <target/>
            </trans-unit>
        </body>
    </file>
</xliff>
"#;

#[test]
fn a_file_is_its_source_texts_and_their_translations() {
    let (english, dutch) = read(ONE);
    let note = Some("On the first page.\nBe kind.");
    assert_eq!(
        english,
        [
            with(entry("hello", "Hello & welcome"), note, None),
            entry("bye", "Click <x id=\"1\"/> to <g id=\"2\">leave</g>"),
            entry("new", "New"),
            entry("empty", "Empty"),
        ]
    );
    assert_eq!(
        dutch,
        [
            with(entry("hello", "Hallo & welkom"), note, Some("machine")),
            entry("bye", "Klik <x id=\"1\"/> om <g id=\"2\">weg te gaan</g>"),
        ]
    );
    let english = read_as("en", ONE).expect("it is read");
    assert_eq!(english.len(), 1);
    assert_eq!(english[0].entries.len(), 4);
}

const TWO: &str = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="nl">
  <file id="f1">
    <unit id="u1" name="hello">
      <notes>
        <note>Greets.</note>
      </notes>
      <segment state="reviewed">
        <source>Hello</source>
        <target>Hallo</target>
      </segment>
    </unit>
    <unit id="two">
      <segment id="s1">
        <source>One.</source>
        <target>Een.</target>
      </segment>
      <ignorable>
        <source> </source>
        <target> </target>
      </ignorable>
      <segment id="s2">
        <source>Two.</source>
        <target>Twee.</target>
      </segment>
    </unit>
    <unit id="bare">
      <segment>
        <source>Bare</source>
      </segment>
    </unit>
    <unit>
      <segment><source>No key</source></segment>
    </unit>
  </file>
</xliff>
"#;

#[test]
fn a_keys_first_unit_is_its_unit() {
    let twice = ONE.replace(
        "<trans-unit id=\"new\">\n                <source>New</source>",
        "<trans-unit id=\"new\">\n                <source/>\n            </trans-unit>\n            \
         <trans-unit id=\"new\">\n                <source>New</source>",
    );
    let (english, _) = read(&twice);
    assert!(english.iter().all(|entry| entry.key.as_str() != "new"));
    assert_eq!(
        write(&twice, &[put("en", &entry("new", "Newer"))]),
        twice.replacen("<source/>", "<source>Newer</source>", 1)
    );
}

#[test]
fn a_unit_of_xliff_2_is_its_segments() {
    let (english, dutch) = read(TWO);
    assert_eq!(
        english,
        [
            with(entry("hello", "Hello"), Some("Greets."), None),
            entry("two", "One. Two."),
            entry("bare", "Bare"),
        ]
    );
    assert_eq!(
        dutch,
        [
            with(entry("hello", "Hallo"), Some("Greets."), Some("reviewed")),
            entry("two", "Een. Twee."),
        ]
    );
    let changed = write(TWO, &[put("nl", &entry("two", "Een. Twee!"))]);
    assert_eq!(changed, TWO.replace("Twee.<", "Twee!<"));
    let changed = write(TWO, &[put("nl", &entry("two", "Eén. Twee."))]);
    assert_eq!(changed, TWO.replace("Een.<", "Eén.<"));
    assert_eq!(
        refused(TWO, put("nl", &entry("two", "Eén Twee!"))),
        "`two` cannot be written: the change is in more than one segment"
    );
    let several = TWO
        .replace("<target>Een.</target>", "")
        .replace("<target> </target>", "")
        .replace("<target>Twee.</target>", "");
    assert_eq!(
        refused(&several, put("nl", &entry("two", "x"))),
        "`two` cannot be written: a unit of several segments has no target to write in"
    );
}

#[test]
fn a_changed_text_changes_no_more_than_it_must() {
    let (_, dutch) = read(ONE);
    let mut hello = dutch[0].clone();
    hello.message = Message::new(Syntax::Plain, "Hallo & welkom <binnen>");
    assert_eq!(
        write(ONE, &[put("nl", &hello)]),
        ONE.replace("welkom</target>", "welkom &lt;binnen></target>")
    );
    let mut bye = dutch[1].clone();
    bye.message = Message::new(
        Syntax::Plain,
        "Klik <x id=\"1\"/> om <g id=\"2\">te gaan</g>",
    );
    assert_eq!(
        write(ONE, &[put("nl", &bye)]),
        ONE.replace(">weg te gaan<", ">te gaan<")
    );
    let english = with(
        entry("hello", "Hello & goodbye"),
        Some("On the first page.\nBe kind."),
        None,
    );
    assert_eq!(
        write(ONE, &[put("en", &english)]),
        ONE.replace("&amp; welcome", "&amp; goodbye")
    );
    let greater = ONE.replace("<source>New</source>", "<source>&gt;</source>");
    assert_eq!(
        write(&greater, &[put("en", &entry("new", "> <"))]),
        greater.replace("<source>&gt;</source>", "<source>&gt; &lt;</source>")
    );
    let crlf = ONE.replace('\n', "\r\n");
    assert_eq!(
        write(&crlf, &[put("en", &entry("new", "New\nline"))]),
        crlf.replace("<source>New</source>", "<source>New\r\nline</source>")
    );
}

#[test]
fn a_text_is_read_as_xml_reads_it() {
    let marked = ONE.replace(
        "<source>New</source>",
        "<source>N<!--c--><?p?><![CDATA[<&>]]>&#x263A;&apos;\r\nw</source>",
    );
    let (english, _) = read(&marked);
    let said = "N<!--c--><?p?><&>\u{263a}'\nw";
    assert_eq!(english[2], entry("new", said));
    // The comment, the instruction, the CDATA and the references are kept as
    // they are written.
    assert_eq!(
        write(
            &marked,
            &[put("en", &entry("new", &said.replace('w', "W")))]
        ),
        marked.replace("\nw</source>", "\nW</source>")
    );
}

/// `ONE` with the source of `new` written as `source`.
fn new_written(source: &str) -> String {
    ONE.replace(
        "<source>New</source>",
        &format!("<source>{source}</source>"),
    )
}

/// What the source of `new` says in `text`.
fn new_said(text: &str) -> String {
    let (english, _) = read(text);
    let new = english.iter().find(|entry| entry.key.as_str() == "new");
    new.map(|entry| entry.message.variants[0].text.clone())
        .unwrap_or_default()
}

#[test]
fn a_change_within_cdata_is_written_as_cdata_holds_it() {
    let cdata = new_written("<![CDATA[a<b]]>");
    let written = write(&cdata, &[put("en", &entry("new", "a<<b"))]);
    assert_eq!(written, new_written("<![CDATA[a<<b]]>"));
    // A line's end is the file's.
    let crlf = cdata.replace('\n', "\r\n");
    let written = write(&crlf, &[put("en", &entry("new", "a\n<b"))]);
    assert_eq!(written, crlf.replace("[a<b]", "[a\r\n<b]"));
}

#[test]
fn what_cdata_cannot_hold_is_written_as_text() {
    let cdata = new_written("<![CDATA[a<b]]>");
    // `]]>` would end the section, and `\r` is read as a line's end.
    for (said, written) in [
        ("a]]>b", "<![CDATA[a]]>]]&gt;<![CDATA[b]]>"),
        ("a\rb", "<![CDATA[a]]>&#13;<![CDATA[b]]>"),
        ("]]><b", "]]&gt;<![CDATA[<b]]>"),
        ("a<]]>", "<![CDATA[a<]]>]]&gt;"),
    ] {
        let changed = write(&cdata, &[put("en", &entry("new", said))]);
        assert_eq!(changed, new_written(written), "{said:?}");
        assert_eq!(new_said(&changed), said);
    }
    // Nor can a section hold `]]>` made with what is beside the change.
    let greater = new_written("<![CDATA[a>]]>");
    let changed = write(&greater, &[put("en", &entry("new", "a]]>"))]);
    assert_eq!(changed, new_written("<![CDATA[a]]>]]<![CDATA[>]]>"));
    assert_eq!(new_said(&changed), "a]]>");
}

#[test]
fn a_change_across_text_and_cdata_keeps_each_as_it_is() {
    let mixed = new_written("x<![CDATA[a<b]]>y");
    assert_eq!(new_said(&mixed), "xa<by");
    for (said, written) in [
        // From the text into the section, which is opened again.
        ("Q<by", "Q<![CDATA[<b]]>y"),
        // From the section into the text, which it is closed before.
        ("xa&", "x<![CDATA[a]]>&amp;"),
        // All the section holds, which it goes on holding.
        ("x&y", "x<![CDATA[&]]>y"),
        // The section and the text around it, which it goes with.
        ("Q", "Q"),
    ] {
        let changed = write(&mixed, &[put("en", &entry("new", said))]);
        assert_eq!(changed, new_written(written), "{said:?}");
        assert_eq!(new_said(&changed), said);
    }
    // Text beside a change makes no `]]>` with it.
    let brackets = new_written("]]a>");
    let changed = write(&brackets, &[put("en", &entry("new", "]]>"))]);
    assert_eq!(changed, new_written("]]&gt;"));
    assert_eq!(new_said(&changed), "]]>");
}

#[test]
fn whatever_is_written_is_read_back() {
    // A small, fixed source of numbers, so that a failure is found again.
    let mut state: u64 = 0x5eed_cdab_5eed_cdab;
    let mut below = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % bound as u64).expect("it fits")
    };
    let raw = [
        "a",
        "]",
        ">",
        "&amp;",
        "&lt;",
        "\n",
        "\r\n",
        "<![CDATA[a]]>",
    ];
    let held = ["a", "]", ">", "<", "&", "\n", "]]"];
    let said = ["a", "]", ">", "<", "&", "\n", "\r", "]]>", "<b>", "é"];
    let mut read = 0;
    for _ in 0..2000 {
        let mut source = String::new();
        for _ in 0..below(6) {
            if below(3) == 0 {
                let inside: String = (0..below(4)).map(|_| held[below(held.len())]).collect();
                source = source + "<![CDATA[" + &inside + "]]>";
            } else {
                source += raw[below(raw.len())];
            }
        }
        let text = new_written(&source);
        if read_as("nl", &text).is_err() {
            continue;
        }
        read += 1;
        let mut new = new_said(&text);
        for _ in 0..=below(3) {
            let at = new
                .char_indices()
                .map(|(at, _)| at)
                .nth(below(new.chars().count() + 1));
            let at = at.unwrap_or(new.len());
            if below(2) == 0 {
                new.insert_str(at, said[below(said.len())]);
            } else if let Some(char) = new.get(at..).and_then(|rest| rest.chars().next()) {
                new.replace_range(at..at + char.len_utf8(), "");
            }
        }
        if new.is_empty() {
            continue;
        }
        let changed = write_as("nl", &text, &[put("en", &entry("new", &new))])
            .unwrap_or_else(|error| panic!("{text:?} to {new:?}: {error}"));
        assert_eq!(new_said(&changed), new, "{text:?}");
    }
    assert!(read > 1000, "only {read} files were XML");
}

#[test]
fn elements_are_nested_no_deeper_than_the_stack_allows() {
    let nested = |depth: usize| {
        format!(
            "<xliff version=\"1.2\">{}<x/>{}</xliff>",
            "<a>".repeat(depth),
            "</a>".repeat(depth)
        )
    };
    // The root, 127 elements in it and an empty one in those: 129.
    let deepest = read_as("nl", &nested(127)).expect("it is deep enough");
    assert!(deepest.iter().all(|catalog| catalog.entries.is_empty()));
    for depth in [128, 1_000_000] {
        assert_eq!(
            read_as("nl", &nested(depth)).map_err(|error| error.to_string()),
            Err("line 1: elements are nested deeper than 129".to_owned())
        );
    }
}

#[test]
fn a_new_translation_is_put_after_its_source() {
    let new = with(entry("new", "Nieuw"), None, Some("approved"));
    assert_eq!(
        write(ONE, &[put("nl", &new)]),
        ONE.replace(
            "<source>New</source>",
            "<source>New</source>\n                <target state=\"final\">Nieuw</target>"
        )
    );
    assert_eq!(
        write(ONE, &[put("nl", &entry("empty", "Niets"))]),
        ONE.replace("<target/>", "<target>Niets</target>")
    );
    let bare = with(entry("bare", "Kaal"), None, Some("approved"));
    assert_eq!(
        write(TWO, &[put("nl", &bare)]),
        TWO.replace(
            "<segment>\n        <source>Bare</source>",
            "<segment state=\"final\">\n        <source>Bare</source>\n        <target>Kaal</target>"
        )
    );
    assert_eq!(
        refused(ONE, put("nl", &entry("other", "x"))),
        "`other` cannot be written: put its source first"
    );
    let sourceless = TWO.replace("<segment>\n        <source>Bare</source>\n", "<segment>\n");
    assert_eq!(
        refused(&sourceless, put("nl", &entry("bare", "x"))),
        "`bare` cannot be written: the unit has no source"
    );
}

#[test]
fn a_state_is_written_where_the_version_keeps_it() {
    let (_, dutch) = read(ONE);
    let state = |text: &str, entry: &Entry, state: &str| {
        write(
            text,
            &[put(
                "nl",
                &with(entry.clone(), entry.description.as_deref(), Some(state)),
            )],
        )
    };
    assert_eq!(state(ONE, &dutch[0], "machine"), ONE);
    assert_eq!(state(ONE, &dutch[0], "unknown"), ONE);
    assert_eq!(
        state(ONE, &dutch[0], "reviewed"),
        ONE.replace("needs-review-translation", "signed-off")
    );
    assert_eq!(
        state(ONE, &dutch[1], "outdated"),
        ONE.replace(
            "<target>Klik",
            "<target state=\"needs-review-translation\">Klik"
        )
    );
    let (_, dutch) = read(TWO);
    assert_eq!(
        state(TWO, &dutch[0], "approved"),
        TWO.replace("state=\"reviewed\"", "state=\"final\"")
    );
    assert_eq!(
        state(TWO, &dutch[1], "missing"),
        TWO.replace(
            "<segment id=\"s1\">",
            "<segment id=\"s1\" state=\"initial\">"
        )
    );
    let custom = ONE.replace("needs-review-translation", "x-mine");
    let mine = CatalogFiles {
        states: Some(StateMap::of(
            &[("x-mine", "draft")],
            &[("draft", &["x-mine"])],
        )),
        ..catalog("messages.{locale}.xlf")
    };
    let format = reef_formats::format(FormatId::Xliff).expect("it is a format");
    let read = file(&mine, "nl", &custom, |file| format.read(file)).expect("it is read");
    assert_eq!(read[1].entries[0].state, Some(State::new("draft")));
    let drafted = file(&mine, "nl", ONE, |file| {
        format.write(
            file,
            &[put(
                "nl",
                &with(
                    read[1].entries[0].clone(),
                    Some("On the first page.\nBe kind."),
                    Some("draft"),
                ),
            )],
        )
    });
    assert_eq!(drafted.as_deref(), Ok(custom.as_str()));
}

#[test]
fn notes_are_the_description() {
    let hello = |description: Option<&str>| {
        put(
            "en",
            &with(entry("hello", "Hello & welcome"), description, None),
        )
    };
    assert_eq!(
        write(ONE, &[hello(Some("Once."))]),
        ONE.replace("On the first page.", "Once.")
            .replace("\n                <note from=\"dev\">Be kind.</note>", "")
    );
    assert_eq!(
        write(ONE, &[hello(None)]),
        ONE.replace("\n                <note>On the first page.</note>", "")
            .replace("\n                <note from=\"dev\">Be kind.</note>", "")
    );
    // The first note says it already, and the others go.
    assert_eq!(
        write(ONE, &[hello(Some("On the first page."))]),
        ONE.replace("\n                <note from=\"dev\">Be kind.</note>", "")
    );
    let new = put("en", &with(entry("new", "New"), Some("Fresh."), None));
    assert_eq!(
        write(ONE, &[new]),
        ONE.replace(
            "<source>New</source>",
            "<source>New</source>\n                <note>Fresh.</note>"
        )
    );
    let bye = put(
        "en",
        &with(
            entry("bye", "Click <x id=\"1\"/> to <g id=\"2\">leave</g>"),
            Some("Bye."),
            None,
        ),
    );
    assert!(
        write(ONE, &[bye])
            .contains("weg te gaan</g></target>\n                    <note>Bye.</note>")
    );
    let empty = put("en", &with(entry("empty", "Empty"), Some("<b>"), None));
    assert!(write(ONE, &[empty]).contains("<target/>\n                <note>&lt;b></note>"));
    let alone = ONE.replace("<source>Empty</source>\n                ", "");
    let empty = put("nl", &with(entry("empty", "Niets"), Some("Alone."), None));
    assert!(
        write(&alone, &[empty])
            .contains("<target>Niets</target>\n                <note>Alone.</note>")
    );
    let note = ONE.replace("<note>On the first page.</note>", "<note/>");
    assert_eq!(
        write(&note, &[hello(Some("Now."))]),
        ONE.replace("<note>On the first page.</note>", "<note>Now.</note>")
            .replace("\n                <note from=\"dev\">Be kind.</note>", "")
    );
}

#[test]
fn notes_of_xliff_2_are_in_their_own_element() {
    let hello =
        |description: Option<&str>| put("en", &with(entry("hello", "Hello"), description, None));
    assert_eq!(
        write(TWO, &[hello(Some("Waves."))]),
        TWO.replace("Greets.", "Waves.")
    );
    assert_eq!(
        write(TWO, &[hello(None)]),
        TWO.replace(
            "\n      <notes>\n        <note>Greets.</note>\n      </notes>",
            ""
        )
    );
    let bare = put("en", &with(entry("bare", "Bare"), Some("Plain."), None));
    assert_eq!(
        write(TWO, std::slice::from_ref(&bare)),
        TWO.replace(
            "<unit id=\"bare\">\n      <segment>",
            "<unit id=\"bare\">\n      <notes>\n        <note>Plain.</note>\n      </notes>\n      <segment>"
        )
    );
    let holder = TWO.replace(
        "<unit id=\"bare\">\n",
        "<unit id=\"bare\">\n      <notes/>\n",
    );
    assert_eq!(
        write(&holder, &[bare]),
        TWO.replace(
            "<unit id=\"bare\">\n      <segment>",
            "<unit id=\"bare\">\n      <notes>\n        <note>Plain.</note>\n      </notes>\n      <segment>"
        )
    );
    let compact = r#"<xliff version="2.0"><file id="f"><unit id="a"><segment><source>A</source></segment></unit></file></xliff>"#;
    let described = put("en", &with(entry("a", "A"), Some("D"), None));
    assert_eq!(
        write(compact, &[described]),
        compact.replace(
            "<unit id=\"a\">",
            "<unit id=\"a\"><notes><note>D</note></notes>"
        )
    );
    // A file that indents nothing gives the note an indent of its own.
    let flat = "<xliff version=\"2.0\">\n<file id=\"f\">\n<unit id=\"a\">\n<segment><source>A</source></segment>\n</unit>\n</file>\n</xliff>";
    let described = put("en", &with(entry("a", "A"), Some("D"), None));
    assert_eq!(
        write(flat, &[described]),
        flat.replace(
            "<unit id=\"a\">",
            "<unit id=\"a\">\n<notes>\n  <note>D</note>\n</notes>"
        )
    );
    let holder = compact.replace("<unit id=\"a\">", "<unit id=\"a\"><notes></notes>");
    let described = put("en", &with(entry("a", "A"), Some("D"), None));
    assert_eq!(
        write(&holder, &[described]),
        compact.replace(
            "<unit id=\"a\">",
            "<unit id=\"a\"><notes><note>D</note></notes>"
        )
    );
}

#[test]
fn a_new_unit_is_written_as_the_others_are() {
    let new = with(entry("zzz", "Last & least"), Some("At the end."), None);
    let written = write(ONE, &[put("en", &new)]);
    let added = "            </trans-unit>\n            <trans-unit id=\"zzz\" resname=\"zzz\">\n                \
                 <source>Last &amp; least</source>\n                <note>At the end.</note>\n            \
                 </trans-unit>\n        </body>";
    assert!(written.contains(added), "{written}");
    assert_eq!(read(&written).0.last(), Some(&new));
    assert_eq!(write(&written, &[remove("en", "zzz")]), ONE);
    let plain = ONE.replace(" resname=\"hello\"", "");
    assert!(write(&plain, &[put("en", &entry("k", "K"))]).contains("<trans-unit id=\"k\">"));
    assert!(
        write(ONE, &[put("en", &entry("k\"", "K"))])
            .contains("<trans-unit id=\"k&quot;\" resname=\"k&quot;\">")
    );
    let written = write(
        TWO,
        &[put("en", &with(entry("new", "New"), Some("N."), None))],
    );
    let added = "    </unit>\n    <unit id=\"u2\" name=\"new\">\n      <notes>\n        <note>N.</note>\n      </notes>\n      \
                 <segment>\n        <source>New</source>\n      </segment>\n    </unit>\n    <unit>";
    assert!(written.contains(added), "{written}");
    let unnamed = TWO.replace(" name=\"hello\"", "");
    let token = write(&unnamed, &[put("en", &entry("new", "New"))]);
    assert!(token.contains("<unit id=\"new\">"), "{token}");
    let spaced = write(&unnamed, &[put("en", &entry("a key", "Spaced"))]);
    assert!(
        spaced.contains("<unit id=\"u2\" name=\"a key\">"),
        "{spaced}"
    );
    let occupied = TWO.replace("<unit id=\"bare\">", "<unit id=\"u2\">");
    let spaced = write(&occupied, &[put("en", &entry("a key", "Spaced"))]);
    assert!(
        spaced.contains("<unit id=\"u3\" name=\"a key\">"),
        "{spaced}"
    );
}

#[test]
fn a_new_unit_goes_after_the_only_one() {
    let one = r#"<xliff version="2.0"><file id="f"><unit id="u1" name="b"><segment><source>B</source></segment></unit></file></xliff>"#;
    assert_eq!(
        write(one, &[put("en", &entry("a", "A"))]),
        one.replace(
            "</file>",
            "<unit id=\"u2\" name=\"a\"><segment><source>A</source></segment></unit></file>"
        )
    );
}

#[test]
fn a_new_unit_goes_in_the_order_of_sorted_keys() {
    let sorted = "<xliff version=\"1.2\"><file><body>\n  <trans-unit id=\"a\"><source>A</source></trans-unit>\n  \
                  <trans-unit id=\"c\"><source>C</source></trans-unit>\n</body></file></xliff>";
    let written = write(sorted, &[put("en", &entry("b", "B"))]);
    assert_eq!(
        written,
        sorted.replace("\n  <trans-unit id=\"c\">", "\n  <trans-unit id=\"b\">\n    <source>B</source>\n  </trans-unit>\n  <trans-unit id=\"c\">")
    );
    assert_eq!(write(&written, &[remove("en", "b")]), sorted);
}

#[test]
fn a_new_file_takes_units() {
    let format = reef_formats::format(FormatId::Xliff).expect("it is a format");
    let empty = format.empty(&locale("en"), &locale("nl"));
    let written = write(
        &empty,
        &[put("en", &entry("a", "A")), put("nl", &entry("a", "Aa"))],
    );
    assert_eq!(
        written,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  \
         <file source-language=\"en\" target-language=\"nl\" datatype=\"plaintext\" original=\"file.ext\">\n    \
         <body>\n      <trans-unit id=\"a\">\n        <source>A</source>\n        <target>Aa</target>\n      \
         </trans-unit>\n    </body>\n  </file>\n</xliff>\n"
    );
    let two = "<xliff version=\"2.0\"><file id=\"f\"></file></xliff>";
    assert_eq!(
        write(two, &[put("en", &entry("a", "A"))]),
        "<xliff version=\"2.0\"><file id=\"f\"><unit id=\"a\"><segment><source>A</source></segment></unit></file></xliff>"
    );
    for nowhere in [
        "<xliff version=\"2.0\"/>",
        "<xliff version=\"2.0\"><file id=\"f\"/></xliff>",
    ] {
        assert_eq!(
            refused(nowhere, put("en", &entry("a", "A"))),
            "`a` cannot be written: the file has nowhere to put a unit"
        );
    }
}

#[test]
fn a_source_or_a_translation_is_taken_out() {
    assert_eq!(write(ONE, &[remove("nl", "nothing")]), ONE);
    let without = write(ONE, &[remove("nl", "hello")]);
    assert_eq!(
        without,
        ONE.replace("\n                <target state=\"needs-review-translation\">Hallo &amp; welkom</target>", "")
    );
    let sourceless = write(ONE, &[remove("en", "hello")]);
    assert_eq!(
        sourceless,
        ONE.replace("<source>Hello &amp; welcome</source>", "<source></source>")
    );
    assert_eq!(read(&sourceless).0.len(), 3);
    let gone = write(&sourceless, &[remove("nl", "hello")]);
    assert!(!gone.contains("resname=\"hello\""));
    assert!(!write(ONE, &[remove("en", "new")]).contains("id=\"new\""));
    let commented = ONE.replace(
        "<trans-unit id=\"new\">",
        "<!-- Said once. --><trans-unit id=\"new\">",
    );
    assert_eq!(
        write(&commented, &[remove("en", "new")]),
        commented.replace(
            "<trans-unit id=\"new\">\n                <source>New</source>\n            </trans-unit>",
            ""
        )
    );
    let english = write_as("en", ONE, &[remove("en", "hello")]).expect("it is written");
    assert!(!english.contains("resname=\"hello\""));
    let selfclosed = ONE.replace("<source>New</source>", "<source/>");
    assert!(
        read(&selfclosed)
            .0
            .iter()
            .all(|entry| entry.key.as_str() != "new")
    );
    let two = write(TWO, &[remove("nl", "two")]);
    assert!(
        !two.contains("Een.") && !two.contains("Twee.") && !two.contains("<target> "),
        "{two}"
    );
}

#[test]
fn what_a_unit_cannot_hold_is_refused() {
    let mut one = entry("hello", "x");
    one.message.variants[0].when = vec![reef_model::When::Plural("one".to_owned())];
    assert_eq!(
        refused(ONE, put("nl", &one)),
        "`hello` cannot be written: an XLIFF unit holds one text, without variants"
    );
    let mut plural = entry("hello", "x");
    plural.message.variants.push(Variant {
        when: vec![],
        text: "y".to_owned(),
    });
    assert_eq!(
        refused(ONE, put("nl", &plural)),
        "`hello` cannot be written: an XLIFF unit holds one text, without variants"
    );
    assert_eq!(
        refused(ONE, put("en", &plural)),
        "`hello` cannot be written: an XLIFF unit holds one text, without variants"
    );
    assert_eq!(
        refused(ONE, put("de", &entry("hello", "x"))),
        "`hello` cannot be written: it belongs in another file"
    );
    let alone = ONE.replace("<source>Empty</source>\n                ", "");
    assert_eq!(
        refused(&alone, put("en", &entry("empty", "x"))),
        "`empty` cannot be written: the unit has no source"
    );
    let english = write_as("en", ONE, &[put("nl", &entry("hello", "x"))]);
    assert_eq!(
        english.map_err(|error| error.to_string()),
        Err("`hello` cannot be written: it belongs in another file".to_owned())
    );
}

#[test]
fn what_xml_cannot_hold_is_refused() {
    // Written as it is or as a reference, no reader would take it.
    let bad = "a\u{1}b";
    let described = |key: &str, text: &str| with(entry(key, text), Some(bad), None);
    for (tag, entry) in [
        // In a text, a target and a source that are there.
        ("en", entry("new", bad)),
        ("nl", entry("hello", bad)),
        // In inline markup, which is kept as it is written.
        ("en", entry("new", "<x id=\"a\u{1}b\"/>")),
        // In an empty target, and one that is not there yet.
        ("nl", entry("empty", bad)),
        ("nl", entry("new", bad)),
        // In a note that is there, and one that is new.
        ("en", described("hello", "Hello & welcome")),
        ("en", described("new", "New")),
        // In a unit that is new: its text, its note and its key.
        ("en", entry("other", bad)),
        ("en", described("other", "Other")),
        ("en", entry(bad, "Other")),
    ] {
        assert_eq!(
            refused(ONE, put(tag, &entry)),
            format!(
                "`{}` cannot be written: U+0001 is a character XML cannot hold",
                entry.key
            ),
            "{entry:?}"
        );
    }
    // Nor does CDATA hold it.
    let cdata = new_written("<![CDATA[a<b]]>");
    assert_eq!(
        refused(&cdata, put("en", &entry("new", "a\u{ffff}<b"))),
        "`new` cannot be written: U+FFFF is a character XML cannot hold"
    );
    // Nor do the notes of XLIFF 2.
    let holder = TWO.replace(
        "<unit id=\"bare\">\n",
        "<unit id=\"bare\">\n      <notes/>\n",
    );
    for text in [TWO, &holder] {
        assert_eq!(
            refused(text, put("en", &described("bare", "Bare"))),
            "`bare` cannot be written: U+0001 is a character XML cannot hold"
        );
    }
}

#[test]
fn a_state_xml_cannot_hold_is_refused() {
    let bad = "x-\u{b}";
    let mine = CatalogFiles {
        states: Some(StateMap::of(&[], &[("draft", &[bad])])),
        ..catalog("messages.{locale}.xlf")
    };
    let format = reef_formats::format(FormatId::Xliff).expect("it is a format");
    let (_, dutch) = read(ONE);
    let draft = |entry: &Entry| with(entry.clone(), entry.description.as_deref(), Some("draft"));
    // In a state that is there, one that is not, and a new target's.
    for entry in [&dutch[0], &dutch[1], &entry("new", "Nieuw")] {
        let written = file(&mine, "nl", ONE, |file| {
            format.write(file, &[put("nl", &draft(entry))])
        });
        assert_eq!(
            written.map_err(|error| error.to_string()),
            Err(format!(
                "`{}` cannot be written: U+000B is a character XML cannot hold",
                entry.key
            ))
        );
    }
}

#[test]
fn what_is_no_xliff_is_an_error() {
    let cases = [
        ("<root/>", "line 1: the root is not `xliff`"),
        (
            "<xliff/>",
            "line 1: the file does not say its XLIFF version",
        ),
        ("<xliff version=\"3.0\"/>", "line 1: XLIFF 3.0 is not read"),
        (
            "<xliff version=\"1.2\">",
            "line 1: the text ends with an element open",
        ),
        // Nothing a document type declares is expanded.
        (
            "<!DOCTYPE xliff [<!ENTITY e \"x\">]><xliff version=\"1.2\"/>",
            "line 1: a document type is not read",
        ),
        (
            "<xliff version=\"1.2\">&e;</xliff>",
            "line 1: an entity is not one of the five XML defines",
        ),
    ];
    for (text, error) in cases {
        assert_eq!(
            read_as("nl", text).map_err(|error| error.to_string()),
            Err(error.to_owned())
        );
        assert_eq!(
            write_as("nl", text, &[]).map_err(|error| error.to_string()),
            Err(error.to_owned())
        );
    }
}
