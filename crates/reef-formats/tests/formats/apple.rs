//! The files that String Catalogs replace, which Reef only reads.

use reef_formats::{Error, File, places};
use reef_model::{CatalogFiles, Entry, FormatId, Key, Message, Project, Syntax, Variant, When};

use crate::golden;

fn catalog(format: FormatId, path: &str) -> CatalogFiles {
    CatalogFiles {
        format,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        states: None,
        front_matter: vec![],
        namespace: None,
    }
}

/// The messages of the Dutch file of `format` that holds `text`.
fn read(format: FormatId, text: &str) -> Result<Vec<Entry>, Error> {
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: vec!["nl".parse().expect("it is a tag")],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog(format, "{locale}.lproj/Localizable.x");
    let places = places(&project, &files, &["nl.lproj/Localizable.x".to_owned()]);
    let file = File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    };
    let reader = reef_formats::format(format).expect("it is a format");
    assert_eq!(reader.write(&file, &[]), Err(Error::ReadOnly));
    let mut catalogs = reader.read(&file)?;
    let catalog = catalogs.pop().expect("it is a catalog");
    assert!(catalogs.is_empty(), "one file is one catalog");
    Ok(catalog.entries)
}

fn entry(key: &str, variants: Vec<(Vec<When>, &str)>, description: Option<&str>) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message {
            syntax: Syntax::Plain,
            variants: variants
                .into_iter()
                .map(|(when, text)| Variant {
                    when,
                    text: text.to_owned(),
                })
                .collect(),
        },
        description: description.map(str::to_owned),
        state: None,
        references: Vec::new(),
    }
}

fn text(key: &str, text: &str, description: Option<&str>) -> Entry {
    entry(key, vec![(vec![], text)], description)
}

fn is(what: &str, value: &str) -> When {
    When::Is {
        what: what.to_owned(),
        value: value.to_owned(),
    }
}

#[test]
fn real_files_are_read() {
    golden::check(&catalog(FormatId::Strings, "**/{locale}.lproj/*.strings"));
    golden::check(&catalog(
        FormatId::Stringsdict,
        "**/{locale}.lproj/*.stringsdict",
    ));
}

#[test]
fn a_strings_file_is_read_with_its_comments() {
    let file = "\u{feff}// A header.\n\n/* Says hello. */\n\"hello\" = \"Hallo \\\"jij\\\"\";\n// One\n// Two\nbye = \"Dag\\n\\t\\r\\\\\\a\\b\\f\\v\\q\" ;\n\"alone\";\n\"hello\" = \"Hoi\";\n\"u\" = \"\\U00e9\\uD83D\\uDE00\\uDE00\\UZZ\\101\\0\";";
    assert_eq!(
        read(FormatId::Strings, file),
        Ok(vec![
            text("bye", "Dag\n\t\r\\\u{7}\u{8}\u{c}\u{b}q", Some("One\nTwo")),
            text("alone", "alone", None),
            text("hello", "Hoi", None),
            text("u", "é😀UZZA\0", None),
        ])
    );
    assert_eq!(read(FormatId::Strings, ""), Ok(vec![]));
    assert_eq!(
        read(
            FormatId::Strings,
            "/* a */ /* b */\n\"k\" = \"v\";\n// c\n\n\"l\" = \"w\";"
        ),
        Ok(vec![text("k", "v", Some("b")), text("l", "w", None)])
    );
    // A comment of `//` goes on with one of its own kind only, and four
    // digits are digits.
    assert_eq!(
        read(
            FormatId::Strings,
            "/* a */\n// b\n\"k\" = \"\\U+0e9 \\U00e\";"
        ),
        Ok(vec![text("k", "U+0e9 U00e", Some("b"))])
    );
}

#[test]
fn what_is_not_a_strings_file_is_an_error() {
    for (file, error) in [
        ("/* a", "line 1: `*/` was expected"),
        ("\n\"a\" \"b\";", "line 2: `=` was expected"),
        ("\"a\" \"b\";\n\n\n", "line 1: `=` was expected"),
        ("\"a\" = \"b\"", "line 1: `;` was expected"),
        ("\"a\" = ;", "line 1: a string was expected"),
        ("\"a\" = \"b", "line 1: the string does not end"),
        ("\"a\\", "line 1: the string does not end"),
    ] {
        let found = read(FormatId::Strings, file).expect_err(file).to_string();
        assert_eq!(found, error, "{file}");
    }
}

#[test]
fn a_stringsdict_is_read_as_a_string_catalog_tells_its_variants() {
    let file = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>files</key>
	<dict>
		<key>NSStringLocalizedFormatKey</key>
		<string>%#@n@ &amp; more</string>
		<key>n</key>
		<dict>
			<key>NSStringFormatSpecTypeKey</key>
			<string>NSStringPluralRuleType</string>
			<key>NSStringFormatValueTypeKey</key>
			<string>d</string>
			<key>one</key>
			<string>%d file</string>
			<key>other</key>
			<string>%d files</string>
		</dict>
		<key>other</key>
		<dict>
			<key>NSStringFormatSpecTypeKey</key>
			<string>NSStringOtherRuleType</string>
			<key>one</key>
			<string>Not a plural</string>
		</dict>
	</dict>
	<key>tap</key>
	<dict>
		<key>NSStringDeviceSpecificRuleType</key>
		<dict>
			<key>iphone</key>
			<string>Tap</string>
			<key>mac</key>
			<integer>1</integer>
		</dict>
	</dict>
	<key>title</key>
	<dict>
		<key>NSStringVariableWidthRuleType</key>
		<dict>
			<key>20</key>
			<string>Short</string>
		</dict>
	</dict>
	<key>none</key>
	<string>Not a rule</string>
	<key>empty</key>
	<dict/>
</dict>
</plist>
"#;
    assert_eq!(
        read(FormatId::Stringsdict, file),
        Ok(vec![
            entry(
                "files",
                vec![
                    (vec![], "%#@n@ & more"),
                    (
                        vec![is("substitution", "n"), When::Plural("one".to_owned())],
                        "%d file"
                    ),
                    (
                        vec![is("substitution", "n"), When::Plural("other".to_owned())],
                        "%d files"
                    ),
                ],
                None
            ),
            entry("tap", vec![(vec![is("device", "iphone")], "Tap")], None),
            entry("title", vec![(vec![is("width", "20")], "Short")], None),
        ])
    );
    assert_eq!(read(FormatId::Stringsdict, "<plist/>"), Ok(vec![]));
    assert_eq!(
        read(FormatId::Stringsdict, "<dict/>").map_err(|error| error.to_string()),
        Err("line 1: the root element is not `<plist>`".to_owned())
    );
}

#[test]
fn a_new_file_is_empty() {
    for format in [FormatId::Strings, FormatId::Stringsdict] {
        let reader = reef_formats::format(format).expect("it is a format");
        let locale = "nl".parse().expect("it is a tag");
        assert_eq!(read(format, &reader.empty(&locale, &locale)), Ok(vec![]));
    }
}
