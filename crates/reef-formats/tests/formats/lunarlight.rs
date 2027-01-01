//! `lunarlight`: a crate's own messages, read with the English beside them.

use reef_formats::{Change, Error, File, Format, Order, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Message, Project, State, StateMap, Syntax,
    Variant, When,
};

use crate::golden;

mod library;

const DIRECTORY: &str = "crates/door/messages";

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Lunarlight,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Mf2,
        states: None,
        front_matter: vec![],
        namespace: None,
    }
}

#[test]
fn made_up_files_are_kept() {
    golden::check(&catalog("*/messages/{locale}.toml"));
}

#[test]
#[ignore = "it reads a project's own files: `just corpus <directory>`"]
fn a_projects_own_files_are_kept() {
    golden::elsewhere(&[catalog("crates/*/messages/{locale}.toml")]);
}

const SETTINGS: &str = "prefix = \"door\"\n";
const ENGLISH: &str = r#"[kind.shut]
note = "On the door."
message = "the door is shut"

[kind.moved]
note = "On the door."
message = "the shop moved"

[kind.lock]
note = "What the lock says."
message = "{$who} of {$list} said: {$why}"
arguments.who = { kind = "text", shown = "public", holds = "name" }
arguments.list = { kind = "whole", shown = "public" }
arguments.why = { kind = "text", shown = "private", holds = "words" }
"#;
const DUTCH: &str = r#"# Dutch.

[kind.shut]
message = "de deur is dicht" # as on the door
state = "reviewed"
source = "f0a15e8a15f44809"

[kind.moved]
message = "de zaak is weg"
state = "reviewed"
source = "852a5b1bc700f8c3"
"#;

/// What `then` answers for the file `name` of the crate, which holds `text`,
/// with `beside` as the files beside it.
fn with<T>(
    name: &str,
    text: &str,
    beside: &[(&str, &str)],
    then: impl FnOnce(&dyn Format, &File<'_>) -> T,
) -> T {
    let files = catalog("crates/*/messages/{locale}.toml");
    with_files(&files, name, text, beside, then)
}

/// [`with`], of a catalog that `reef.toml` says more of.
fn with_files<T>(
    files: &CatalogFiles,
    name: &str,
    text: &str,
    beside: &[(&str, &str)],
    then: impl FnOnce(&dyn Format, &File<'_>) -> T,
) -> T {
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: vec!["nl".parse().expect("it is a tag")],
        catalogs: vec![],
        roots: vec![],
    };
    let format = reef_formats::format(FormatId::Lunarlight).expect("it is a format");
    let mut place = places(&project, files, &[format!("{DIRECTORY}/{name}")]).remove(0);
    for (name, text) in beside {
        place.hold(format!("{DIRECTORY}/{name}"), *text);
    }
    let file = File {
        files,
        place: &place,
        source: &project.source,
        text,
    };
    then(format, &file)
}

const BESIDE: &[(&str, &str)] = &[("catalog.toml", SETTINGS), ("en.toml", ENGLISH)];

fn read(name: &str, text: &str) -> Result<Vec<Catalog>, Error> {
    with(name, text, BESIDE, |format, file| format.read(file))
}

fn write(text: &str, changes: &[Change]) -> Result<String, Error> {
    with("nl.toml", text, BESIDE, |format, file| {
        format.write(file, changes)
    })
}

fn entry(key: &str, text: &str, state: Option<&str>) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Mf2, text),
        description: None,
        state: state.map(State::new),
        references: Vec::new(),
    }
}

fn put(key: &str, text: &str, state: Option<&str>) -> Change {
    Change::Put {
        locale: "nl".parse().expect("it is a tag"),
        entry: entry(key, text, state),
    }
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: "nl".parse().expect("it is a tag"),
        key: Key::new(key),
    }
}

