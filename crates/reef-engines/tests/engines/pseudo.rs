//! The test language of a project, as `reef pseudo` makes it: beside each
//! source catalog, never over a translation, and nowhere else.

use lunarlight_files::{Below, Files, FilesError, FilesErrorKind, Kept};
use lunarlight_testkit::FakeFiles;
use reef_engines::project::{self, Asked, Note, Pseudo, RECORD, Unmade};

use super::*;
use crate::project::{clock, files, read};

const LARAVEL: &str = "[[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n";
const JSON: &str = "[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n";

fn below(path: &str) -> Below {
    Below::new(path).unwrap()
}

fn put(files: &FakeFiles, path: &str, text: &str) {
    now(files.write(&below(path), text.as_bytes().to_vec(), Kept::SHARED)).unwrap();
}

fn text(files: &FakeFiles, path: &str) -> String {
    let bytes = now(files.read(&below(path), 1 << 20)).unwrap();
    String::from_utf8(bytes.unwrap_or_else(|| panic!("{path} is there"))).unwrap()
}

/// The paths of `files` as every command is given them.
fn listed(config: &Config, files: &FakeFiles) -> Vec<String> {
    let held = |path: &str| now(files.read(&below(path), 1 << 20)).unwrap();
    project::untested(config, files.paths(), &held)
}

fn made(config: &Config, files: &FakeFiles, remove: bool) -> Result<Pseudo, Unmade> {
    let paths = listed(config, files);
    let whole = project::Project {
        config,
        files,
        paths: &paths,
        code: None,
    };
    now(project::pseudo(&whole, remove, &clock()))
}

/// What was made of `files` by `config`, and written.
fn wrote(config: &Config, files: &FakeFiles) -> Pseudo {
    let made = made(config, files, false).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(now(made.clone().write(files)), []);
    made
}

/// The one catalog made of the source `text` at `path`, in `format`, whose
/// catalogs are at `pattern`.
fn one(format: &str, pattern: &str, path: &str, text: &str) -> (String, String) {
    let config = read(&format!(
        "[[catalog]]\nformat = \"{format}\"\npath = \"{pattern}\"\n"
    ));
    let made = wrote(&config, &files(&[(path, text)]));
    assert_eq!(
        (made.notes.as_slice(), made.passed.as_slice()),
        (&[][..], &[][..])
    );
    let [file] = made.files.as_slice() else {
        panic!("one file: {:?}", made.files)
    };
    let after = String::from_utf8(file.after.clone()).unwrap();
    (file.path.clone(), after)
}

#[test]
fn a_catalog_is_written_beside_each_source_and_again_changes_nothing() {
    let config = read(&format!("{LARAVEL}{JSON}"));
    let source = "<?php\n\nreturn [\n    'pay' => 'Pay :amount',\n    'none' => '',\n    \
                  'apples' => 'One apple|:count apples',\n];\n";
    let project = files(&[
        ("lang/en/shop.php", source),
        (
            "lang/nl/shop.php",
            "<?php\n\nreturn ['pay' => 'Betaal :amount'];\n",
        ),
        ("lang/en.json", "{\n    \"Save\": \"Save\"\n}\n"),
    ]);
    let first = wrote(&config, &project);
    assert!(first.is_first());
    assert_eq!((first.files.len(), first.same, first.messages), (2, 0, 3));
    assert_eq!(
        first.ignored,
        [
            "/lang/en_XA.json",
            "/lang/en_XA/*.php",
            "/.reef/pseudo.json"
        ]
    );
    let shop = text(&project, "lang/en_XA/shop.php");
    assert!(shop.contains("'[Þáý~~ :amount]'"), "{shop}");
    assert!(
        shop.contains("'{1} [Öñé áþþļé~~~~]|[0,*] [:count áþþļéš~~~]'"),
        "{shop}"
    );
    assert!(!shop.contains("none"), "{shop}");
    assert_eq!(
        text(&project, "lang/en_XA.json"),
        "{\n  \"Save\": \"[Šáṽé~~]\"\n}\n"
    );

    let again = made(&config, &project, false).unwrap();
    assert!(!again.is_first());
    assert_eq!((again.files.len(), again.same, again.gone.len()), (0, 2, 0));
    let before = project.writes(&below(RECORD));
    assert_eq!(now(again.write(&project)), []);
    assert_eq!(project.writes(&below(RECORD)), before);

    // A changed source changes its own message alone.
    put(&project, "lang/en/shop.php", &source.replace("Pay", "Send"));
    let changed = wrote(&config, &project);
    assert_eq!((changed.files.len(), changed.same), (1, 1));
    assert_eq!(
        text(&project, "lang/en_XA/shop.php"),
        shop.replace("[Þáý~~ :amount]", "[Šéñð~~ :amount]")
    );
}

