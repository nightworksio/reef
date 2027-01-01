use lunarlight_files::{Below, Files, Kept};
use lunarlight_testkit::{FakeClock, FakeFiles, answered};
use reef_config::Check;

use super::*;

const PHP: &str = "<?php\n\nreturn [\n    // Shown on the door.\n    'failed' => 'These credentials do not match.',\n    'menu' => ['open' => \"Open\"],\n    'built' => env('X'),\n];\n";
const JSON: &str = "{\n    \"Save\": \"Save\",\n    \"Bye\": \"Bye\"\n}\n";

fn files(of: &[(&str, &str)]) -> FakeFiles {
    let files = FakeFiles::new();
    for (path, text) in of {
        let below = Below::new(path).unwrap();
        let written = files.write(&below, text.as_bytes().to_vec(), Kept::SHARED);
        answered(written).unwrap().unwrap();
    }
    files
}

fn catalog(format: &str, path: &str) -> String {
    format!("[[catalog]]\nformat = \"{format}\"\npath = \"{path}\"\n")
}

fn new(key: &str, text: &str) -> New {
    New {
        key: Key::new(key),
        texts: vec![Said::new("", text)],
        description: None,
        catalog: None,
        meant: false,
    }
}

fn plural(key: &str, texts: &[(&str, &str)]) -> New {
    New {
        texts: texts
            .iter()
            .map(|(when, text)| Said::new(when, text))
            .collect(),
        ..new(key, "")
    }
}

fn into(path: &str, new: New) -> New {
    New {
        catalog: Some(path.to_owned()),
        ..new
    }
}

/// What adding `new` to `of`, whose catalogs are `catalogs`, comes to.
fn adding(catalogs: &str, of: &[(&str, &str)], new: &New) -> Adding {
    let text = format!("[project]\nsource = \"en\"\nlocales = [\"nl\"]\n{catalogs}");
    let config = reef_config::read("reef.toml", &text).unwrap();
    let files = files(of);
    let paths = files.paths();
    let project = Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let clock = FakeClock::at("2026-12-27T10:00:00Z".parse().unwrap());
    answered(add(&project, &Instead::new(), new, &clock)).unwrap()
}

/// The catalog as it is to be, and whether the description is in it.
fn takes(catalogs: &str, of: &[(&str, &str)], new: &New) -> (String, String, bool) {
    match adding(catalogs, of, new) {
        Adding::Added(added) => {
            let before = String::from_utf8(added.file.before.unwrap()).unwrap();
            let (_, text) = of
                .iter()
                .find(|(path, _)| *path == added.file.path)
                .unwrap();
            assert_eq!(before, *text);
            let after = String::from_utf8(added.file.after).unwrap();
            (added.file.path, after, added.described)
        }
        Adding::Refused(why) => panic!("{why:?}"),
    }
}

fn refuses(catalogs: &str, of: &[(&str, &str)], new: &New) -> Unadded {
    match adding(catalogs, of, new) {
        Adding::Refused(why) => why,
        Adding::Added(added) => panic!("{added:?}"),
    }
}

fn laravel() -> (String, [(&'static str, &'static str); 3]) {
    let catalogs = catalog("laravel-php", "lang/{locale}/*.php");
    let files = [
        ("lang/en/auth.php", PHP),
        ("lang/en/page.php", "<?php\n\nreturn [];\n"),
        ("lang/nl/auth.php", "<?php\n\nreturn ['gone' => 'Weg'];\n"),
    ];
    (catalogs, files)
}

#[test]
fn a_key_goes_into_the_one_catalog_that_takes_it_and_touches_nothing_else() {
    let (catalogs, files) = laravel();
    let added = takes(&catalogs, &files, &new("auth.throttle", "Try again later."));
    let after = PHP.replace("];\n", "    'throttle' => 'Try again later.',\n];\n");
    // Only the last `];` closes the file.
    assert_eq!(added, ("lang/en/auth.php".to_owned(), after, true));

    let json = catalog("laravel-json", "lang/{locale}.json");
    let added = takes(&json, &[("lang/en.json", JSON)], &new("Pay", "Pay"));
    let after = "{\n    \"Save\": \"Save\",\n    \"Bye\": \"Bye\",\n    \"Pay\": \"Pay\"\n}\n";
    assert_eq!(added.1, after);
}

