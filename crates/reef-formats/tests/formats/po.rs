use reef_formats::{Change, Error, File, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, State, StateMap, Syntax,
    Variant, When,
};

use crate::golden;

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Po,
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
    golden::check(&catalog("**/locale/{locale}/LC_MESSAGES/*.po"));
}

fn locale(tag: &str) -> Locale {
    tag.parse().expect("it is a tag")
}

/// What `then` answers for the file `po/<name>.po`, in a project whose source
/// is English.
fn file<T>(catalog: &CatalogFiles, name: &str, text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: locale("en"),
        locales: vec![locale("nl"), locale("ru"), locale("fr"), locale("sr-Latn")],
        catalogs: vec![],
        roots: vec![],
    };
    let places = places(&project, catalog, &[format!("po/{name}.po")]);
    then(&File {
        files: catalog,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn read_as(name: &str, text: &str) -> Vec<Entry> {
    let format = reef_formats::format(FormatId::Po).expect("it is a format");
    let catalogs = file(&catalog("po/{locale}.po"), name, text, |file| {
        format.read(file)
    })
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(catalogs.len(), 1);
    catalogs
        .into_iter()
        .flat_map(|catalog| catalog.entries)
        .collect()
}

fn read(text: &str) -> Vec<Entry> {
    read_as("nl", text)
}

fn write_as(name: &str, text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::Po).expect("it is a format");
    file(&catalog("po/{locale}.po"), name, text, |file| {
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

fn put(entry: &Entry) -> Change {
    Change::Put {
        locale: locale("nl"),
        entry: entry.clone(),
    }
}

fn plural(key: &str, texts: &[(&str, &str)]) -> Entry {
    Entry {
        message: Message {
            syntax: Syntax::Plain,
            variants: texts
                .iter()
                .map(|(name, text)| Variant {
                    when: vec![When::Plural((*name).to_owned())],
                    text: (*text).to_owned(),
                })
                .collect(),
        },
        ..entry(key, "")
    }
}

const DUTCH: &str = r#"# A translator's note on the file.
msgid ""
msgstr ""
"Language: nl\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

#. The code's note.
#: src/a.c:1 src/b.c:2
#, c-format
msgid "Hello"
msgstr "Hallo"

# Use the polite form.
#, fuzzy
msgctxt "menu"
msgid "Open"
msgstr ""
"Open"
"maken"

msgid "file"
msgid_plural "files"
msgstr[0] "bestand"
msgstr[1] "bestanden"

msgid "Untranslated"
msgstr ""

#~ msgid "Gone"
#~ msgstr "Weg"
"#;

#[test]
fn a_message_says_its_key_text_comments_and_state() {
    let hello = Entry {
        description: Some("The code's note.".to_owned()),
        references: vec!["src/a.c:1".to_owned(), "src/b.c:2".to_owned()],
        state: Some(State::new("approved")),
        ..entry("Hello", "Hallo")
    };
    let open = Entry {
        description: Some("Use the polite form.".to_owned()),
        state: Some(State::new("machine")),
        ..entry("menu\u{4}Open", "Openmaken")
    };
    let file = Entry {
        state: Some(State::new("approved")),
        ..plural("file", &[("one", "bestand"), ("other", "bestanden")])
    };
    assert_eq!(read(DUTCH), [hello, open, file]);
}

fn approved(entry: Entry) -> Entry {
    Entry {
        state: Some(State::new("approved")),
        ..entry
    }
}

#[test]
fn a_file_has_one_catalog_and_its_first_message_of_a_key() {
    let format = reef_formats::format(FormatId::Po).expect("it is a format");
    let text = "msgid \"x\"\nmsgstr \"\"\n\nmsgid \"x\"\nmsgstr \"y\"\n\n\
                msgid \"a\"\nmsgstr \"b\"\n\nmsgid \"a\"\nmsgstr \"c\"\n";
    let catalogs = file(&catalog("po/{locale}.po"), "nl", text, |file| {
        format.read(file)
    });
    assert_eq!(
        catalogs,
        Ok(vec![Catalog {
            path: "po/nl.po".to_owned(),
            locale: locale("nl"),
            namespace: None,
            entries: vec![approved(entry("a", "b"))],
        }])
    );
}

#[test]
fn the_source_language_says_its_msgid_where_it_has_no_msgstr() {
    let text = "msgid \"Hello\"\nmsgstr \"\"\n\nmsgid \"Bye\"\nmsgstr \"Goodbye\"\n\n\
                msgid \"file\"\nmsgid_plural \"files\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n";
    let file = plural("file", &[("one", "file"), ("other", "files")]);
    assert_eq!(
        read_as("en", text),
        [
            entry("Hello", "Hello"),
            approved(entry("Bye", "Goodbye")),
            file.clone()
        ]
    );
    let en = |changes: &[Change]| write_as("en", text, changes).expect("it is written");
    let english = |entry: &Entry| Change::Put {
        locale: locale("en"),
        entry: Entry {
            state: Some(State::new("machine")),
            ..entry.clone()
        },
    };
    // The text the msgid says changes nothing, not even the state.
    assert_eq!(
        en(&[english(&entry("Hello", "Hello")), english(&file)]),
        text
    );
    assert_eq!(
        en(&[english(&entry("Hello", "Hi"))]),
        text.replacen(
            "msgid \"Hello\"\nmsgstr \"\"",
            "#, fuzzy\nmsgid \"Hello\"\nmsgstr \"Hi\"",
            1
        )
    );
    let other = plural("file", &[("one", "one file"), ("other", "files")]);
    assert_eq!(
        en(&[Change::Put {
            locale: locale("en"),
            entry: other
        }]),
        text.replace(
            "msgstr[0] \"\"\nmsgstr[1] \"\"",
            "msgstr[0] \"one file\"\nmsgstr[1] \"files\""
        )
    );
    let files = plural("files", &[("one", "a file"), ("other", "many files")]);
    let file_text = "\n#, fuzzy\nmsgid \"files\"\nmsgid_plural \"many files\"\n\
                     msgstr[0] \"a file\"\nmsgstr[1] \"many files\"\n";
    assert_eq!(en(&[english(&files)]), text.to_owned() + file_text);
    let same = plural("files", &[("one", "files"), ("other", "many files")]);
    let same_text =
        "\nmsgid \"files\"\nmsgid_plural \"many files\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n";
    assert_eq!(en(&[english(&same)]), text.to_owned() + same_text);
    // A new message says its msgid where it can.
    let added = en(&[
        english(&entry("New", "New")),
        english(&entry("Old", "Older")),
    ]);
    assert_eq!(
        added,
        text.to_owned()
            + "\nmsgid \"New\"\nmsgstr \"\"\n\n#, fuzzy\nmsgid \"Old\"\nmsgstr \"Older\"\n"
    );
}

#[test]
fn a_changed_text_changes_no_more_than_it_must() {
    let changed = write(
        DUTCH,
        &[put(&Entry {
            description: Some("Use the polite form.".to_owned()),
            state: Some(State::new("machine")),
            ..entry("menu\u{4}Open", "Openmaken!")
        })],
    );
    assert_eq!(
        changed,
        DUTCH.replace(
            "\"maken\"\n\nmsgid \"file\"",
            "\"maken!\"\n\nmsgid \"file\""
        )
    );
    let escaped = write(
        DUTCH,
        &[put(&approved(Entry {
            description: Some("The code's note.".to_owned()),
            references: vec!["src/a.c:1".to_owned(), "src/b.c:2".to_owned()],
            ..entry("Hello", "Ha\"l\tlo\n")
        }))],
    );
    assert_eq!(
        escaped,
        DUTCH.replace("msgstr \"Hallo\"", "msgstr \"Ha\\\"l\\tlo\\n\"")
    );
    assert_eq!(
        read(&escaped)[0].message,
        Message::new(Syntax::Plain, "Ha\"l\tlo\n")
    );
}

#[test]
fn every_plural_form_is_written_in_its_msgstr() {
    let file = |texts: &[(&str, &str)]| put(&approved(plural("file", texts)));
    let changed = write(
        DUTCH,
        &[file(&[("one", "bestand"), ("other", "bestandjes")])],
    );
    assert_eq!(changed, DUTCH.replace("\"bestanden\"", "\"bestandjes\""));
    let without = write(DUTCH, &[file(&[("one", "bestand")])]);
    assert_eq!(without, DUTCH.replace("\"bestanden\"", "\"\""));
    let russian = "msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=3; plural=(n%10==1 && \
                   n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);\\n\"\n\n\
                   msgid \"file\"\nmsgid_plural \"files\"\nmsgstr[0] \"файл\"\nmsgstr[1] \"файла\"\n";
    let entry = Entry {
        state: None,
        ..plural(
            "file",
            &[("one", "файл"), ("few", "файла"), ("many", "файлов")],
        )
    };
    let change = Change::Put {
        locale: locale("ru"),
        entry: entry.clone(),
    };
    let written = write_as("ru", russian, &[change]).expect("it is written");
    let third = "msgstr[1] \"файла\"\nmsgstr[2] \"файлов\"\n";
    assert_eq!(written, russian.replace("msgstr[1] \"файла\"\n", third));
    assert_eq!(read_as("ru", &written), [approved(entry)]);
}

#[test]
fn a_plural_form_the_file_has_no_msgstr_for_is_refused_or_left() {
    let french = "msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=2; plural=(n > 1);\\n\"\n\n\
                  msgid \"file\"\nmsgid_plural \"files\"\nmsgstr[0] \"fichier\"\nmsgstr[1] \"fichiers\"\n";
    let put = |texts: &[(&str, &str)]| Change::Put {
        locale: locale("fr"),
        entry: plural("file", texts),
    };
    let many = [
        ("one", "fichier"),
        ("many", "de fichiers"),
        ("other", "fichiers"),
    ];
    assert_eq!(write_as("fr", french, &[put(&many)]).as_deref(), Ok(french));
    assert_eq!(
        write_as("fr", french, &[put(&[("two", "x")])]).map_err(|error| error.to_string()),
        Err("`file` cannot be written: the file has no plural form for it".to_owned())
    );
    let numbered = french.replace("(n > 1)", "n");
    let form = |form: &str, text: &str| Variant {
        when: vec![When::Is {
            what: "msgstr".to_owned(),
            value: form.to_owned(),
        }],
        text: text.to_owned(),
    };
    let entries = read_as("fr", &numbered);
    assert_eq!(
        entries[0].message.variants,
        [form("0", "fichier"), form("1", "fichiers")]
    );
    let mut third = entries[0].clone();
    third.message.variants.push(form("5", "x"));
    let change = Change::Put {
        locale: locale("fr"),
        entry: third,
    };
    assert_eq!(
        write_as("fr", &numbered, &[change]).map_err(|error| error.to_string()),
        Err("`file` cannot be written: the file has no plural form for it".to_owned())
    );
}

#[test]
fn a_form_more_than_the_header_says_is_written_where_it_was_read() {
    // The header lost its rule, and the message kept its three forms.
    let file = "msgid \"\"\nmsgstr \"\"\n\"Language: fr\\n\"\n\n\
                msgid \"file\"\nmsgid_plural \"files\"\nmsgstr[0] \"fichier\"\n\
                msgstr[1] \"de fichiers\"\nmsgstr[2] \"fichiers\"\n";
    let mut entry = read_as("fr", file)[0].clone();
    let put = |entry: &Entry| Change::Put {
        locale: locale("fr"),
        entry: entry.clone(),
    };
    assert_eq!(write_as("fr", file, &[put(&entry)]).as_deref(), Ok(file));
    entry.message.variants[2].text = "dossiers".to_owned();
    let written = write_as("fr", file, &[put(&entry)]).expect("it is written");
    assert_eq!(written, file.replace("\"fichiers\"", "\"dossiers\""));
}

#[test]
fn a_form_the_file_lacks_is_added_once_there_is_something_to_say() {
    let lacking = DUTCH.replace("msgstr[1] \"bestanden\"\n", "");
    assert_ne!(lacking, DUTCH);
    let put = |texts: &[(&str, &str)]| put(&approved(plural("file", texts)));
    assert_eq!(write(&lacking, &[put(&[("one", "bestand")])]), lacking);
    let both = [("one", "bestand"), ("other", "bestanden")];
    assert_eq!(write(&lacking, &[put(&both)]), DUTCH);
    // One before it is written empty, or the forms would be told wrong.
    let russian = "msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=3; plural=(n%10==1 && \
                   n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);\\n\"\n\n\
                   msgid \"file\"\nmsgid_plural \"files\"\nmsgstr[0] \"файл\"\n";
    let change = Change::Put {
        locale: locale("ru"),
        entry: plural("file", &[("one", "файл"), ("many", "файлов")]),
    };
    let written = write_as("ru", russian, &[change]).expect("it is written");
    assert_eq!(
        written,
        format!("{russian}msgstr[1] \"\"\nmsgstr[2] \"файлов\"\n")
    );
}

#[test]
fn a_message_keeps_to_having_plural_forms_or_not() {
    assert_eq!(
        refused(DUTCH, put(&plural("Hello", &[("one", "a")]))),
        "`Hello` cannot be written: a PO message without plural forms has one text"
    );
    assert_eq!(
        refused(DUTCH, put(&entry("file", "a"))),
        "`file` cannot be written: the file has no plural form for it"
    );
}

#[test]
fn a_description_is_the_codes_comments_or_else_the_translators() {
    let hello = |description: Option<&str>| {
        put(&approved(Entry {
            description: description.map(str::to_owned),
            references: vec!["src/a.c:1".to_owned(), "src/b.c:2".to_owned()],
            ..entry("Hello", "Hallo")
        }))
    };
    assert_eq!(
        write(DUTCH, &[hello(Some("One\n\nTwo"))]),
        DUTCH.replace("#. The code's note.\n", "#. One\n#.\n#. Two\n")
    );
    assert_eq!(
        write(DUTCH, &[hello(None)]),
        DUTCH.replace("#. The code's note.\n", "")
    );
    let open = |description: &str| {
        put(&Entry {
            description: Some(description.to_owned()),
            state: Some(State::new("machine")),
            ..entry("menu\u{4}Open", "Openmaken")
        })
    };
    assert_eq!(
        write(DUTCH, &[open("Be polite.")]),
        DUTCH.replace("# Use the polite form.", "# Be polite.")
    );
    let plain = "msgid \"a\"\nmsgstr \"b\"\n";
    let described = Entry {
        description: Some("New.".to_owned()),
        ..approved(entry("a", "b"))
    };
    assert_eq!(
        write(plain, &[put(&described)]),
        "#. New.\nmsgid \"a\"\nmsgstr \"b\"\n"
    );
    let two = "#. One\n#: x\n#. Two\nmsgid \"a\"\nmsgstr \"b\"\n";
    assert_eq!(
        write(
            two,
            &[put(&Entry {
                references: vec!["x".to_owned()],
                ..described
            })]
        ),
        "#. New.\n#: x\nmsgid \"a\"\nmsgstr \"b\"\n"
    );
}

#[test]
fn messages_need_no_line_between_them() {
    let text = "msgid \"a\"\nmsgstr \"b\"\nmsgctxt \"c\"\nmsgid \"d\"\nmsgstr \"e\"\n\
                msgid \"f\"\nmsgstr \"g\"\n";
    let keys: Vec<String> = (read(text).iter())
        .map(|entry| entry.key.as_str().to_owned())
        .collect();
    assert_eq!(keys, ["a", "c\u{4}d", "f"]);
    assert_eq!(
        write(text, &[put(&approved(entry("a", "h")))]),
        text.replace("\"b\"", "\"h\"")
    );
}

#[test]
fn references_are_written_as_the_file_writes_them() {
    let refer = |references: &[&str]| {
        put(&approved(Entry {
            references: references
                .iter()
                .map(|reference| (*reference).to_owned())
                .collect(),
            ..entry("a", "b")
        }))
    };
    let single = "#: x.c:1\nmsgid \"a\"\nmsgstr \"b\"\n";
    assert_eq!(
        write(single, &[refer(&["y.c:2", "z.c:3"])]),
        "#: y.c:2\n#: z.c:3\nmsgid \"a\"\nmsgstr \"b\"\n"
    );
    // After what gettext writes before them, and before what it writes after.
    let between = "# Mine\n#. Note\n#, c-format\nmsgid \"a\"\nmsgstr \"b\"\n";
    let written = write(
        between,
        &[put(&approved(Entry {
            description: Some("Note".to_owned()),
            references: vec!["x.c:1".to_owned()],
            ..entry("a", "b")
        }))],
    );
    assert_eq!(written, between.replace("#, c", "#: x.c:1\n#, c"));
    let plain = "#, c-format\nmsgid \"a\"\nmsgstr \"b\"\n";
    let long: Vec<String> = (0..12).map(|n| format!("src/file{n}.c:{n}")).collect();
    let long: Vec<&str> = long.iter().map(String::as_str).collect();
    let written = write(plain, &[refer(&long)]);
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(
        lines[0],
        "#: src/file0.c:0 src/file1.c:1 src/file2.c:2 src/file3.c:3 src/file4.c:4"
    );
    assert!(lines.iter().all(|line| line.len() <= 79));
    assert_eq!(read(&written)[0].references, long);
    assert_eq!(write(single, &[refer(&[])]), "msgid \"a\"\nmsgstr \"b\"\n");
}

#[test]
fn a_state_is_written_as_the_fuzzy_flag() {
    let state = |text: &str, state: &str| {
        write(
            text,
            &[put(&Entry {
                state: Some(State::new(state)),
                ..entry("a", "b")
            })],
        )
    };
    let plain = "msgid \"a\"\nmsgstr \"b\"\n";
    assert_eq!(
        state(plain, "machine"),
        "#, fuzzy\nmsgid \"a\"\nmsgstr \"b\"\n"
    );
    assert_eq!(state(plain, "approved"), plain);
    assert_eq!(state(plain, "done"), plain);
    assert_eq!(state(plain, "unknown"), plain);
    let flagged = "#, c-format\nmsgid \"a\"\nmsgstr \"b\"\n";
    assert_eq!(
        state(flagged, "outdated"),
        "#, fuzzy, c-format\nmsgid \"a\"\nmsgstr \"b\"\n"
    );
    let fuzzy = "#, fuzzy, c-format\n#, fuzzy\nmsgid \"a\"\nmsgstr \"b\"\n";
    assert_eq!(state(fuzzy, "reviewed"), flagged);
    let apart = "#, c-format\n#, fuzzy\nmsgid \"a\"\nmsgstr \"b\"\n";
    assert_eq!(state(apart, "approved"), flagged);
    assert_eq!(state(fuzzy, "machine"), fuzzy);
    let own = catalog("po/{locale}.po");
    let mine = CatalogFiles {
        states: Some(StateMap::of(
            &[("fuzzy", "draft")],
            &[("draft", &["fuzzy"])],
        )),
        ..own
    };
    let format = reef_formats::format(FormatId::Po).expect("it is a format");
    let read = file(&mine, "nl", fuzzy, |file| format.read(file)).expect("it is read");
    assert_eq!(read[0].entries[0].state, Some(State::new("draft")));
    let untranslated = "msgid \"a\"\nmsgstr \"\"\n";
    assert_eq!(
        state(untranslated, "machine"),
        "#, fuzzy\nmsgid \"a\"\nmsgstr \"b\"\n"
    );
}

#[test]
fn a_new_message_is_written_as_the_others_are() {
    let new = Entry {
        description: Some("Said once.".to_owned()),
        references: vec!["src/c.c:3".to_owned()],
        state: Some(State::new("machine")),
        ..entry("ctx\u{4}New", "Nieuw")
    };
    let written = write(DUTCH, &[put(&new)]);
    let added = "msgstr[1] \"bestanden\"\n\nmsgid \"Untranslated\"\nmsgstr \"\"\n\n\
                 #. Said once.\n#: src/c.c:3\n#, fuzzy\nmsgctxt \"ctx\"\nmsgid \"New\"\nmsgstr \"Nieuw\"\n\n#~";
    assert!(written.contains(added), "{written}");
    assert_eq!(read(&written).last(), Some(&new));
    let lines = write(DUTCH, &[put(&approved(entry("Lines", "Een\nTwee\n")))]);
    assert!(
        lines.contains("msgid \"Lines\"\nmsgstr \"\"\n\"Een\\n\"\n\"Twee\\n\"\n\n#~"),
        "{lines}"
    );
    let one_line = "msgid \"a\"\nmsgstr \"b\"\n";
    assert_eq!(
        write(one_line, &[put(&approved(entry("c", "d\ne")))]),
        "msgid \"a\"\nmsgstr \"b\"\n\nmsgid \"c\"\nmsgstr \"d\\ne\"\n"
    );
}

#[test]
fn a_new_message_goes_in_the_order_of_sorted_keys() {
    let sorted =
        "msgid \"\"\nmsgstr \"\"\n\nmsgid \"a\"\nmsgstr \"1\"\n\nmsgid \"c\"\nmsgstr \"3\"\n";
    assert_eq!(
        write(sorted, &[put(&entry("b", "2"))]),
        "msgid \"\"\nmsgstr \"\"\n\nmsgid \"a\"\nmsgstr \"1\"\n\nmsgid \"b\"\nmsgstr \"2\"\n\nmsgid \"c\"\nmsgstr \"3\"\n"
    );
    let first = "msgid \"b\"\nmsgstr \"2\"\n\nmsgid \"c\"\nmsgstr \"3\"\n";
    let written = write(first, &[put(&entry("a", "1"))]);
    assert_eq!(written, "msgid \"a\"\nmsgstr \"1\"\n\n".to_owned() + first);
    assert_eq!(write(&written, &[remove("a")]), first);
    let crlf = "msgid \"b\"\r\nmsgstr \"2\"\r\n";
    assert_eq!(
        write(crlf, &[put(&entry("a", "1"))]),
        "msgid \"b\"\r\nmsgstr \"2\"\r\n\r\nmsgid \"a\"\r\nmsgstr \"1\"\r\n"
    );
}

#[test]
fn a_new_file_starts_with_its_header() {
    let format = reef_formats::format(FormatId::Po).expect("it is a format");
    let empty = format.empty(&locale("en"), &locale("sr-Latn"));
    assert_eq!(
        empty,
        "msgid \"\"\nmsgstr \"\"\n\"Language: sr@latin\\n\"\n\"MIME-Version: 1.0\\n\"\n\
         \"Content-Type: text/plain; charset=UTF-8\\n\"\n\"Content-Transfer-Encoding: 8bit\\n\"\n\
         \"Plural-Forms: nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && \
         (n%100<12 || n%100>14) ? 1 : 2);\\n\"\n"
    );
    let klingon = format.empty(&locale("en"), &locale("tlh"));
    assert!(!klingon.contains("Plural-Forms"));
    let new = plural(
        "file",
        &[("one", "файл"), ("few", "файла"), ("many", "файлов")],
    );
    let source = Change::Put {
        locale: locale("en"),
        entry: plural("file", &[("one", "file"), ("other", "files")]),
    };
    let target = Change::Put {
        locale: locale("ru"),
        entry: new.clone(),
    };
    let russian = format.empty(&locale("en"), &locale("ru"));
    let written = write_as("ru", &russian, &[source, target]).expect("it is written");
    let added = "\n\nmsgid \"file\"\nmsgid_plural \"files\"\nmsgstr[0] \"файл\"\n\
                 msgstr[1] \"файла\"\nmsgstr[2] \"файлов\"\n";
    assert!(written.ends_with(added), "{written}");
    assert_eq!(read_as("ru", &written), [approved(new)]);
    assert_eq!(
        write("", &[put(&entry("a", "b"))]),
        "msgid \"a\"\nmsgstr \"b\"\n"
    );
    let obsolete = "#~ msgid \"x\"\n#~ msgstr \"y\"\n";
    assert_eq!(
        write(obsolete, &[put(&entry("a", "b"))]),
        "msgid \"a\"\nmsgstr \"b\"\n\n".to_owned() + obsolete
    );
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: locale("nl"),
        key: Key::new(key),
    }
}

#[test]
fn a_source_text_is_its_key_and_its_msgid_plural() {
    let source = |entry: Entry| Change::Put {
        locale: locale("en"),
        entry,
    };
    let refused = |change: Change| refused(DUTCH, change);
    assert_eq!(write(DUTCH, &[source(entry("Hello", "Hello"))]), DUTCH);
    assert_eq!(
        write(
            DUTCH,
            &[source(plural(
                "file",
                &[("one", "file"), ("other", "many files")]
            ))]
        ),
        DUTCH.replace("msgid_plural \"files\"", "msgid_plural \"many files\"")
    );
    assert_eq!(
        refused(source(entry("Hello", "Hi"))),
        "`Hello` cannot be written: its source text is its key, `msgid`, in a PO file"
    );
    assert_eq!(
        refused(source(plural(
            "file",
            &[("one", "a file"), ("other", "files")]
        ))),
        "`file` cannot be written: its source text is its key, `msgid`, in a PO file"
    );
    assert_eq!(
        refused(source(plural("file", &[("one", "file")]))),
        "`file` cannot be written: a message with plural forms has none for `other`"
    );
    assert_eq!(
        refused(source(plural(
            "Hello",
            &[("one", "Hello"), ("other", "Hellos")]
        ))),
        "`Hello` cannot be written: its plural forms cannot change in a PO file"
    );
    let new = write(DUTCH, &[source(entry("Bye", "Bye"))]);
    assert!(
        new.contains("msgstr \"\"\n\nmsgid \"Bye\"\nmsgstr \"\"\n\n#~"),
        "{new}"
    );
    assert_eq!(read(&new).len(), 3);
    assert_eq!(
        refused(put(&plural("Bye", &[("one", "Doei"), ("other", "Doeis")]))),
        "`Bye` cannot be written: put its source first, for its `msgid_plural`"
    );
    assert_eq!(
        refused(put(&entry("", "x"))),
        "`` cannot be written: an empty msgid is the header's"
    );
}

#[test]
fn a_message_is_taken_out_with_the_blank_lines_before_it() {
    assert_eq!(write(DUTCH, &[remove("Nothing")]), DUTCH);
    assert_eq!(
        write(DUTCH, &[remove("menu\u{4}Open")]),
        DUTCH.replace(
            "\n\n# Use the polite form.\n#, fuzzy\nmsgctxt \"menu\"\nmsgid \"Open\"\nmsgstr \"\"\n\"Open\"\n\"maken\"",
            ""
        )
    );
    let english = Change::Remove {
        locale: locale("en"),
        key: Key::new("Hello"),
    };
    assert!(!write(DUTCH, &[english]).contains("Hallo"));
    let first = "msgid \"a\"\nmsgstr \"b\"\n\n\nmsgid \"c\"\nmsgstr \"d\"\n";
    assert_eq!(write(first, &[remove("a")]), "msgid \"c\"\nmsgstr \"d\"\n");
    assert_eq!(write("msgid \"a\"\nmsgstr \"b\"\n", &[remove("a")]), "");
    let german = Change::Remove {
        locale: locale("de"),
        key: Key::new("Hello"),
    };
    assert_eq!(
        refused(DUTCH, german),
        "`Hello` cannot be written: it belongs in another file"
    );
}

#[test]
fn what_is_no_po_is_an_error() {
    let cases = [
        ("msgid \"a\"\n", "line 1: a `msgid` has no `msgstr`"),
        ("msgctxt \"a\"\n", "line 1: a `msgctxt` has no `msgid`"),
        (
            "msgctxt \"a\"\nmsgctxt \"b\"\n",
            "line 1: a `msgctxt` has no `msgid`",
        ),
        ("\"a\"\n", "line 1: a string follows no keyword"),
        ("msgstr \"a\"\n", "line 1: `msgstr` is not where it can be"),
        (
            "msgid \"a\"\nmsgstr \"b\"\nmsgstr \"c\"\n",
            "line 3: `msgstr` is not where it can be",
        ),
        (
            "msgid \"a\"\nmsgstr[0] \"b\"\n",
            "line 2: `msgstr[0]` is not where it can be",
        ),
        (
            "msgid \"a\"\nmsgid_plural \"b\"\nmsgstr[1] \"c\"\n",
            "line 3: `msgstr[1]` is not where it can be",
        ),
        (
            "msgid \"a\"\nmsgstr \"b\"\nmsgid_plural \"c\"\n",
            "line 3: `msgid_plural` is not where it can be",
        ),
        ("msgid\n", "line 1: a keyword has no string"),
        ("msgid a\n", "line 1: a keyword has no string"),
        ("msgid \"a\n", "line 1: a string has no end"),
        (
            "msgid \"\\q\"\n",
            "line 1: a string has an escape gettext does not know",
        ),
        ("msgid \"a\" b\n", "line 1: there is more after a string"),
        (
            "#~ msgid \"a\"\n\"b\"\n",
            "line 2: a string follows no keyword",
        ),
        ("hello\n", "line 1: a keyword has no string"),
    ];
    for (text, error) in cases {
        assert_eq!(
            write_as("nl", text, &[]).map_err(|error| error.to_string()),
            Err(error.to_owned()),
            "{text}"
        );
    }
}

#[test]
fn obsolete_messages_and_lone_comments_are_kept_as_they_are() {
    let text = "# lone\n\n#, fuzzy\n#~ msgid \"a\"\n#~ msgstr \"b\"\n# after\nmsgid \"c\"\n\
                msgstr \"d\"\n#~ msgid \"e\"\n#~ msgstr \"f\"\n   msgid \"g\"\n\tmsgstr \"h\"\n";
    let entries = read(text);
    assert_eq!(
        entries,
        [
            approved(Entry {
                description: Some("after".to_owned()),
                ..entry("c", "d")
            }),
            approved(entry("g", "h"))
        ]
    );
    assert_eq!(write(text, &[remove("x")]), text);
}

#[test]
fn a_format_says_how_its_states_are_mapped() {
    let states = |format| reef_formats::format(format).and_then(reef_formats::Format::states);
    let po = states(FormatId::Po).expect("PO keeps states");
    assert_eq!(po.read("fuzzy"), Some(&State::new("machine")));
    let xliff = states(FormatId::Xliff).expect("XLIFF keeps states");
    assert_eq!(xliff.read("signed-off"), Some(&State::new("reviewed")));
    assert_eq!(states(FormatId::IcuJson), None);
}
