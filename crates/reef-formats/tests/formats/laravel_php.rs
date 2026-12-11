use reef_formats::{Change, Error, File, Kept, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant, When,
};

use crate::golden;

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::LaravelPhp,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        namespace: None,
        front_matter: vec![],
        states: None,
    }
}

#[test]
fn laravels_own_files_are_kept() {
    golden::check(&catalog("laravel/app/lang/{locale}/*.php"));
}

#[test]
#[ignore = "it reads a project's own files: `just corpus <directory>`"]
fn a_projects_own_files_are_kept() {
    golden::elsewhere(&[
        catalog("lang/{locale}/*.php"),
        catalog("lang/vendor/*/{locale}/*.php"),
        catalog("Modules/*/Resources/lang/{locale}/*.php"),
    ]);
}

fn tag(locale: &str) -> Locale {
    locale.parse().expect("it is a tag")
}

/// What `then` answers for the file at `path`, which holds `text`. The
/// language is the path's first part that is one.
fn file<T>(path: &str, text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let locale = path
        .split('/')
        .find(|part| ["nl", "en", "pl", "tr", "ar"].contains(part))
        .unwrap_or("nl");
    let project = Project {
        source: tag(locale),
        locales: vec![],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog(&path.replacen(&format!("/{locale}/"), "/{locale}/", 1));
    let places = places(&project, &files, &[path.to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn format() -> &'static dyn reef_formats::Format {
    reef_formats::format(FormatId::LaravelPhp).expect("it is a format")
}

fn read(path: &str, text: &str) -> Result<Vec<Catalog>, Error> {
    file(path, text, |file| format().read(file))
}

/// The keys and the texts of a file, a variant to a line.
fn texts(path: &str, text: &str) -> Vec<String> {
    let catalogs = read(path, text).expect("it is read");
    let entries = catalogs.iter().flat_map(|catalog| &catalog.entries);
    let lines = entries.flat_map(|entry| {
        entry.message.variants.iter().map(move |variant| {
            let when: Vec<String> = variant
                .when
                .iter()
                .map(|when| format!("{when:?}"))
                .collect();
            format!("{} {}= {}", entry.key, when.join(" "), variant.text)
        })
    });
    lines.collect()
}

fn write(path: &str, text: &str, changes: &[Change]) -> Result<String, Error> {
    file(path, text, |file| format().write(file, changes))
}

/// The texts of a message, each with its condition.
type Texts<'t> = Vec<(Option<When>, &'t str)>;

fn entry(key: &str, texts: &[(Option<When>, &str)]) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message {
            syntax: Syntax::Plain,
            variants: texts
                .iter()
                .map(|(when, text)| Variant {
                    when: when.iter().cloned().collect(),
                    text: (*text).to_owned(),
                })
                .collect(),
        },
        description: None,
        state: None,
        references: Vec::new(),
    }
}

fn put(key: &str, text: &str) -> Change {
    put_in("nl", entry(key, &[(None, text)]))
}

fn put_in(locale: &str, entry: Entry) -> Change {
    Change::Put {
        locale: tag(locale),
        entry,
    }
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: tag("nl"),
        key: Key::new(key),
    }
}

/// `text`, with each change made to `lang/nl/a.php` on its own.
fn each(text: &str, changes: Vec<Change>) -> Vec<String> {
    changes
        .into_iter()
        .map(|change| {
            write("lang/nl/a.php", text, &[change]).unwrap_or_else(|error| error.to_string())
        })
        .collect()
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a variant's condition is written as it is given"
)]
fn plural(category: &str) -> Option<When> {
    Some(When::Plural(category.to_owned()))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a variant's condition is written as it is given"
)]
fn count(from: Option<i64>, to: Option<i64>) -> Option<When> {
    Some(When::Count { from, to })
}

#[test]
fn a_key_is_the_file_and_the_names_that_lead_to_it() {
    let text = "<?php\n\nreturn [\n    'a' => 'b',\n    'c' => ['d' => 'e', 'f.g' => 'h'],\n];\n";
    let keys = |path: &str| {
        let catalogs = read(path, text).expect("it is read");
        let keys: Vec<&str> = catalogs[0]
            .entries
            .iter()
            .map(|entry| entry.key.as_str())
            .collect();
        (
            catalogs[0].namespace.clone().unwrap_or_default(),
            keys.join(" "),
        )
    };
    assert_eq!(
        keys("lang/nl/auth.php"),
        ("auth".to_owned(), "auth.a auth.c.d auth.c.f.g".to_owned())
    );
    assert_eq!(
        keys("Modules/Tax/Resources/lang/nl/page.php"),
        (
            "tax::page".to_owned(),
            "tax::page.a tax::page.c.d tax::page.c.f.g".to_owned()
        )
    );
    assert_eq!(
        keys("lang/vendor/courier/nl/mail.php"),
        (
            "courier::mail".to_owned(),
            "courier::mail.a courier::mail.c.d courier::mail.c.f.g".to_owned()
        )
    );
    assert_eq!(
        keys("lang/nl/admin/users.php").1.split(' ').next(),
        Some("admin/users.a")
    );
}