#[test]
fn a_key_that_is_there_is_never_written_over() {
    let (catalogs, files) = laravel();
    let there = Unadded::There(vec!["lang/en/auth.php".to_owned()]);
    // A message, and a value PHP works out when it runs.
    for key in ["auth.failed", "auth.menu.open", "auth.built"] {
        assert_eq!(
            refuses(&catalogs, &files, &new(key, "Other")),
            there,
            "{key}"
        );
    }
    let named = into("lang/en/auth.php", new("auth.failed", "Other"));
    assert_eq!(refuses(&catalogs, &files, &named), there);
    // An array, and a key under a text.
    for key in ["auth.menu", "auth.failed.again"] {
        let why = refuses(&catalogs, &files, &new(key, "Other"));
        let Unadded::Unwritable(notes) = why else {
            panic!("{why:?}");
        };
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].path, "lang/en/auth.php");
        assert!(
            notes[0]
                .what
                .ends_with("another message is where its name leads"),
            "{notes:?}"
        );
        assert!(notes[1].what.ends_with("it belongs in another file"));
    }
}

#[test]
fn a_key_only_a_translation_has_is_there_in_a_file_of_every_language() {
    let strings = "{\n  \"sourceLanguage\" : \"en\",\n  \"strings\" : {\n    \"Old\" : {\n      \"localizations\" : {\n        \"nl\" : {\n          \"stringUnit\" : {\n            \"state\" : \"translated\",\n            \"value\" : \"Oud\"\n          }\n        }\n      }\n    },\n    \"Save\" : {\n      \"localizations\" : {\n        \"en\" : {\n          \"stringUnit\" : {\n            \"state\" : \"translated\",\n            \"value\" : \"Save\"\n          }\n        }\n      }\n    }\n  },\n  \"version\" : \"1.0\"\n}";
    let catalogs = catalog("xcstrings", "App/*.xcstrings");
    let files = [("App/L.xcstrings", strings)];
    let there = Unadded::There(vec!["App/L.xcstrings".to_owned()]);
    assert_eq!(refuses(&catalogs, &files, &new("Old", "Old")), there);
    let (_, after, _) = takes(&catalogs, &files, &new("Pay", "Pay now"));
    assert!(after.contains("\"value\" : \"Pay now\""), "{after}");
    assert!(after.contains("\"value\" : \"Oud\""), "{after}");
}

#[test]
fn a_catalog_is_named_where_more_than_one_takes_the_key() {
    let catalogs =
        catalog("i18next", "web/{locale}.json") + &catalog("i18next", "app/{locale}.json");
    let files = [
        ("web/en.json", "{\n  \"a\": \"One\"\n}\n"),
        ("app/en.json", "{\n  \"b\": \"Two\"\n}\n"),
        ("web/nl.json", "{\n  \"a\": \"Een\"\n}\n"),
    ];
    let paths = ["web/en.json", "app/en.json"].map(str::to_owned).to_vec();
    assert_eq!(
        refuses(&catalogs, &files, &new("c", "Three")),
        Unadded::Ambiguous(paths.clone())
    );
    let (path, after, described) =
        takes(&catalogs, &files, &into("app/en.json", new("c", "Three")));
    assert_eq!(path, "app/en.json");
    assert_eq!(after, "{\n  \"b\": \"Two\",\n  \"c\": \"Three\"\n}\n");
    assert!(described);
    // Another catalog may have a key of that name.
    takes(&catalogs, &files, &into("app/en.json", new("a", "Three")));
    // Only a catalog of the source language is one, and no path is.
    for none in [
        "web/nl.json",
        "../web/en.json",
        "./web/en.json",
        "reef.toml",
    ] {
        assert_eq!(
            refuses(&catalogs, &files, &into(none, new("c", "Three"))),
            Unadded::NoCatalog(paths.clone()),
            "{none}"
        );
    }
    assert_eq!(
        refuses(&catalogs, &[], &new("c", "Three")),
        Unadded::NoCatalog(Vec::new())
    );
}