#[test]
fn each_format_has_its_own_file_and_its_own_placeholders() {
    let (path, after) = one(
        "i18next",
        "web/{locale}.json",
        "web/en.json",
        "{\"a\": \"Hi {{name}}, $t(b)\", \"n_one\": \"{{count}} day\", \"n_other\": \"{{count}} days\"}\n",
    );
    assert_eq!(path, "web/en-XA.json");
    assert!(
        after.contains("{{name}}") && after.contains("$t(b)"),
        "{after}"
    );
    assert!(
        after.contains("\"n_one\"") && after.contains("\"n_other\""),
        "{after}"
    );

    let (path, after) = one(
        "android",
        "res/values-{locale}/strings.xml\"\nsource = \"res/values/strings.xml",
        "res/values/strings.xml",
        "<resources>\n    <string name=\"a\">Hi %1$s, it\\'s <b>you</b></string>\n</resources>\n",
    );
    assert_eq!(path, "res/values-en-rXA/strings.xml");
    assert!(after.contains("%1$s") && after.contains("<b>"), "{after}");

    let (path, after) = one(
        "po",
        "po/{locale}.po",
        "po/en.po",
        "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
         msgid \"Hi %(name)s\"\nmsgstr \"Hi %(name)s\"\n",
    );
    assert_eq!(path, "po/en_XA.po");
    assert!(after.contains("msgid \"Hi %(name)s\""), "{after}");
    assert!(after.contains("msgstr \"[Ĥí~ %(name)s]\""), "{after}");

    let (_, after) = one(
        "icu-json",
        "m/{locale}.json",
        "m/en.json",
        "{\"n\": \"{n, plural, one {# day} other {# days}}\"}\n",
    );
    assert!(
        after.contains("[{n, plural, one {# ðáý~~} other {# ðáýš~~}}]"),
        "{after}"
    );

    // Its source is kept beside each translation.
    let (_, after) = one(
        "xliff",
        "x/{locale}.xlf",
        "x/en.xlf",
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <xliff xmlns=\"urn:oasis:names:tc:xliff:document:1.2\" version=\"1.2\">\n    \
         <file source-language=\"en\" datatype=\"plaintext\" original=\"app\">\n        <body>\n            \
         <trans-unit id=\"a\">\n                <source>Save</source>\n            </trans-unit>\n        \
         </body>\n    </file>\n</xliff>\n",
    );
    assert!(after.contains("<source>Save</source>"), "{after}");
    assert!(after.contains("[Šáṽé~~]</target>"), "{after}");

    let (path, after) = one(
        "markdown",
        "docs/{locale}/*.md",
        "docs/en/a.md",
        "# Start\n\nSee [the guide](../b.md) and `run`.\n",
    );
    assert_eq!(path, "docs/en-XA/a.md");
    assert!(
        after.contains("](../b.md)") && after.contains("`run`"),
        "{after}"
    );
}

#[test]
fn a_file_reef_did_not_write_is_never_written_over() {
    let config = read(&format!("{LARAVEL}{JSON}"));
    let english = "{\"Save\": \"Save\"}\n";
    let mine = "{\"Save\": \"Mine\"}\n";
    let project = files(&[
        ("lang/en.json", english),
        ("lang/en/a.php", "<?php\n\nreturn ['a' => 'A day'];\n"),
        ("lang/en_XA.json", mine),
    ]);
    let refused = made(&config, &project, false).unwrap_err();
    assert_eq!(refused, Unmade::Taken(vec!["lang/en_XA.json".to_owned()]));
    assert_eq!(
        refused.to_string(),
        "nothing is written, as these files are not as `reef pseudo` wrote them, and may be \
         translations: lang/en_XA.json; give the test language another tag, with `locale` in \
         `[pseudo]`, or remove them"
    );

    // Nor one of its own that somebody changed, when it is to be removed too.
    now(project.remove(&below("lang/en_XA.json"))).unwrap();
    wrote(&config, &project);
    put(&project, "lang/en_XA.json", mine);
    assert!(matches!(
        made(&config, &project, false),
        Err(Unmade::Taken(_))
    ));
    let removed = made(&config, &project, true).unwrap();
    let left = Note {
        path: "lang/en_XA.json".to_owned(),
        what: "it is no longer written, and is left, as it is not as `reef pseudo` wrote it"
            .to_owned(),
    };
    assert_eq!(removed.notes, [left]);
    assert_eq!(removed.gone.len(), 1);
    assert_eq!(now(removed.write(&project)), []);
    assert_eq!(
        project.paths(),
        ["lang/en/a.php", "lang/en.json", "lang/en_XA.json"]
    );
    assert_eq!(text(&project, "lang/en_XA.json"), mine);
}