#[test]
fn the_english_is_told_with_its_note_and_what_each_argument_is() {
    let read = read("en.toml", ENGLISH).expect("it is read").remove(0);
    assert_eq!(read.path, "crates/door/messages/en.toml");
    let told: Vec<(&str, Option<&str>)> = read
        .entries
        .iter()
        .map(|entry| (entry.key.as_str(), entry.description.as_deref()))
        .collect();
    assert_eq!(
        told,
        [
            ("door.kind.shut", Some("On the door.")),
            ("door.kind.moved", Some("On the door.")),
            (
                "door.kind.lock",
                Some(
                    "What the lock says.\n\
                     {$who}: text, a name, which is the same in every language\n\
                     {$list}: whole\n\
                     {$why}: text, the words of somebody else, after a colon or in quotes, kept from some readers"
                )
            ),
        ]
    );
}

#[test]
fn a_translation_of_older_words_is_outdated_whatever_its_file_says() {
    let read = read("nl.toml", DUTCH).expect("it is read").remove(0);
    assert_eq!(
        read.entries,
        [
            entry("door.kind.shut", "de deur is dicht", Some("approved")),
            entry("door.kind.moved", "de zaak is weg", Some("outdated")),
        ]
    );
    let draft = DUTCH.replacen("reviewed", "draft", 1);
    let read = self::read("nl.toml", &draft).expect("it is read").remove(0);
    assert_eq!(read.entries[0].state, Some(State::new("machine")));
}

#[test]
fn a_text_that_is_put_is_made_from_the_english_of_now() {
    for (state, word) in [
        ("machine", "draft"),
        ("reviewed", "reviewed"),
        ("approved", "reviewed"),
    ] {
        assert_eq!(
            write(
                DUTCH,
                &[put("door.kind.moved", "de winkel is verhuisd", Some(state))]
            ),
            Ok(DUTCH
                .replace("de zaak is weg", "de winkel is verhuisd")
                .replace(
                    "reviewed\"\nsource = \"852a5b1bc700f8c3",
                    &format!("{word}\"\nsource = \"c87a6959acb30269")
                )),
            "{state}"
        );
    }
    // Approving the text that is there says it is one of the English of now.
    assert_eq!(
        write(
            DUTCH,
            &[put("door.kind.moved", "de zaak is weg", Some("approved"))]
        ),
        Ok(DUTCH.replace("852a5b1bc700f8c3", "c87a6959acb30269"))
    );
}

#[test]
fn a_text_of_several_lines_stays_on_them() {
    let over = "[kind.shut]\nmessage = \"\"\"\n.input {$n :integer}\n.match $n\n\
                * {{dicht}}\"\"\"\nstate = \"reviewed\"\nsource = \"f0a15e8a15f44809\"\n";
    let text = ".input {$n :integer}\n.match $n\n* {{gesloten}}";
    let after = write(over, &[put("door.kind.shut", text, None)]).expect("it is written");
    let wanted = over
        .replace("dicht", "gesloten")
        .replace("reviewed", "draft");
    assert_eq!(after, wanted);
}

#[test]
fn what_is_still_outdated_keeps_what_it_was_made_from() {
    assert_eq!(
        write(
            DUTCH,
            &[put(
                "door.kind.moved",
                "de zaak is hier weg",
                Some("outdated")
            )]
        ),
        Ok(DUTCH.replace("de zaak is weg", "de zaak is hier weg"))
    );
    assert_eq!(
        write(DUTCH, &[put("door.kind.moved", "de zaak is weg", None)]),
        Ok(DUTCH.to_owned())
    );
    // Of a new one nobody knows what it was made from.
    let written = write("", &[put("door.kind.shut", "dicht", Some("outdated"))]).expect("it is");
    assert!(
        written.ends_with("state = \"draft\"\nsource = \"0000000000000000\"\n"),
        "{written}"
    );
    let back = read("nl.toml", &written).expect("it is read").remove(0);
    assert_eq!(
        back.entries,
        [entry("door.kind.shut", "dicht", Some("outdated"))]
    );
}