#[test]
fn a_key_that_starts_with_the_name_of_a_file_goes_there() {
    let (catalogs, files) = laravel();
    let catalogs = catalogs + &catalog("laravel-json", "lang/{locale}.json");
    let mut files = files.to_vec();
    files.push(("lang/en.json", JSON));
    let into = |key: &str| takes(&catalogs, &files, &new(key, "Something new")).0;
    assert_eq!(into("auth.locked"), "lang/en/auth.php");
    assert_eq!(into("Something new"), "lang/en.json");
}

#[test]
fn where_a_catalog_cannot_be_read_the_key_goes_nowhere_unless_another_is_named() {
    let catalogs =
        catalog("i18next", "web/{locale}.json") + &catalog("i18next", "app/{locale}.json");
    let files = [("web/en.json", "{"), ("app/en.json", "{}\n")];
    for asked in [new("c", "Three"), into("web/en.json", new("c", "Three"))] {
        let why = refuses(&catalogs, &files, &asked);
        let Unadded::Unread(notes) = why else {
            panic!("{why:?}");
        };
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].path, "web/en.json");
        assert!(
            notes[0].what.starts_with("it cannot be read: "),
            "{notes:?}"
        );
    }
    let named = into("app/en.json", new("c", "Three"));
    assert_eq!(takes(&catalogs, &files, &named).0, "app/en.json");
}

#[test]
fn a_text_that_says_nearly_what_another_says_is_offered_the_other() {
    let json = catalog("laravel-json", "lang/{locale}.json");
    let english = "{\n    \"open\": \"Open the invoices of :name\",\n    \"invoice\": \"Open the invoice of :name.\",\n    \"Save\": \"Save\",\n    \"None\": \"\"\n}\n";
    let files = [("lang/en.json", english)];
    let like = |key: &str, text: &str, percent: u8| Like {
        path: "lang/en.json".to_owned(),
        key: Key::new(key),
        text: text.to_owned(),
        percent,
    };
    let asked = new("page.open", "open the invoice of :who");
    let similar = vec![
        like("invoice", "Open the invoice of :name.", 98),
        like("open", "Open the invoices of :name", 94),
    ];
    assert_eq!(refuses(&json, &files, &asked), Unadded::Similar(similar));
    let meant = New {
        meant: true,
        ..asked
    };
    assert!(takes(&json, &files, &meant).1.contains("\"page.open\""));
    let same = Unadded::Similar(vec![like("Save", "Save", 100)]);
    assert_eq!(refuses(&json, &files, &new("store", "Save!")), same);
    takes(&json, &files, &new("store", "Safe"));
}

#[test]
fn how_alike_a_text_is_to_be_is_as_the_project_says() {
    let json = |more: &str| catalog("laravel-json", "lang/{locale}.json") + more;
    let files = [("lang/en.json", "{\"open\": \"Open the invoices\"}")];
    // 94 percent alike.
    let asked = new("page.open", "Open the invoice");
    for (more, taken) in [
        ("", false),
        ("[mcp]\nsimilar = 94\n", false),
        ("[mcp]\nsimilar = 95\n", true),
    ] {
        let config = json(more);
        if taken {
            takes(&config, &files, &asked);
        } else {
            let why = refuses(&config, &files, &asked);
            assert!(matches!(why, Unadded::Similar(_)), "{more} {why:?}");
        }
    }
    let same = new("page.open", "Open the invoices!");
    let why = refuses(&json("[mcp]\nsimilar = 100\n"), &files, &same);
    assert!(matches!(why, Unadded::Similar(_)), "{why:?}");
}

#[test]
fn no_more_than_five_alike_are_named() {
    let json = catalog("laravel-json", "lang/{locale}.json");
    let texts: Vec<String> = (0..7).map(|at| format!("\"k{at}\": \"Save\"")).collect();
    let english = format!("{{{}}}", texts.join(", "));
    let why = refuses(&json, &[("lang/en.json", &english)], &new("store", "Save"));
    let Unadded::Similar(like) = why else {
        panic!("{why:?}");
    };
    let keys: Vec<&str> = like.iter().map(|like| like.key.as_str()).collect();
    assert_eq!(keys, ["k0", "k1", "k2", "k3", "k4"]);
}