#[test]
fn a_file_without_a_source_and_one_of_another_tag_are_removed() {
    let config = read(JSON);
    let other = read(&format!("{JSON}[pseudo]\nlocale = \"en-XB\"\n"));
    let project = files(&[("lang/en.json", "{\"Save\": \"Save\"}\n")]);
    wrote(&config, &project);
    // To every command it is no file of the project, by either tag.
    assert_eq!(
        listed(&config, &project),
        [".reef/pseudo.json", "lang/en.json"]
    );
    assert_eq!(
        listed(&other, &project),
        [".reef/pseudo.json", "lang/en.json"]
    );
    let moved = wrote(&other, &project);
    assert_eq!(moved.gone.len(), 1);
    assert_eq!(
        project.paths(),
        [".reef/pseudo.json", "lang/en.json", "lang/en_XB.json"]
    );
    now(project.remove(&below("lang/en_XB.json"))).unwrap();
    now(project.remove(&below("lang/en.json"))).unwrap();
    let nothing = wrote(&other, &project);
    assert_eq!((nothing.files.len(), nothing.gone.len()), (0, 0));
    assert_eq!(nothing.notes, []);
    assert_eq!(project.paths(), [""; 0]);
}

#[test]
fn a_document_of_the_test_language_is_no_source_of_the_project() {
    let config = read(
        "[[catalog]]\nformat = \"markdown\"\npath = \"i18n/{locale}/**/*.md\"\nsource = \"**/*.md\"\n",
    );
    let project = files(&[
        ("docs/a.md", "# Start here\n"),
        ("i18n/nl/docs/a.md", "# Begin hier\n"),
    ]);
    // Nor is a translation one of the test language.
    assert_eq!(wrote(&config, &project).files.len(), 1);
    assert_eq!(
        text(&project, "i18n/en-XA/docs/a.md"),
        "# [Šţáŕţ ĥéŕé~~~~]\n"
    );
    let paths = listed(&config, &project);
    let whole = project::Project {
        config: &config,
        files: &project,
        paths: &paths,
        code: None,
    };
    let gathered = now(project::gather(&whole, &Asked::default(), &clock())).unwrap();
    let sources: Vec<&str> = gathered
        .sources
        .iter()
        .map(|one| one.path.as_str())
        .collect();
    assert_eq!(sources, ["docs/a.md"]);
}

#[test]
fn the_test_language_is_no_language_to_ask_for() {
    let config = read(JSON);
    let asked = Asked {
        locales: vec![locale("en-XA")],
        ..Asked::default()
    };
    assert_eq!(
        asked.narrow(&config).unwrap_err(),
        "`en-XA` is the test language, which `reef pseudo` writes and nobody translates; name one \
         of the languages of `locales` in reef.toml"
    );
}

#[test]
fn what_cannot_be_written_is_passed_over_and_named() {
    let config = read(
        "[[catalog]]\nformat = \"icu-json\"\npath = \"m/{locale}.json\"\n\
         [[catalog]]\nformat = \"xcstrings\"\npath = \"App.xcstrings\"\n\
         [[catalog]]\nformat = \"strings\"\npath = \"{locale}.lproj/a.strings\"\n\
         [[catalog]]\nformat = \"fastlane\"\npath = \"fastlane/metadata/{locale}/*.txt\"\n\
         [[catalog]]\nformat = \"lunarlight\"\npath = \"messages/{locale}.toml\"\n\
         [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n",
    );
    let project = files(&[
        ("m/en.json", "{\"a\": \"{n, plural\", \"b\": \"Yes\"}\n"),
        ("lang/en.json", "["),
    ]);
    let made = wrote(&config, &project);
    let [passed] = made.passed.as_slice() else {
        panic!("one message: {:?}", made.passed)
    };
    assert_eq!(
        (passed.path.as_str(), passed.key.as_str()),
        ("m/en-XA.json", "a")
    );
    assert_eq!(made.messages, 1);
    assert_eq!(
        text(&project, "m/en-XA.json"),
        "{\n  \"b\": \"[Ýéš~~]\"\n}\n"
    );
    let noted: Vec<&str> = made.notes.iter().map(|note| note.path.as_str()).collect();
    assert_eq!(
        noted,
        [
            "lang/en.json",
            "App.xcstrings",
            "{locale}.lproj/a.strings",
            "fastlane/metadata/{locale}/*.txt",
            "messages/{locale}.toml"
        ]
    );
}

