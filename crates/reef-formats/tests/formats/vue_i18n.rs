use reef_formats::{Change, Error, File, places};
use reef_model::{
    CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant, When,
};

use crate::golden;

fn catalog(path: &str, syntax: Syntax) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::VueI18n,
        path: path.to_owned(),
        source: None,
        syntax,
        states: None,
        front_matter: vec![],
        namespace: None,
    }
}

fn dutch() -> Locale {
    "nl".parse().expect("it is a tag")
}

/// What `then` answers for the Dutch file `nl.json`, which holds `text`.
fn file<T>(syntax: Syntax, text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: dutch(),
        locales: vec![],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog("{locale}.json", syntax);
    let places = places(&project, &files, &["nl.json".to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn read(syntax: Syntax, text: &str) -> Vec<Entry> {
    let format = reef_formats::format(FormatId::VueI18n).expect("it is a format");
    let mut catalogs = file(syntax, text, |file| format.read(file)).expect("it is read");
    catalogs.remove(0).entries
}

fn write(syntax: Syntax, text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::VueI18n).expect("it is a format");
    file(syntax, text, |file| format.write(file, changes))
}

fn count(count: i64) -> Vec<When> {
    vec![When::Count {
        from: Some(count),
        to: Some(count),
    }]
}

fn entry(key: &str, syntax: Syntax, variants: &[(Vec<When>, &str)]) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message {
            syntax,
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

fn put(entry: Entry) -> Change {
    Change::Put {
        locale: dutch(),
        entry,
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("**/{locale}.json", Syntax::Plain));
    golden::check(&catalog("**/{locale}.json", Syntax::Icu));
}

#[test]
fn pipes_part_plural_forms() {
    let text = r#"{
  "car": "auto | auto's",
  "apple": "geen appels|één appel |\n {count} appels",
  "many": "a | b | c | d",
  "link": "@:car is {'|'} \\| {a|b}",
  "list": ["x | y"],
  "nested": {"deep": "Hallo @.lower:car"},
  "quoted": "{'{'} | {'}|'} | b",
  "outside": "it's {a|b}",
  "escape": "{a\\} | b"
}"#;
    let plain = Syntax::Plain;
    assert_eq!(
        read(plain, text),
        [
            entry("car", plain, &[(count(1), "auto"), (vec![], "auto's")]),
            entry(
                "apple",
                plain,
                &[
                    (count(0), "geen appels"),
                    (count(1), "één appel"),
                    (vec![], "{count} appels"),
                ]
            ),
            entry("many", plain, &[(vec![], "a | b | c | d")]),
            entry("link", plain, &[(vec![], r"@:car is {'|'} \| {a|b}")]),
            entry("list.0", plain, &[(count(1), "x"), (vec![], "y")]),
            entry("nested.deep", plain, &[(vec![], "Hallo @.lower:car")]),
            entry(
                "quoted",
                plain,
                &[(count(0), "{'{'}"), (count(1), "{'}|'}"), (vec![], "b")]
            ),
            entry("outside", plain, &[(vec![], "it's {a|b}")]),
            entry("escape", plain, &[(count(1), r"{a\}"), (vec![], "b")]),
        ]
    );
    // In ICU, a pipe is a pipe.
    let icu = read(Syntax::Icu, text);
    assert_eq!(
        icu[0],
        entry("car", Syntax::Icu, &[(vec![], "auto | auto's")])
    );
}

#[test]
fn forms_are_written_with_the_space_around_their_pipes() {
    let text = "{\"apple\": \"geen|één |\\n {count}\", \"b\": \"c\"}";
    let plain = Syntax::Plain;
    let apple = entry(
        "apple",
        plain,
        &[(count(0), "nul"), (count(1), "een"), (vec![], "veel")],
    );
    assert_eq!(
        write(plain, text, &[put(apple)]),
        Ok("{\"apple\": \"nul|een |\\n veel\", \"b\": \"c\"}".to_owned())
    );
    let car = entry("car", plain, &[(count(1), " auto "), (vec![], " auto's ")]);
    assert_eq!(
        write(plain, text, &[put(car)]),
        Ok(
            "{\"apple\": \"geen|één |\\n {count}\", \"b\": \"c\", \"car\": \" auto | auto's \"}"
                .to_owned()
        )
    );
}

#[test]
fn what_vue_i18n_cannot_hold_is_refused() {
    let text = r#"{"a": "b"}"#;
    let refused = |syntax: Syntax, variants: &[(Vec<When>, &str)]| {
        let change = put(entry("a", syntax, variants));
        let error = write(syntax, text, &[change]).expect_err("it is refused");
        error.to_string()
    };
    let plain = Syntax::Plain;
    assert_eq!(
        refused(plain, &[(vec![], "x | y")]),
        r"`a` cannot be written: a `|` in it would make it plural forms; write `\|`"
    );
    assert_eq!(
        refused(plain, &[(count(1), "x | y"), (vec![], "z")]),
        r"`a` cannot be written: a `|` in a form would make it two; write `\|`"
    );
    let forms = "`a` cannot be written: vue-i18n's forms are for one and any other count, or none, one and more";
    assert_eq!(refused(plain, &[(count(2), "x"), (vec![], "z")]), forms);
    assert_eq!(refused(plain, &[(count(1), "x")]), forms);
    assert_eq!(
        refused(Syntax::Icu, &[(count(1), "x"), (vec![], "z")]),
        "`a` cannot be written: an ICU or MessageFormat 2 message keeps its variants in its text"
    );
    // Four forms, or a pipe in ICU, are one text.
    for (syntax, text) in [(plain, "a | b | c | d"), (Syntax::Icu, "x | y")] {
        let change = put(entry("a", syntax, &[(vec![], text)]));
        assert!(write(syntax, r#"{"a": "b"}"#, &[change]).is_ok());
    }
}

#[test]
fn a_new_file_takes_messages() {
    let format = reef_formats::format(FormatId::VueI18n).expect("it is a format");
    let empty = format.empty(&dutch(), &dutch());
    let car = entry(
        "a.car",
        Syntax::Plain,
        &[(count(1), "auto"), (vec![], "auto's")],
    );
    assert_eq!(
        write(Syntax::Plain, &empty, &[put(car)]),
        Ok("{\n  \"a\": {\n    \"car\": \"auto | auto's\"\n  }\n}\n".to_owned())
    );
}