#[test]
fn only_texts_of_nearly_a_length_are_compared() {
    assert!(near(9, 10, 90) && near(10, 9, 90) && near(4, 4, 90));
    assert!(!near(8, 10, 90) && !near(10, 8, 90) && !near(89, 100, 90));
    assert!(near(8, 10, 80) && !near(9, 10, 91) && near(4, 4, 100));
    assert!(!near(0, 0, 90) && !near(0, 5, 90));
}

#[test]
fn nothing_empty_is_added() {
    let (catalogs, files) = laravel();
    for asked in [
        new("auth.new", " "),
        new(" ", "Text"),
        plural("auth.new", &[]),
        plural("auth.new", &[("one", "A day"), ("other", "")]),
    ] {
        assert_eq!(refuses(&catalogs, &files, &asked), Unadded::Empty);
    }
}

#[test]
fn a_plural_has_the_categories_of_the_source_language_and_no_other() {
    let days = [("one", "A day"), ("other", ":count days")];
    let (catalogs, files) = laravel();
    let (_, after, _) = takes(&catalogs, &files, &plural("auth.days", &days));
    assert!(after.contains("'days' => 'A day|:count days',"), "{after}");

    let next = catalog("i18next", "web/{locale}.json");
    let files = [("web/en.json", "{\n  \"a\": \"One\"\n}\n")];
    let (_, after, _) = takes(&next, &files, &plural("days", &days));
    assert_eq!(
        after,
        "{\n  \"a\": \"One\",\n  \"days_one\": \"A day\",\n  \"days_other\": \":count days\"\n}\n"
    );
    for (texts, what) in [
        (&days[1..], "there is no text for `one`"),
        (
            &[days[0], ("few", "Few"), days[1]][..],
            "no text for `few` is asked for",
        ),
    ] {
        let why = refuses(&next, &files, &plural("days", texts));
        let Unadded::Unsound(problems) = why else {
            panic!("{why:?}");
        };
        assert_eq!(problems[0].check, Check::Plurals);
        assert_eq!(problems[0].what, what);
    }

    // vue-i18n's own forms, for a count of one and for any other.
    let vue = catalog("vue-i18n", "web/{locale}.json");
    let (_, after, _) = takes(&vue, &files, &plural("days", &days));
    assert!(
        after.contains("\"days\": \"A day | :count days\""),
        "{after}"
    );
    let icu = vue + "syntax = \"icu\"\n";
    let why = refuses(&icu, &files, &plural("days", &days));
    assert!(matches!(why, Unadded::Unwritable(_)), "{why:?}");
}

#[test]
fn a_text_that_does_not_read_in_its_syntax_is_refused_whatever_the_checks_say() {
    let icu = catalog("icu-json", "web/{locale}.json") + "[checks]\nsyntax = \"off\"\n";
    let files = [("web/en.json", "{}\n")];
    let why = refuses(&icu, &files, &new("a", "Hello {name"));
    let Unadded::Unsound(problems) = why else {
        panic!("{why:?}");
    };
    assert_eq!(problems[0].check, Check::Syntax);
    takes(&icu, &files, &new("a", "Hello {name}"));
    // Its plurals are inside the text, and are the language's.
    let lacking = "{n, plural, other {# days}}";
    let why = refuses(&icu, &files, &new("a", lacking));
    assert!(matches!(why, Unadded::Unsound(_)), "{why:?}");
    takes(
        &icu,
        &files,
        &new("a", "{n, plural, one {# day} other {# days}}"),
    );
}

#[test]
fn a_text_that_would_read_otherwise_is_refused() {
    let vue = catalog("vue-i18n", "web/{locale}.json");
    let files = [("web/en.json", "{}\n")];
    let why = refuses(&vue, &files, &new("a", "This | that"));
    assert!(matches!(why, Unadded::Unwritable(_)), "{why:?}");
    let next = catalog("i18next", "web/{locale}.json");
    // It would make a plural of the message beside it.
    let files = [("web/en.json", "{\n  \"day_one\": \"A day\"\n}\n")];
    let why = refuses(&next, &files, &new("day_other", "Days"));
    assert!(matches!(why, Unadded::Unwritable(_)), "{why:?}");
    // A store's listing and a document take no key of an assistant's.
    let page = "[[catalog]]\nformat = \"markdown\"\npath = \"docs/*.md\"\nlayout = \"suffix\"\n";
    let files = [("docs/a.md", "# Title\n\nText.\n")];
    let why = refuses(page, &files, &new("a.9", "Text"));
    assert!(matches!(why, Unadded::Unwritable(_)), "{why:?}");
}

