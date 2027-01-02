use reef_formats::{Change, Error, Limit, places};
use reef_model::{CatalogFiles, FormatId, Key, Syntax};

use crate::{content, golden};

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Fastlane,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        front_matter: vec![],
        states: None,
        namespace: None,
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog(
        "home-assistant-ios/fastlane/metadata/{locale}/*.txt",
    ));
    golden::check(&catalog(
        "home-assistant-android/fastlane/metadata/android/{locale}/**/*.txt",
    ));
}

const IOS: &str = "fastlane/metadata/{locale}/*.txt";
const ANDROID: &str = "fastlane/metadata/android/{locale}/**/*.txt";

fn read(pattern: &str, path: &str, text: &str) -> Vec<(String, String)> {
    content::read(&catalog(pattern), path, text)
}

fn put(pattern: &str, path: &str, text: &str, texts: &[(&str, &str)]) -> Result<String, Error> {
    content::put(&catalog(pattern), path, text, texts)
}

fn pair(key: &str, text: &str) -> Vec<(String, String)> {
    vec![(key.to_owned(), text.to_owned())]
}

#[test]
fn a_file_is_a_message_named_after_it() {
    let path = "fastlane/metadata/nl-NL/description.txt";
    assert_eq!(
        read(IOS, path, "\u{feff}Een app.\n\nMet regels.\r\n\n"),
        pair("description", "Een app.\n\nMet regels.")
    );
    assert_eq!(read(IOS, path, ""), vec![]);
    assert_eq!(read(IOS, path, "\n"), vec![]);
    assert_eq!(
        read(
            IOS,
            "fastlane/metadata/nl-NL/support_url.txt",
            "https://x.y\n"
        ),
        vec![]
    );
    assert_eq!(
        read(IOS, "fastlane/metadata/nl-NL/video.txt", "https://x.y\n"),
        vec![]
    );
    let changelog = "fastlane/metadata/android/pt-BR/changelogs/100.txt";
    assert_eq!(
        read(ANDROID, changelog, "Correções"),
        pair("changelogs.100", "Correções")
    );
    assert_eq!(
        content::language(&catalog(ANDROID), changelog),
        content::locale("pt-BR")
    );
    assert_eq!(
        content::language(&catalog(IOS), path),
        content::locale("nl")
    );
}

#[test]
fn a_field_keeps_its_line_ends_and_its_mark() {
    let path = "fastlane/metadata/nl-NL/name.txt";
    let written = |text: &str, new: &str| put(IOS, path, text, &[("name", new)]);
    assert_eq!(
        written("\u{feff}App\r\n", "Toep").expect("it is written"),
        "\u{feff}Toep\r\n"
    );
    // Two tools each put one there: neither is of the text.
    let twice = "\u{feff}\u{feff}App\n";
    assert_eq!(read(IOS, path, twice), pair("name", "App"));
    assert_eq!(
        written(twice, "Toep").expect("it is written"),
        "\u{feff}\u{feff}Toep\n"
    );
    assert_eq!(read(IOS, path, "\u{feff}\u{feff}"), vec![]);
    assert_eq!(written("App", "Toep").expect("it is written"), "Toep");
    assert_eq!(written("", "Toep").expect("it is written"), "Toep\n");
    for new in ["Toep\n", "\u{feff}Toep"] {
        assert_eq!(
            content::refused(written("App\n", new), "name"),
            "a field ends at its last word: the file's line end is kept"
        );
    }
    assert_eq!(
        content::refused(put(IOS, path, "App\n", &[("subtitle", "x")]), "subtitle"),
        "a file of a store listing holds the one field it is named after"
    );
    assert_eq!(
        content::refused(
            put(
                IOS,
                "fastlane/metadata/nl-NL/privacy_url.txt",
                "",
                &[("privacy_url", "x")]
            ),
            "privacy_url"
        ),
        "a web address is not translated"
    );
}

#[test]
fn a_field_is_taken_out_by_emptying_its_file() {
    let files = catalog(IOS);
    let path = "fastlane/metadata/nl-NL/name.txt";
    let dutch = content::language(&files, path);
    let remove = |key: &str| Change::Remove {
        locale: dutch.clone(),
        key: Key::new(key),
    };
    assert_eq!(
        content::write(&files, path, "\u{feff}App\n", &[remove("name")]).expect("it is written"),
        "\u{feff}"
    );
    assert_eq!(
        content::write(&files, path, "App\n", &[remove("subtitle")]).expect("it is written"),
        "App\n"
    );
    let put = Change::Put {
        locale: dutch.clone(),
        entry: content::variants("name"),
    };
    assert_eq!(
        content::refused(content::write(&files, path, "App\n", &[put]), "name"),
        "a field of a store listing has one text"
    );
    let english = Change::Remove {
        locale: content::locale("en"),
        key: Key::new("name"),
    };
    assert_eq!(
        content::refused(content::write(&files, path, "App\n", &[english]), "name"),
        "it belongs in another file"
    );
}

#[test]
fn each_store_limits_its_fields() {
    let limit = |pattern: &str, path: &str, key: &str| {
        content::file(&catalog(pattern), path, "", |format, file| {
            format.limit(file, &Key::new(key))
        })
    };
    let ios = "fastlane/metadata/nl-NL/keywords.txt";
    assert_eq!(limit(IOS, ios, "keywords"), Some(Limit::bytes(100)));
    assert_eq!(limit(IOS, ios, "name"), Some(Limit::characters(30)));
    assert_eq!(limit(IOS, ios, "title"), None);
    let android = "fastlane/metadata/android/nl-NL/changelogs/7.txt";
    assert_eq!(
        limit(ANDROID, android, "changelogs.7"),
        Some(Limit::characters(500))
    );
    assert_eq!(limit(ANDROID, android, "name"), None);
    assert!(Limit::bytes(4).exceeded("ééé"));
    assert!(!Limit::characters(3).exceeded("ééé"));
    assert!(Limit::characters(2).exceeded("ééé"));
    content::file(&catalog(IOS), ios, "", |format, file| {
        let dutch = content::locale("nl");
        assert_eq!(format.start(file, &dutch), "");
    });
}

#[test]
fn a_translation_is_where_the_store_looks_for_it() {
    let files = catalog(IOS);
    let project = content::project();
    let english = "fastlane/metadata/en-US/name.txt".to_owned();
    let found = places(&project, &files, &[english]);
    let place = found.first().expect("it is the source");
    assert_eq!(
        place.translated(&files, &content::locale("nl")).as_deref(),
        Some("fastlane/metadata/nl-NL/name.txt")
    );
    let android = catalog(ANDROID);
    let english = "fastlane/metadata/android/en-US/title.txt".to_owned();
    let found = places(&project, &android, &[english]);
    let place = found.first().expect("it is the source");
    assert_eq!(
        place
            .translated(&android, &content::locale("pt-BR"))
            .as_deref(),
        Some("fastlane/metadata/android/pt-BR/title.txt")
    );
}