#[test]
fn what_php_reads_is_what_reef_reads() {
    let text = r#"<?php
return array(
    'a' => 'first', 'a' => "second",
    'list' => ['zero', 'one', 5 => 'five', 'six'],
    7 => 'seven', '8' => 'eight',
    'é' => "tab\tdollar\$ \x41\101\u{1F600} \q",
    'nested' => ['x' => ['y' => 'deep']],
);
"#;
    assert_eq!(
        texts("lang/nl/a.php", text),
        [
            "a.a = second",
            "a.list.0 = zero",
            "a.list.1 = one",
            "a.list.5 = five",
            "a.list.6 = six",
            "a.7 = seven",
            "a.8 = eight",
            "a.é = tab\tdollar$ AA\u{1F600} \\q",
            "a.nested.x.y = deep",
        ]
    );
}

#[test]
fn php_that_is_worked_out_is_kept_and_named() {
    let text = r#"<?php
return [
    'joined' => 'a' . 'b',
    'called' => __('x'),
    'named' => self::NAME,
    'number' => 5,
    'yes' => true,
    'none' => null,
    'variable' => "Hi $name",
    'match' => match (1) { default => 'x' },
    'twice' => 'first',
    'twice' => 'second',
    PREFIX . 'key' => 'value',
    ...$more,
    'text' => 'kept',
];
"#;
    assert_eq!(
        texts("lang/nl/a.php", text),
        ["a.twice = second", "a.text = kept"]
    );
    let kept = file("lang/nl/a.php", text, |file| format().kept(file)).expect("it is read");
    let named: Vec<String> = kept
        .iter()
        .map(|Kept { line, key, what }| {
            format!("{line} {} {what}", key.as_ref().map_or("-", Key::as_str))
        })
        .collect();
    assert_eq!(
        named,
        [
            "3 a.joined texts joined by PHP",
            "4 a.called a call",
            "5 a.named a constant or a variable",
            "6 a.number a number",
            "7 a.yes `true` or `false`",
            "8 a.none `null`",
            "9 a.variable a text with PHP in it",
            "10 a.match PHP that is worked out when it runs",
            "11 a.twice a key that is written again below",
            "13 - a key that PHP works out when it runs",
            "14 - a key that PHP works out when it runs",
        ]
    );
    // It is never written over, and never taken out.
    assert_eq!(
        each(
            text,
            vec![
                put("a.called", "x"),
                put("a.called.y", "x"),
                remove("a.called")
            ]
        ),
        [
            "`a.called` cannot be written: its value is PHP that Reef keeps as it is",
            "`a.called.y` cannot be written: another message is where its name leads",
            text,
        ]
    );
}

#[test]
fn a_file_that_is_not_a_lang_file_is_an_error() {
    let error = |text: &str| {
        read("lang/nl/a.php", text)
            .expect_err("it is no lang file")
            .to_string()
    };
    assert_eq!(
        error("<?php\n\nreturn 'a';\n"),
        "line 3: a lang file returns an array"
    );
    assert_eq!(
        error("<?php\n$a = 1;\n"),
        "line 3: a lang file returns an array"
    );
    assert!(error("<?php\nreturn [\n'a' => ;\n").starts_with("line 3: "));
    let kept = file("lang/nl/a.php", "<?php return 1;", |file| {
        format().kept(file)
    });
    assert!(kept.is_err());
    assert!(write("lang/nl/a.php", "<?php return 1;", &[]).is_err());
}

#[test]
fn a_file_of_another_place_or_language_is_refused() {
    let text = "<?php return ['a' => 'b'];";
    let refused = |change: Change| {
        write("lang/nl/a.php", text, &[change])
            .expect_err("it is refused")
            .to_string()
    };
    assert_eq!(
        refused(put("b.a", "x")),
        "`b.a` cannot be written: it belongs in another file"
    );
    assert_eq!(
        refused(Change::Remove {
            locale: tag("de"),
            key: Key::new("a.a"),
        }),
        "`a.a` cannot be written: it belongs in another file"
    );
    let deep = format!("a.{}", ["x"; 49].join("."));
    assert_eq!(
        refused(put(&deep, "x")),
        format!("`{deep}` cannot be written: its key leads through too many arrays")
    );
}

#[test]
fn a_text_with_pipes_has_a_variant_for_each_part() {
    let text = |locale: &str, value: &str| {
        texts(
            &format!("lang/{locale}/a.php"),
            &format!("<?php return ['k' => '{value}'];"),
        )
    };
    assert_eq!(text("en", "no pipe"), ["a.k = no pipe"]);
    assert_eq!(
        text("en", ":count item|:count items|:count more"),
        [
            "a.k Plural(\"one\")= :count item",
            "a.k Plural(\"other\")= :count items",
            "a.k Plural(\"other\")= :count more"
        ]
    );
    assert_eq!(
        text("pl", "a|b|c"),
        [
            "a.k Plural(\"one\")= a",
            "a.k Plural(\"few\")= b",
            "a.k Plural(\"many\")= c"
        ]
    );
    assert_eq!(
        text("tr", "a|b"),
        ["a.k Plural(\"other\")= a", "a.k Plural(\"other\")= b"]
    );
    assert_eq!(text("ar", "a|b|c|d|e|f").len(), 6);
    assert_eq!(
        text("nl", "{0} Geen|[1,*]  :count stuks |[*,-1] min|{1] een"),
        [
            "a.k Count { from: Some(0), to: Some(0) }= Geen",
            "a.k Count { from: Some(1), to: None }= :count stuks",
            "a.k Count { from: None, to: Some(-1) }= min",
            "a.k Count { from: Some(1), to: Some(1) }= een",
        ]
    );
    // What Laravel does not read as a count is text.
    assert_eq!(
        text("nl", "{x} a|[1,a] b|{1 c|[1[2] d|[1"),
        [
            "a.k Plural(\"one\")= {x} a",
            "a.k Plural(\"other\")= [1,a] b",
            "a.k Plural(\"other\")= {1 c",
            "a.k Plural(\"other\")= [1[2] d",
            "a.k Plural(\"other\")= [1",
        ]
    );
}