#[test]
fn a_plural_of_laravel_is_written_by_its_counts() {
    // Laravel has no plurals for a tag it does not know, and shows its first.
    for (source, written) in [
        ("a day|:n days", "{1} [á ðáý~~]|[0,*] [:n ðáýš~~]"),
        (
            "a day|:n days|{0} none",
            "{0} [ñöñé~~]|{1} [á ðáý~~]|[0,*] [:n ðáýš~~]",
        ),
        ("{0} none|a day|:n days", "{0} [ñöñé~~]|[0,*] [á ðáý~~]"),
        ("{0} none|[1,*] :n days", "{0} [ñöñé~~]|[1,*] [:n ðáýš~~]"),
    ] {
        let source = format!("<?php\n\nreturn ['n' => '{source}'];\n");
        let (_, after) = one(
            "laravel-php",
            "lang/{locale}/*.php",
            "lang/en/a.php",
            &source,
        );
        assert!(
            after.contains(&format!("'{written}'")),
            "{written}: {after}"
        );
    }
    // A language with one form for all has one text, for every count.
    let japanese = format!("[project]\nsource = \"ja\"\n{LARAVEL}");
    let config = reef_config::read("reef.toml", &japanese).unwrap();
    let project = files(&[("lang/ja/a.php", "<?php\n\nreturn ['n' => ':n a|:n b'];\n")]);
    wrote(&config, &project);
    let after = text(&project, "lang/ja_XA/a.php");
    assert!(after.contains("'[:n á~]'"), "{after}");
}

#[test]
fn a_message_its_file_cannot_hold_is_left_out_and_the_others_are_written() {
    // In these brackets, a paragraph is an item of a list.
    let config = read(
        "[[catalog]]\nformat = \"markdown\"\npath = \"docs/{locale}/*.md\"\n\
         [pseudo]\nbrackets = [\"- \", \"\"]\n",
    );
    let project = files(&[("docs/en/a.md", "# Start\n\nRead this.\n")]);
    let made = wrote(&config, &project);
    let keys: Vec<&str> = made
        .passed
        .iter()
        .map(|passed| passed.key.as_str())
        .collect();
    assert_eq!(keys, ["1.1"]);
    assert_eq!(made.messages, 1);
    let after = text(&project, "docs/en-XA/a.md");
    assert!(
        after.contains("Šţáŕţ") && after.contains("\n\nRead this.\n"),
        "{after}"
    );
}

#[test]
fn a_catalog_that_cannot_be_written_is_passed_over() {
    let mut config = read(
        "[[catalog]]\nformat = \"laravel-json\"\npath = \"flat/*/{locale}.json\"\n\
         source = \"src/**/en.json\"\n\
         [[catalog]]\nformat = \"strings\"\npath = \"{locale}.lproj/a.strings\"\n",
    );
    // Which `reef.toml` may not say.
    config.pseudo.formats.push(FormatId::Strings);
    let project = files(&[
        ("src/a/b/en.json", "{\"a\": \"b\"}\n"),
        ("en.lproj/a.strings", "\"a\" = \"b\";\n"),
    ]);
    let made = wrote(&config, &project);
    assert_eq!(made.files, []);
    let noted: Vec<String> = made
        .notes
        .iter()
        .map(|note| format!("{}: {}", note.path, note.what))
        .collect();
    let unwritten = "no test language can be made of it: Reef reads this kind of file, and does \
                     not write it";
    assert!(
        noted.contains(&format!("en.lproj/a.strings: {unwritten}")),
        "{noted:?}"
    );
    let placeless = "src/a/b/en.json: it has no place for `en-XA` beside it";
    assert!(noted.iter().any(|note| note == placeless), "{noted:?}");
}