#[test]
fn a_description_is_kept_where_the_format_has_a_place_for_it() {
    let described = |key: &str, text: &str| New {
        description: Some("On the button.".to_owned()),
        ..new(key, text)
    };
    let arb = catalog("arb", "lib/app_{locale}.arb");
    let files = [("lib/app_en.arb", "{\n  \"@@locale\": \"en\"\n}\n")];
    let (_, after, kept) = takes(&arb, &files, &described("save", "Save"));
    assert!(
        kept && after.contains("\"description\": \"On the button.\""),
        "{after}"
    );
    let (catalogs, files) = laravel();
    let (_, after, kept) = takes(&catalogs, &files, &described("auth.save", "Save"));
    assert!(!kept && !after.contains("On the button."), "{after}");
}

#[test]
fn a_catalog_that_keeps_its_source_beside_its_translation_takes_a_key() {
    let po = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n\nmsgid \"Bye\"\nmsgstr \"\"\n";
    let catalogs = catalog("po", "po/{locale}.po");
    let files = [("po/en.po", po)];
    let (_, after, _) = takes(&catalogs, &files, &new("Save", "Save"));
    assert!(
        after.starts_with(po) && after.contains("msgid \"Save\"\n"),
        "{after}"
    );

    let xliff = "<?xml version=\"1.0\"?>\n<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  <file source-language=\"en\" datatype=\"plaintext\" original=\"a\">\n    <body>\n      <trans-unit id=\"bye\">\n        <source>Bye</source>\n      </trans-unit>\n    </body>\n  </file>\n</xliff>\n";
    let catalogs = catalog("xliff", "x/{locale}.xlf");
    let (_, after, _) = takes(&catalogs, &[("x/en.xlf", xliff)], &new("save", "Save"));
    assert!(after.contains("<source>Save</source>"), "{after}");
    assert!(after.contains("<source>Bye</source>"), "{after}");

    let strings = "<resources>\n    <string name=\"bye\">Bye</string>\n</resources>\n";
    let android = "[[catalog]]\nformat = \"android\"\npath = \"res/values-{locale}/strings.xml\"\nsource = \"res/values/strings.xml\"\n";
    let (_, after, _) = takes(
        android,
        &[("res/values/strings.xml", strings)],
        &plural("days", &[("one", "%d day"), ("other", "%d days")]),
    );
    assert!(
        after.contains("<item quantity=\"one\">%d day</item>"),
        "{after}"
    );
}

#[test]
fn what_would_read_otherwise_or_change_another_message_is_no_place_for_a_key() {
    let config = catalog("i18next", "web/{locale}.json");
    let text = format!("[project]\nsource = \"en\"\n{config}");
    let config = reef_config::read("reef.toml", &text).unwrap();
    let files = files(&[("web/en.json", "{\"a\": \"One\"}\n")]);
    let paths = files.paths();
    let project = Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let clock = FakeClock::at("2026-12-27T10:00:00Z".parse().unwrap());
    let mut reader = Reader::new(project.files);
    let walked = answered(walk(&project, &[], &mut reader, &clock)).unwrap();
    let read = &walked.sources[0];
    let source = &config.project.source;
    let entry = entry(read, &new("b", "Two"));
    let held = |after: &str| apart(read, source, &entry, after).map(|new| new.key);
    assert_eq!(
        held("{\"a\": \"One\", \"b\": \"Two\"}"),
        Ok(entry.key.clone())
    );
    for otherwise in [
        "{\"a\": \"One\", \"b\": \"Three\"}",
        "{\"a\": \"Four\", \"b\": \"Two\"}",
        "{\"b\": \"Two\"}",
        "{\"a\": \"One\"}",
        "{",
    ] {
        assert_eq!(held(otherwise), Err(OTHERWISE.to_owned()), "{otherwise}");
    }
}