#[test]
fn a_text_in_another_syntax_keeps_its_pipes() {
    let files = CatalogFiles {
        syntax: Syntax::Icu,
        ..catalog("lang/{locale}/*.php")
    };
    let project = Project {
        source: tag("nl"),
        locales: vec![],
        catalogs: vec![],
        roots: vec![],
    };
    let places = places(&project, &files, &["lang/nl/a.php".to_owned()]);
    let text = "<?php return ['k' => 'a|b'];";
    let file = File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    };
    let read = format().read(&file).expect("it is read");
    assert_eq!(read[0].entries[0].message, Message::new(Syntax::Icu, "a|b"));
    let mut entry = read[0].entries[0].clone();
    entry.message.variants[0].text = "a|c".to_owned();
    let change = |entry: Entry| [put_in("nl", entry)];
    assert_eq!(
        format().write(&file, &change(entry.clone())),
        Ok("<?php return ['k' => 'a|c'];".to_owned())
    );
    entry
        .message
        .variants
        .push(entry.message.variants[0].clone());
    entry.message.variants[0].when = vec![When::Plural("one".to_owned())];
    assert_eq!(
        format()
            .write(&file, &change(entry))
            .map_err(|error| error.to_string()),
        Err(
            "`a.k` cannot be written: a text in this syntax keeps its variants in itself"
                .to_owned()
        )
    );
}