#[test]
fn a_text_nobody_gave_a_state_is_a_draft() {
    assert_eq!(
        write(DUTCH, &[put("door.kind.shut", "gesloten", None)]),
        Ok(DUTCH
            .replace("de deur is dicht", "gesloten")
            .replacen("reviewed", "draft", 1))
    );
}

#[test]
fn a_draft_a_project_counts_as_reviewed_stays_one_until_its_english_changes() {
    let mut files = catalog("crates/*/messages/{locale}.toml");
    files.states = Some(StateMap::of(
        &[("draft", "reviewed"), ("stale", "outdated")],
        &[("reviewed", &["reviewed"])],
    ));
    let put = |text: &str, key: &str, message: &str| {
        let changes = [put(key, message, Some("reviewed"))];
        with_files(&files, "nl.toml", text, BESIDE, |format, file| {
            format.write(file, &changes)
        })
    };
    let drafts = DUTCH.replace("\"reviewed\"", "\"draft\"");
    assert_eq!(
        put(&drafts, "door.kind.shut", "de deur is dicht"),
        Ok(drafts.clone())
    );
    assert_eq!(
        put(&drafts, "door.kind.moved", "de zaak is weg"),
        Ok(drafts.replace(
            "draft\"\nsource = \"852a5b1bc700f8c3",
            "reviewed\"\nsource = \"c87a6959acb30269"
        ))
    );
}

#[test]
fn its_states_are_mapped_to_the_workflows() {
    let format = reef_formats::format(FormatId::Lunarlight).expect("it is a format");
    let states = format.states().expect("it keeps states");
    let read = ["draft", "reviewed", "stale", "x"].map(|native| states.read(native).cloned());
    let expected = ["machine", "approved", "outdated"].map(|state| Some(State::new(state)));
    assert_eq!(read[..3], expected);
    assert_eq!(read[3], None);
}

#[test]
fn a_new_message_goes_where_the_english_has_it() {
    let changes = [put("door.kind.moved", "verhuisd", Some("machine"))];
    let keys = ["door.kind.shut", "door.kind.moved", "door.kind.lock"].map(Key::new);
    for end in ["\n", "\r\n"] {
        let text = r#"[kind.shut]
message = "dicht"
state = "draft"
source = "f0a15e8a15f44809"

[kind.lock]
message = "x"
state = "draft"
source = "0"
"#
        .replace('\n', end);
        let written = with("nl.toml", &text, BESIDE, |format, file| {
            format.write_in(file, &changes, Order::of(&keys))
        });
        let new = "\n[kind.moved]\nmessage = \"verhuisd\"\nstate = \"draft\"\nsource = \"c87a6959acb30269\"\n";
        let at = text
            .find(&format!("{end}[kind.lock]"))
            .expect("it is there");
        let expected = format!("{}{}{}", &text[..at], new.replace('\n', end), &text[at..]);
        assert_eq!(written, Ok(expected));
    }
}

#[test]
fn a_new_file_takes_messages_and_a_message_is_taken_out() {
    let start = with("en.toml", ENGLISH, BESIDE, |format, file| {
        format.start(file, &"nl".parse().expect("it is a tag"))
    });
    assert_eq!(start, "");
    let new = write(&start, &[put("door.kind.shut", "dicht", Some("machine"))]);
    let new = new.expect("it is written");
    assert_eq!(
        new,
        "[kind.shut]\nmessage = \"dicht\"\nstate = \"draft\"\nsource = \"f0a15e8a15f44809\"\n"
    );
    let left = write(
        DUTCH,
        &[remove("door.kind.moved"), remove("door.none"), remove("x")],
    );
    let left = left.expect("it is written");
    assert!(
        left.starts_with("# Dutch.\n\n[kind.shut]\n") && !left.contains("moved"),
        "{left}"
    );
}