#[test]
fn a_file_two_sources_lead_to_is_the_first_ones_as_a_translation_is() {
    let config = read(
        "[[catalog]]\nformat = \"laravel-json\"\npath = \"out/{locale}.json\"\n\
         source = \"src/*/en.json\"\n",
    );
    let project = files(&[
        ("src/a/en.json", "{\"a\": \"First\"}\n"),
        ("src/b/en.json", "{\"a\": \"Second\"}\n"),
    ]);
    assert_eq!(wrote(&config, &project).files.len(), 1);
    let after = text(&project, "out/en_XA.json");
    assert!(after.contains("Ƒíŕšţ"), "{after}");
}

#[test]
fn only_the_formats_it_is_set_to_are_written() {
    let config = read(&format!(
        "{LARAVEL}{JSON}[pseudo]\nformats = [\"laravel-json\"]\n"
    ));
    let project = files(&[
        ("lang/en.json", "{\"Save\": \"Save\"}\n"),
        ("lang/en/a.php", "<?php\n\nreturn ['a' => 'A day'];\n"),
    ]);
    let made = wrote(&config, &project);
    assert_eq!(made.files.len(), 1);
    assert_eq!(made.files[0].path, "lang/en_XA.json");
}

#[test]
fn a_record_that_does_not_read_stops_it() {
    let config = read(JSON);
    let project = files(&[("lang/en.json", "{}"), (RECORD, "[")]);
    let said = made(&config, &project, false).unwrap_err().to_string();
    assert!(
        said.starts_with(".reef/pseudo.json: it cannot be read: "),
        "{said}"
    );
    assert!(
        said.ends_with(
            "; remove it and the files of the test language, and run `reef pseudo` again"
        ),
        "{said}"
    );
    let refused = FilesError::new(FilesErrorKind::Refused, &below(RECORD), "Permission denied");
    let project = files(&[("lang/en.json", "{}")]);
    let paths = project.paths();
    let whole = project::Project {
        config: &config,
        files: &project,
        paths: &paths,
        code: None,
    };
    project.fail_next(refused.clone());
    let unread = now(project::pseudo(&whole, false, &clock())).unwrap_err();
    assert_eq!(
        unread.to_string(),
        format!("{RECORD}: it cannot be read: {refused}")
    );
}

#[test]
fn a_file_that_changed_since_is_left_and_not_recorded_as_written() {
    let config = read(JSON);
    let project = files(&[("lang/en.json", "{\"Save\": \"Save\"}\n")]);
    let ready = made(&config, &project, false).unwrap();
    put(&project, "lang/en_XA.json", "{\"Save\": \"Mine\"}\n");
    let left = now(ready.write(&project));
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, "lang/en_XA.json");
    assert_eq!(text(&project, "lang/en_XA.json"), "{\"Save\": \"Mine\"}\n");
    assert!(!project.paths().contains(&RECORD.to_owned()));
}

#[test]
fn a_place_that_cannot_be_read_stops_it_and_a_record_that_cannot_be_written_is_named() {
    let config = read(JSON);
    let project = files(&[("lang/en.json", "{\"Save\": \"Save\"}\n")]);
    project
        .hold_directory(&below("lang/en_XA.json"), 0o755)
        .unwrap();
    let said = made(&config, &project, false).unwrap_err().to_string();
    assert!(
        said.starts_with("lang/en_XA.json: it cannot be read: "),
        "{said}"
    );

    let project = files(&[("lang/en.json", "{\"Save\": \"Save\"}\n")]);
    let ready = made(&config, &project, false).unwrap();
    project.hold_directory(&below(RECORD), 0o755).unwrap();
    let left = now(ready.write(&project));
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, RECORD);
}

#[test]
fn the_marked_texts_are_written_in_its_place_with_the_key_of_each_number() {
    let config = read(JSON);
    let files = files(&[("lang/en.json", "{\"Save\": \"Save\", \"d\": \"d-m-Y\"}\n")]);
    let paths = listed(&config, &files);
    let whole = project::Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let marked = now(project::marked(&whole, &clock())).unwrap();
    assert_eq!(now(marked.write(&files)), []);
    let keys = now(project::marks(&files)).unwrap();
    assert_eq!(keys, [Key::new("Save"), Key::new("d")]);
    let there = text(&files, "lang/en_XA.json");
    assert!(there.contains("\"d-m-Y\""), "{there}");
    assert!(!there.contains("\"Save\": \"Save\""), "{there}");

    // The test language takes their place, and the numbers go.
    wrote(&config, &files);
    assert!(text(&files, "lang/en_XA.json").contains("[Šáṽé~~]"));
    assert!(now(project::marks(&files)).is_err());
}