#[test]
fn variants_are_written_as_laravel_reads_them() {
    let text = "<?php return [\n    'k' => '{0}  Geen |[1,*] :count stuks',\n];\n";
    let k = |texts: &[(Option<When>, &str)]| put_in("nl", entry("a.k", texts));
    let new = |texts: &[(Option<When>, &str)]| put_in("nl", entry("a.n", texts));
    assert_eq!(
        each(
            text,
            vec![
                k(&[
                    (count(Some(0), Some(0)), "Niets"),
                    (count(Some(1), None), ":count stuks")
                ]),
                k(&[
                    (count(Some(0), Some(0)), "Geen"),
                    (count(Some(2), None), ":count stuks")
                ]),
                new(&[
                    (count(Some(0), Some(0)), ""),
                    (count(None, Some(5)), "few"),
                    (plural("other"), "b")
                ]),
                new(&[
                    (plural("one"), "a"),
                    (plural("other"), "b"),
                    (plural("other"), "c")
                ]),
            ]
        ),
        [
            "<?php return [\n    'k' => '{0}  Niets |[1,*] :count stuks',\n];\n",
            "<?php return [\n    'k' => '{0}  Geen |[2,*] :count stuks',\n];\n",
            "<?php return [\n    'k' => '{0}  Geen |[1,*] :count stuks',\n    'n' => '{0} |[*,5] few|b',\n];\n",
            "<?php return [\n    'k' => '{0}  Geen |[1,*] :count stuks',\n    'n' => 'a|b|c',\n];\n",
        ]
    );
    let refused = |texts: &[(Option<When>, &str)]| each(text, vec![new(texts)]).remove(0);
    let ordinal = Some(When::Ordinal("one".to_owned()));
    let cases: [(Texts<'_>, &str); 9] = [
        (
            vec![(None, "a|b")],
            "a `|` parts the plurals of a Laravel text",
        ),
        (
            vec![(plural("one"), "a")],
            "Laravel shows one text always, or one of several",
        ),
        (vec![], "Laravel shows one text always, or one of several"),
        (
            vec![(plural("one"), "a"), (plural("other"), "b|c")],
            "a `|` parts the plurals of a Laravel text",
        ),
        (
            vec![(plural("other"), "a"), (plural("one"), "b")],
            "Laravel picks a plural by its place, and place 1 is for `one` in nl, not `other`",
        ),
        (
            vec![(plural("one"), "a"), (plural("few"), "b")],
            "Laravel picks a plural by its place, and place 2 is for `other` in nl, not `few`",
        ),
        (
            vec![(count(Some(1), Some(1)), " a"), (plural("other"), "b")],
            "Laravel takes the space off a text after a count",
        ),
        (
            vec![(plural("one"), "{1} a"), (plural("other"), "b")],
            "a plural cannot start with what Laravel reads as a count",
        ),
        (
            vec![(ordinal, "a"), (plural("other"), "b")],
            "Laravel has plurals and counts, and no other variants",
        ),
    ];
    for (texts, why) in cases {
        assert_eq!(refused(&texts), format!("`a.n` cannot be written: {why}"));
    }
    let mut both = entry("a.n", &[(plural("one"), "a"), (plural("other"), "b")]);
    both.message.variants[0]
        .when
        .push(When::Plural("few".to_owned()));
    assert_eq!(
        each(text, vec![put_in("nl", both)]),
        ["`a.n` cannot be written: Laravel gives a text one condition"]
    );
}

#[test]
fn a_changed_text_keeps_its_quotes_and_escapes() {
    let text = r#"<?php return [
    'a' => 'it\'s :name',
    'b' => "tab\there \"quoted\"",
    'c' => <<<EOT
    Hello
    EOT,
    'd' => 'a\b',
    'e' => "$5",
    'f' => "\xc3\xa9",
    'g' => b'bytes',
    'h' => "\q \v\e\f\x41\101 end",
    'i' => "a$5",
];
"#;
    let changed = each(
        text,
        vec![
            put("a.a", "it's :nameZ"),
            put("a.b", "tab\there \"quoted\" now"),
            put("a.b", "tab\nhere \"quoted\""),
            put("a.c", "Bye"),
            put("a.d", "a\\'b"),
            put("a.e", "$a5"),
            put("a.f", "è"),
            put("a.g", "bits"),
            put("a.b", "\u{1} \r\\ $"),
            put("a.h", "\\q \u{b}\u{1b}\u{c}AA END\t"),
            put("a.i", "a{$5"),
        ],
    );
    let lines: Vec<&str> = changed
        .iter()
        .map(|written| {
            written
                .lines()
                .find(|line| !text.contains(*line))
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(
        lines,
        [
            r"    'a' => 'it\'s :nameZ',",
            r#"    'b' => "tab\there \"quoted\" now","#,
            r#"    'b' => "tab\nhere \"quoted\"","#,
            "    'c' => 'Bye',",
            r"    'd' => 'a\\\'b',",
            r#"    'e' => "\$a5","#,
            r#"    'f' => "è","#,
            "    'g' => b'bits',",
            r#"    'b' => "\u{1} \r\\ \$","#,
            r#"    'h' => "\q \v\e\f\x41\101 END\t","#,
            r#"    'i' => "a{\$5","#,
        ]
    );
    for written in &changed {
        assert!(read("lang/nl/a.php", written).is_ok(), "{written}");
    }
}

#[test]
fn a_new_key_is_written_in_the_files_own_style() {
    let text = "<?php\n\nreturn [\n    'b' => 'B',\n    'a' => [\n        'x' => 'X',\n    ],\n    'e' => [],\n];\n";
    assert_eq!(
        each(
            text,
            vec![
                put("a.c", "C's"),
                put("a.a.y", "Y"),
                put("a.d.e", "E"),
                put("a.e.f", "F"),
                put("a.b.z", "Z")
            ]
        ),
        [
            "<?php\n\nreturn [\n    'b' => 'B',\n    'a' => [\n        'x' => 'X',\n    ],\n    'e' => [],\n    'c' => 'C\\'s',\n];\n",
            "<?php\n\nreturn [\n    'b' => 'B',\n    'a' => [\n        'x' => 'X',\n        'y' => 'Y',\n    ],\n    'e' => [],\n];\n",
            "<?php\n\nreturn [\n    'b' => 'B',\n    'a' => [\n        'x' => 'X',\n    ],\n    'e' => [],\n    'd' => [\n        'e' => 'E',\n    ],\n];\n",
            "<?php\n\nreturn [\n    'b' => 'B',\n    'a' => [\n        'x' => 'X',\n    ],\n    'e' => [\n        'f' => 'F',\n    ],\n];\n",
            "`a.b.z` cannot be written: another message is where its name leads",
        ]
    );
}

#[test]
fn a_new_key_goes_where_its_order_puts_it() {
    let text = "<?php return [\n    'a' => 'A',\n    /** About c. */\n    'c' => 'C',\n];\n";
    assert_eq!(
        each(
            text,
            vec![put("a.b", "B"), put("a.0", "0"), put("a.d", "D")]
        ),
        [
            "<?php return [\n    'a' => 'A',\n    'b' => 'B',\n    /** About c. */\n    'c' => 'C',\n];\n",
            "<?php return [\n    '0' => '0',\n    'a' => 'A',\n    /** About c. */\n    'c' => 'C',\n];\n",
            "<?php return [\n    'a' => 'A',\n    /** About c. */\n    'c' => 'C',\n    'd' => 'D',\n];\n",
        ]
    );
}

#[test]
fn a_file_of_laravel_4_keeps_its_tabs_arrows_and_double_quotes() {
    let text = "<?php\r\n\r\nreturn array(\r\n\t\"short\"    => \"S\",\r\n\t\"longer\"   => \"L\" // note\r\n);\r\n";
    assert_eq!(
        each(
            text,
            vec![
                put("a.mid", "M"),
                put("a.n.x", "X"),
                put("a.waytoolongkey", "W"),
                put("a.it", "it's")
            ]
        ),
        [
            "<?php\r\n\r\nreturn array(\r\n\t\"short\"    => \"S\",\r\n\t\"longer\"   => \"L\", // note\r\n\t\"mid\"      => \"M\"\r\n);\r\n",
            "<?php\r\n\r\nreturn array(\r\n\t\"short\"    => \"S\",\r\n\t\"longer\"   => \"L\", // note\r\n\t\"n\"        => array(\r\n\t\t\"x\" => \"X\"\r\n\t)\r\n);\r\n",
            "<?php\r\n\r\nreturn array(\r\n\t\"short\"    => \"S\",\r\n\t\"longer\"   => \"L\", // note\r\n\t\"waytoolongkey\" => \"W\"\r\n);\r\n",
            "<?php\r\n\r\nreturn array(\r\n\t\"short\"    => \"S\",\r\n\t\"longer\"   => \"L\", // note\r\n\t\"it\"       => \"it's\"\r\n);\r\n",
        ]
    );
    // Taking the new one out again gives the file back.
    let added = write("lang/nl/a.php", text, &[put("a.mid", "M")]).expect("it is written");
    assert_eq!(
        write("lang/nl/a.php", &added, &[remove("a.mid")]),
        Ok(text.to_owned())
    );
}

#[test]
fn an_array_on_one_line_stays_on_one_line() {
    let text = "<?php return ['a' => 'A', 'b' => 'B'];";
    assert_eq!(
        each(
            text,
            vec![
                put("a.c", "C"),
                put("a.0", "0"),
                put("a.ab", "X"),
                put("a.x.y", "Y"),
                remove("a.a"),
                remove("a.b")
            ]
        ),
        [
            "<?php return ['a' => 'A', 'b' => 'B', 'c' => 'C'];",
            "<?php return ['0' => '0', 'a' => 'A', 'b' => 'B'];",
            "<?php return ['a' => 'A', 'ab' => 'X', 'b' => 'B'];",
            "<?php return ['a' => 'A', 'b' => 'B', 'x' => ['y' => 'Y']];",
            "<?php return ['b' => 'B'];",
            "<?php return ['a' => 'A'];",
        ]
    );
    assert_eq!(
        each(
            "<?php return ['a'=>'A',];",
            vec![put("a.b", "B"), remove("a.a")]
        ),
        ["<?php return ['a'=>'A', 'b'=>'B',];", "<?php return [];"]
    );
    assert_eq!(
        each("<?php return [ 'a' => 'A' /* c */ ];", vec![remove("a.a")]),
        ["<?php return [  /* c */ ];"]
    );
}

#[test]
fn an_empty_array_takes_a_line_for_each_key() {
    let empty = format().empty(&tag("en"), &tag("nl"));
    assert_eq!(
        each(&empty, vec![put("a.a", "A"), put("a.b.c", "C")]),
        [
            "<?php\n\nreturn [\n    'a' => 'A',\n];\n",
            "<?php\n\nreturn [\n    'b' => [\n        'c' => 'C',\n    ],\n];\n",
        ]
    );
    assert_eq!(
        each(
            "<?php return [\n    // Nothing yet.\n];",
            vec![put("a.a", "A")]
        ),
        ["<?php return [\n    // Nothing yet.\n    'a' => 'A',\n];"]
    );
    assert_eq!(
        each("<?php return [/* Nothing yet. */];", vec![put("a.a", "A")]),
        ["<?php return [/* Nothing yet. */\n    'a' => 'A',\n];"]
    );
}

#[test]
fn a_key_is_taken_out_with_its_lines() {
    let text = "<?php return [\n    'a' => 'A', // first\n    /**\n     * About b.\n     */\n    'b' => 'B',\n    'c' => [\n        'd' => 'D',\n    ],\n    'e' => 'E' # last\n];\n";
    assert_eq!(
        each(
            text,
            vec![
                remove("a.b"),
                remove("a.c.d"),
                remove("a.e"),
                remove("a.a"),
                remove("a.x"),
                remove("a.c")
            ]
        ),
        [
            "<?php return [\n    'a' => 'A', // first\n    'c' => [\n        'd' => 'D',\n    ],\n    'e' => 'E' # last\n];\n",
            "<?php return [\n    'a' => 'A', // first\n    /**\n     * About b.\n     */\n    'b' => 'B',\n    'e' => 'E' # last\n];\n",
            "<?php return [\n    'a' => 'A', // first\n    /**\n     * About b.\n     */\n    'b' => 'B',\n    'c' => [\n        'd' => 'D',\n    ]\n];\n",
            "<?php return [\n    /**\n     * About b.\n     */\n    'b' => 'B',\n    'c' => [\n        'd' => 'D',\n    ],\n    'e' => 'E' # last\n];\n",
            text,
            text,
        ]
    );
    assert_eq!(
        each("<?php return [\n    'a' => 'A',\n];\n", vec![remove("a.a")]),
        ["<?php return [];\n"]
    );
    assert_eq!(
        each(
            "<?php return [\n    'a' => 'A', /* a\n    b */\n    'b' => 'B',\n];\n",
            vec![remove("a.a")]
        ),
        ["<?php return [\n    'b' => 'B',\n];\n"]
    );
    assert_eq!(
        each(
            "<?php return [\n    'a' => 'A',\n    'b' => 'B',\n    'a' => 'A2',\n];\n",
            vec![remove("a.a")]
        ),
        ["<?php return [\n    'b' => 'B',\n];\n"]
    );
    assert_eq!(
        each(
            "<?php return [\n    'a' => 'A', 'b' => 'B',\n    'c' => 'C'];\n",
            vec![
                remove("a.b"),
                remove("a.c"),
                put("a.ab", "X"),
                put("a.d", "D")
            ]
        ),
        [
            "<?php return [\n    'a' => 'A',\n    'c' => 'C'];\n",
            "<?php return [\n    'a' => 'A', 'b' => 'B'];\n",
            "<?php return [\n    'a' => 'A', 'ab' => 'X', 'b' => 'B',\n    'c' => 'C'];\n",
            "<?php return [\n    'a' => 'A', 'b' => 'B',\n    'c' => 'C', 'd' => 'D'];\n",
        ]
    );
}

#[test]
fn lists_and_numbers_are_keys_too() {
    let text = "<?php return [\n    'list' => ['zero', 'one'],\n    7 => 'seven',\n];\n";
    assert_eq!(
        each(
            text,
            vec![
                put("a.list.1", "een"),
                put("a.7", "zeven"),
                put("a.list.2", "two")
            ]
        ),
        [
            "<?php return [\n    'list' => ['zero', 'een'],\n    7 => 'seven',\n];\n",
            "<?php return [\n    'list' => ['zero', 'one'],\n    7 => 'zeven',\n];\n",
            "<?php return [\n    'list' => ['zero', 'one', '2' => 'two'],\n    7 => 'seven',\n];\n",
        ]
    );
}

#[test]
fn a_key_with_a_dot_in_a_name_keeps_its_dots() {
    let text = "<?php return [\n    'a.b' => 'X',\n];\n";
    assert_eq!(
        each(text, vec![put("a.a.b", "Y"), put("a.c.d", "Z")]),
        [
            "<?php return [\n    'a.b' => 'Y',\n];\n",
            "<?php return [\n    'a.b' => 'X',\n    'c.d' => 'Z',\n];\n",
        ]
    );
}

#[test]
fn changes_are_made_in_turn() {
    let text = "<?php return [\n    'a' => 'A',\n];\n";
    assert_eq!(
        write(
            "lang/nl/a.php",
            text,
            &[
                put("a.b", "B"),
                put("a.b", "C"),
                put("a.a", "A"),
                remove("a.a")
            ]
        ),
        Ok("<?php return [\n    'b' => 'C',\n];\n".to_owned())
    );
}

/// Whether PHP works anything out in the double-quoted texts of `php`: a `$`
/// before `{`, `_` or a letter, or a `{` before `$`, with no backslash before.
fn interpolates(php: &str) -> bool {
    let mut characters = php.chars().peekable();
    while let Some(character) = characters.next() {
        match (character, characters.peek().copied()) {
            ('\\', Some(_)) => {
                characters.next();
            }
            ('$', Some(next)) if next == '{' || next == '_' || next.is_alphabetic() => return true,
            ('{', Some('$')) => return true,
            _ => {}
        }
    }
    false
}

#[test]
fn a_changed_text_never_has_php_work_something_out() {
    let changed = |text: &str, new: &str| {
        let written = write("lang/nl/a.php", text, &[put("a.k", new)]).expect("it is written");
        assert!(!interpolates(&written), "{written}");
        assert_eq!(texts("lang/nl/a.php", &written), [format!("a.k = {new}")]);
        written
    };
    // The `{` after a `$` the file keeps.
    assert_eq!(
        changed(
            "<?php return ['k' => \"Pay $ now\"];",
            "Pay ${system('id')}"
        ),
        "<?php return ['k' => \"Pay \\${system('id')}\"];"
    );
    // The `{` a kept part of the text starts with, after a kept `$`.
    assert_eq!(
        changed("<?php return ['k' => \"x$ {y}\"];", "x${y}"),
        "<?php return ['k' => \"x\\${y}\"];"
    );
    // A kept `{` before a kept `$`.
    assert_eq!(
        changed("<?php return ['k' => \"{ $5\"];", "{$5"),
        "<?php return ['k' => \"{\\$5\"];"
    );
    // A backslash the file kept, which would end up before the quote.
    assert_eq!(
        changed("<?php return ['k' => \"a\\q\"];", "a\\"),
        "<?php return ['k' => \"a\\\\\"];"
    );
}

#[test]
fn a_text_php_works_out_is_no_message() {
    for value in ["\"x ${y}\"", "\"x {$y}\"", "\"x $y\""] {
        let text = format!("<?php return ['k' => {value}];");
        assert_eq!(
            texts("lang/nl/a.php", &text),
            Vec::<String>::new(),
            "{value}"
        );
        let kept = file("lang/nl/a.php", &text, |file| format().kept(file)).expect("it is read");
        assert_eq!(kept[0].what, "a text with PHP in it", "{value}");
    }
}

#[test]
fn a_catalog_names_its_namespace_where_its_directory_does_not() {
    let path = "Modules/DriftAlerts/Resources/lang/nl/alert.php";
    let text = "<?php\n\nreturn [\n    'title' => 'Afwijking',\n    'n' => strtoupper('x'),\n];\n";
    let files = CatalogFiles {
        namespace: Some("drift-alerts".to_owned()),
        ..catalog("Modules/DriftAlerts/Resources/lang/{locale}/*.php")
    };
    let project = Project {
        source: tag("nl"),
        locales: vec![],
        catalogs: vec![],
        roots: vec![],
    };
    let places = places(&project, &files, &[path.to_owned()]);
    let file = File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    };
    let catalogs = format().read(&file).expect("it is read");
    let keys: Vec<&str> = catalogs[0]
        .entries
        .iter()
        .map(|entry| entry.key.as_str())
        .collect();
    assert_eq!(keys, ["drift-alerts::alert.title"]);
    assert_eq!(
        catalogs[0].namespace.as_deref(),
        Some("drift-alerts::alert")
    );
    let kept = format().kept(&file).expect("it is read");
    assert_eq!(kept[0].key, Some(Key::new("drift-alerts::alert.n")));
    let written = format()
        .write(&file, &[put("drift-alerts::alert.body", "Melding")])
        .expect("it is written");
    assert!(written.contains("    'body' => 'Melding',\n"), "{written}");
    // The directory's own name is no key of this catalog.
    let refused = format().write(&file, &[put("driftalerts::alert.body", "Melding")]);
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn a_new_count_is_written_as_laravel_reads_it() {
    let text = "<?php return [\n    'a' => ['n' => '{0}  None |[1,5]  Some'],\n];\n";
    let counted = |key: &str, some: &str| {
        let texts = [
            (count(Some(0), Some(0)), "None"),
            (count(Some(1), Some(5)), some),
        ];
        put_in("nl", entry(key, &texts))
    };
    assert_eq!(
        each(text, vec![counted("a.b", "Few"), counted("a.a.n", "Few")]),
        [
            "<?php return [\n    'a' => ['n' => '{0}  None |[1,5]  Some'],\n    'b' => '{0} None|[1,5] Few',\n];\n",
            // One it has keeps the space it was written with.
            "<?php return [\n    'a' => ['n' => '{0}  None |[1,5]  Few'],\n];\n",
        ]
    );
}

#[test]
fn a_name_that_leads_through_a_text_or_to_an_array_is_no_message() {
    let text = "<?php return [\n    'a' => 'A',\n    'b' => 'B',\n    'c' => ['d' => 'D'],\n];\n";
    assert_eq!(
        each(
            text,
            vec![
                remove("a.a.b"),
                put("a.a.b", "X"),
                put("a.c", "X"),
                remove("a.c")
            ]
        ),
        [
            text,
            "`a.a.b` cannot be written: another message is where its name leads",
            "`a.c` cannot be written: another message is where its name leads",
            text,
        ]
    );
}

#[test]
fn the_array_a_file_returns_is_not_one_a_function_in_it_returns() {
    let text = "<?php\nfunction f() { return ['x' => 'X']; }\nreturn ['a' => 'A'];\n";
    assert_eq!(texts("lang/nl/a.php", text), ["a.a = A"]);
}

#[test]
fn a_key_leads_through_as_many_arrays_as_are_read() {
    let name = |length: usize| format!("a.{}", vec!["k"; length].join("."));
    let empty = "<?php\n\nreturn [];\n";
    let deepest = write("lang/nl/a.php", empty, &[put(&name(48), "X")]).expect("it is written");
    assert_eq!(
        texts("lang/nl/a.php", &deepest),
        [format!("{} = X", name(48))]
    );
    assert_eq!(
        each(empty, vec![put(&name(49), "X")]),
        [format!(
            "`{}` cannot be written: its key leads through too many arrays",
            name(49)
        )]
    );
}

#[test]
fn a_key_written_very_many_times_is_not_taken_out() {
    let copies =
        |count: usize| format!("<?php return [\n{}];\n", "    'a' => 'A',\n".repeat(count));
    assert_eq!(
        each(&copies(100), vec![remove("a.a")]),
        ["<?php return [];\n"]
    );
    assert_eq!(
        each(&copies(101), vec![remove("a.a")]),
        ["`a.a` cannot be written: it is written too many times to be taken out"]
    );
}

#[test]
fn a_new_key_is_aligned_only_where_the_others_are() {
    // Two keys of one length say nothing of a column, nor does one key of an
    // order.
    assert_eq!(
        each(
            "<?php return [\n    'ab'  => 'A',\n    'cd'  => 'C',\n];\n",
            vec![put("a.e", "E")]
        ),
        ["<?php return [\n    'ab'  => 'A',\n    'cd'  => 'C',\n    'e' => 'E',\n];\n"]
    );
    assert_eq!(
        each(
            "<?php return [\n    'b' => 'B',\n];\n",
            vec![put("a.a", "A")]
        ),
        ["<?php return [\n    'b' => 'B',\n    'a' => 'A',\n];\n"]
    );
    // An arrow with a comment beside it is not one to write another like.
    for arrow in ["/* c */=>", "=>/* c */"] {
        let text = format!("<?php return ['a'{arrow}'A', 'b' => 'B'];");
        assert_eq!(
            each(&text, vec![put("a.c", "C")]),
            [format!(
                "<?php return ['a'{arrow}'A', 'b' => 'B', 'c' => 'C'];"
            )]
        );
    }
}

#[test]
fn what_is_between_two_keys_on_one_line_is_not_written_twice() {
    assert_eq!(
        each(
            "<?php return ['a' => 'A', /* b */ 'b' => 'B'];",
            vec![put("a.c", "C")]
        ),
        ["<?php return ['a' => 'A', /* b */ 'b' => 'B', 'c' => 'C'];"]
    );
    assert_eq!(
        each(
            "<?php return ['a' => 'A',\t'b' => 'B'];",
            vec![put("a.c", "C")]
        ),
        ["<?php return ['a' => 'A',\t'b' => 'B',\t'c' => 'C'];"]
    );
}

#[test]
fn a_comma_is_found_after_every_kind_of_comment() {
    for comment in [
        "// a, b\n    ",
        "# a, b\n    ",
        "/* a, b */",
        "/**/ /* // */ # */\n  // x\n",
    ] {
        let text = format!("<?php return [\n    'a' => 'A' {comment},\n];\n");
        assert_eq!(
            each(&text, vec![put("a.b", "B")]),
            [format!(
                "<?php return [\n    'a' => 'A' {comment},\n    'b' => 'B',\n];\n"
            )]
        );
    }
    for comment in ["// b", "# b", "/* b */", "/* b */ // c"] {
        let text = format!("<?php return [\n    'a' => 'A', {comment}\n    'c' => 'C',\n];\n");
        assert_eq!(
            each(&text, vec![remove("a.a")]),
            ["<?php return [\n    'c' => 'C',\n];\n"],
            "{comment}"
        );
    }
}

#[test]
fn only_the_comment_right_above_a_key_is_its_own() {
    let text = |above: &str| {
        format!("<?php return [\n    'a' => 'A',\n{above}    'b' => 'B',\n    'c' => 'C',\n];\n")
    };
    for (above, left) in [
        ("    /** b */\n", ""),
        ("    /* b */\n", "    /* b */\n"),
        ("    /** a */ /* b */\n", "    /** a */ /* b */\n"),
        ("    /** a */\n    /** b */\n", "    /** a */\n"),
        ("    /** a */\n    // b\n", "    /** a */\n    // b\n"),
    ] {
        let without = format!("<?php return [\n    'a' => 'A',\n{left}    'c' => 'C',\n];\n");
        assert_eq!(
            each(&text(above), vec![remove("a.b")]),
            [without],
            "{above}"
        );
    }
}

#[test]
fn an_apostrophe_is_written_as_the_file_writes_it() {
    let text = |own: &str| format!("<?php return ['a' => 'A', 'b' => 'B', 'c' => {own}];");
    for (own, new) in [
        ("\"it's\"", "\"don't\""),
        ("\"its\"", "'don\\'t'"),
        ("\"it's\", 'd' => \"its\"", "\"don't\""),
    ] {
        let expected = text(&format!("{own}, 'e' => {new}"));
        assert_eq!(each(&text(own), vec![put("a.e", "don't")]), [expected]);
    }
}

#[test]
fn every_escape_is_kept_where_the_text_around_it_changes() {
    // Each is written otherwise than Reef would, so what is kept shows.
    let escapes = r"\x41\n\t\r\v\e\f\\\$\x4g\101\1018\7\541\u{e9}\q\u41}\xg";
    let said = "A\n\t\r\u{b}\u{1b}\u{c}\\$\u{4}gAA8\u{7}aé\\q\\u41}\\xg";
    let text = format!("<?php return ['a' => \"{escapes}\"];");
    assert_eq!(texts("lang/nl/a.php", &text), [format!("a.a = {said}")]);
    assert_eq!(
        each(
            &text,
            vec![
                put("a.a", &format!("{said}!")),
                put("a.a", &format!("!{said}")),
                put("a.a", &format!("{said}{said}")),
            ]
        ),
        [
            format!("<?php return ['a' => \"{escapes}!\"];"),
            format!("<?php return ['a' => \"!{escapes}\"];"),
            format!(
                "<?php return ['a' => \"{escapes}{}\"];",
                r"A\n\t\r\u{b}\u{1b}\u{c}\\\$\u{4}gAA8\u{7}aé\\q\\u41}\\xg"
            ),
        ]
    );
    // A character that is there twice and goes once, and one beside another.
    assert_eq!(
        each(
            r#"<?php return ['a' => "\x41\x41"];"#,
            vec![put("a.a", "A"), put("a.a", "ABA")]
        ),
        [
            r#"<?php return ['a' => "\x41"];"#,
            r#"<?php return ['a' => "\x41B\x41"];"#,
        ]
    );
    // Beside `\x4`, a digit would be part of it.
    assert_eq!(
        each(
            r#"<?php return ['a' => "\x4"];"#,
            vec![put("a.a", "\u{4}1")]
        ),
        [r#"<?php return ['a' => "\u{4}1"];"#]
    );
    // A byte that is no character on its own.
    assert_eq!(
        each(
            r#"<?php return ['a' => "\xc3\xa9 \x41"];"#,
            vec![put("a.a", "é B")]
        ),
        [r#"<?php return ['a' => "é B"];"#]
    );
}

#[test]
fn the_line_of_what_is_kept_is_counted_from_one() {
    let text = "<?php return ['a' => 1,\n\n'b' => 2, 'c' => f(),\r\n    'd' => 3];\n";
    let kept = file("lang/nl/a.php", text, |file| format().kept(file)).expect("it is read");
    let lines: Vec<usize> = kept.iter().map(|kept| kept.line).collect();
    assert_eq!(lines, [1, 3, 3, 4]);
}