#[test]
fn what_the_catalog_cannot_hold_is_refused() {
    let refused = |change: Change| {
        write(DUTCH, &[change])
            .expect_err("it is refused")
            .to_string()
    };
    let Change::Put {
        locale,
        entry: mut two,
    } = put("door.kind.shut", "x", None)
    else {
        panic!("it is put");
    };
    two.message.variants.push(Variant {
        when: vec![],
        text: "y".to_owned(),
    });
    let mut when = two.clone();
    when.message.variants.pop();
    when.message.variants[0].when = vec![When::Plural("one".to_owned())];
    let several = "`door.kind.shut` cannot be written: a message of MessageFormat 2 keeps its variants in its text";
    assert_eq!(
        refused(Change::Put {
            locale: locale.clone(),
            entry: two
        }),
        several
    );
    assert_eq!(
        refused(Change::Put {
            locale,
            entry: when
        }),
        several
    );
    for key in ["door.kind.none", "kind.shut", "lamp.kind.shut"] {
        assert_eq!(
            refused(put(key, "x", None)),
            format!("`{key}` cannot be written: the catalog has no such message in English")
        );
    }
    let german = Change::Remove {
        locale: "de".parse().expect("it is a tag"),
        key: Key::new("door.kind.shut"),
    };
    assert_eq!(
        refused(german),
        "`door.kind.shut` cannot be written: it belongs in another file"
    );
    let english = with("en.toml", ENGLISH, BESIDE, |format, file| {
        format.write(file, &[])
    });
    assert_eq!(english, Err(Error::ReadOnly));
}

#[test]
fn a_text_that_makes_the_file_longer_than_it_is_read_is_refused() {
    let long = "x".repeat(1 << 20);
    let error = write(DUTCH, &[put("door.kind.shut", &long, Some("machine"))]);
    let error = error.expect_err("it is refused").to_string();
    assert!(
        error.starts_with("`door.kind.shut` cannot be written: "),
        "{error}"
    );
}

#[test]
fn a_file_is_not_read_without_those_beside_it() {
    let said = |text: &str, beside: &[(&str, &str)]| {
        let read = with("nl.toml", text, beside, |format, file| format.read(file));
        read.expect_err("it is not read").to_string()
    };
    assert_eq!(
        said(DUTCH, &BESIDE[..1]),
        "it is read with `crates/door/messages/en.toml`, and that is not there"
    );
    assert_eq!(
        said(DUTCH, &BESIDE[1..]),
        "it is read with `crates/door/messages/catalog.toml`, and that is not there"
    );
    let wrong = said(DUTCH, &[BESIDE[0], ("en.toml", "[a]\nmessage = \"b\"\n")]);
    assert!(
        wrong.starts_with(
            "it is read with `crates/door/messages/en.toml`, and that cannot be read: en.toml:"
        ),
        "{wrong}"
    );
    let own = said(&DUTCH.replacen("\"reviewed\"", "\"perhaps\"", 1), BESIDE);
    assert!(own.starts_with("line 5: `kind.shut.state`: "), "{own}");
    let broken = said("[a", BESIDE);
    assert!(broken.starts_with("line 1: "), "{broken}");
}

#[test]
fn the_files_beside_it_are_those_of_its_directory() {
    let beside = |name: &str| with(name, "", &[], |format, file| format.beside(file.place));
    let settings = "crates/door/messages/catalog.toml";
    assert_eq!(
        beside("nl.toml"),
        [settings, "crates/door/messages/en.toml"]
    );
    assert_eq!(beside("en.toml"), [settings]);
}

#[test]
fn a_file_of_most_formats_is_read_by_itself() {
    let format = reef_formats::format(FormatId::Po).expect("it is a format");
    let beside = with("nl.toml", "", &[], |_, file| format.beside(file.place));
    assert_eq!(beside, Vec::<String>::new());
}
