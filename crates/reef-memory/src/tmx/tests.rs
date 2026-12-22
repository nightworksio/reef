use reef_model::When;

use super::*;
use crate::memory::Memory;
use crate::testing::{instant, locale, plain, plurals, still};
use crate::unit::Provenance;

const OMEGAT: &[u8] = include_bytes!("../../tests/tmx/omegat.tmx");
const MEMOQ: &[u8] = include_bytes!("../../tests/tmx/memoq.tmx");
const OKAPI: &[u8] = include_bytes!("../../tests/tmx/okapi.tmx");
const TRADOS: &[u8] = include_bytes!("../../tests/tmx/trados.tmx");

fn import_from(bytes: &[u8], source: &str, target: &str) -> Result<Import, Errors> {
    import(
        bytes,
        "sample.tmx",
        &locale(source),
        &locale(target),
        &still("2026-12-05T10:00:00Z"),
    )
}

fn pairs(import: &Import) -> Vec<(&str, &str)> {
    import
        .units
        .iter()
        .map(|unit| {
            (
                unit.source.variants[0].text.as_str(),
                unit.target.variants[0].text.as_str(),
            )
        })
        .collect()
}

#[test]
fn omegat_is_read_with_its_dates_on_the_segments() {
    let import = import_from(OMEGAT, "en", "nl").unwrap();
    let marked = [&[0xEF, 0xBB, 0xBF][..], OMEGAT].concat();
    assert_eq!(import_from(&marked, "en", "nl").unwrap(), import);
    assert_eq!(
        pairs(&import),
        [
            ("Save changes", "Wijzigingen opslaan"),
            (
                "Click <b0>Save</b0> to keep your <x1/> changes.",
                "Klik op <b0>Opslaan</b0> om je <x1/> wijzigingen te bewaren."
            ),
            (
                "These credentials do not match our records.",
                "Deze gegevens zijn niet bij ons bekend."
            ),
        ]
    );
    let first = &import.units[0];
    assert_eq!(first.at, instant("2025-03-12T09:45:12Z"));
    assert_eq!(first.origin, Origin::Import("OmegaT".to_owned()));
    assert_eq!(
        (
            first.key.as_ref(),
            first.state.as_ref(),
            first.note.as_ref()
        ),
        (None, None, None)
    );
    assert_eq!(import.skipped, 0);
    assert_eq!(
        import.ignored,
        BTreeMap::from([("file".to_owned(), 1), ("id".to_owned(), 1)])
    );
}

#[test]
fn memoq_is_read_with_regions_and_notes() {
    let import = import_from(MEMOQ, "en", "nl").unwrap();
    assert_eq!(
        pairs(&import),
        [
            (
                "Your invoice of {{amount}} is due on {{date}} & can be paid online.",
                "Uw factuur van {{amount}} vervalt op {{date}} & kan online worden betaald."
            ),
            (
                "<b>Note:</b> prices include VAT",
                "<b>Let op:</b> prijzen zijn inclusief btw"
            ),
        ]
    );
    assert_eq!(
        import.units[0].note.as_deref(),
        Some("Shown on the invoice page.")
    );
    assert_eq!(import.units[0].at, instant("2024-09-18T14:12:03Z"));
    assert_eq!(import.skipped, 1);
    assert_eq!(import.ignored.get("client"), Some(&2));
    let german = import_from(MEMOQ, "en-GB", "de").unwrap();
    assert_eq!(pairs(&german), [("Only in English", "Nur auf Deutsch")]);
    let none = import_from(MEMOQ, "en-US", "nl").unwrap();
    assert_eq!((none.units.len(), none.skipped), (0, 3));
}

#[test]
fn okapi_is_read_with_sub_flows_cdata_references_and_lines() {
    let import = import_from(OKAPI, "en", "nl").unwrap();
    assert_eq!(
        pairs(&import),
        [
            (
                "Welcome, {0}! You have %d new messages.",
                "Welkom, {0}! Je hebt %d nieuwe berichten."
            ),
            (
                r#"See <img alt="the logo"> above"#,
                r#"Zie <img alt="het logo"> hierboven"#
            ),
            (
                "Use <code> & \"quotes\" \u{2014} \u{2026} 'ok'",
                "Gebruik <code> & \"aanhalingstekens\" \u{2014} \u{2026} 'ok'"
            ),
            ("First line\nsecond line", "Eerste regel\ntweede regel"),
        ]
    );
    assert_eq!(import.units[0].origin, Origin::Import("okapi".to_owned()));
    assert_eq!(import.units[0].at, instant("2026-12-05T10:00:00Z"));
}

#[test]
fn trados_is_read_from_utf_16_with_its_line_ends_made_plain() {
    let import = import_from(TRADOS, "en-US", "nl-NL").unwrap();
    assert_eq!(
        pairs(&import),
        [
            (
                "Click Save to keep your changes.",
                "Klik op Opslaan om uw wijzigingen te bewaren."
            ),
            (
                "You have 3 unread messages.",
                "U hebt 3 ongelezen berichten."
            ),
        ]
    );
    assert_eq!(import.units[0].at, instant("2024-03-12T08:20:00Z"));
    assert_eq!(import.ignored.get("x-Origin"), Some(&2));
    let big_endian: Vec<u8> = TRADOS[2..]
        .chunks(2)
        .flat_map(|pair| [pair[1], pair[0]])
        .collect();
    for bytes in [
        [&[0xFE, 0xFF][..], &big_endian].concat(),
        big_endian.clone(),
        TRADOS[2..].to_vec(),
    ] {
        assert_eq!(
            pairs(&import_from(&bytes, "en-US", "nl-NL").unwrap()).len(),
            2
        );
    }
}

#[test]
fn a_memory_exported_and_imported_is_the_same_memory() {
    let mut memory = Memory::new(locale("en"), locale("pl"));
    let clock = still("2026-12-05T10:00:00Z");
    let full = Provenance {
        origin: Origin::Human(Some("ana \"a&b\"".to_owned())),
        key: Some(reef_model::Key::new("files.count")),
        note: Some("Shown <after> a & b\r\nupload".to_owned()),
        state: Some(reef_model::State::new("reviewed")),
    };
    let english = plurals(
        Syntax::Plain,
        &[("one", ":count file"), ("other", ":count files")],
    );
    let polish = plurals(
        Syntax::Plain,
        &[
            ("one", ":count plik"),
            ("few", ":count pliki"),
            ("many", ":count plików"),
            ("other", ":count pliku"),
        ],
    );
    memory.learn(english, polish, full, &clock);
    memory.learn(
        plain("Hello <b>:name</b></i><br/> %s <u>x"),
        plain("Cześć <b>:name</b></i><br/> %s <u>x"),
        Provenance::by(Origin::Engine("deepl".to_owned())),
        &clock,
    );
    memory.learn(
        Message::new(
            Syntax::Icu,
            "{n, plural, one {# <b>file</b>} other {# files}}",
        ),
        Message::new(Syntax::Icu, "{n, plural, one {# plik} other {# pliku}}"),
        Provenance::by(Origin::Import("OmegaT".to_owned())),
        &clock,
    );
    memory.learn(
        Message::new(Syntax::Mf2, "Hi {$name}"),
        Message::new(Syntax::Mf2, "Cześć {$name}"),
        Provenance::by(Origin::Human(None)),
        &clock,
    );
    let single_into_variants = Message {
        syntax: Syntax::Plain,
        variants: vec![
            reef_model::Variant {
                when: vec![When::Is {
                    what: "device".to_owned(),
                    value: "mac".to_owned(),
                }],
                text: "Klik".to_owned(),
            },
            reef_model::Variant {
                when: vec![],
                text: "Tik".to_owned(),
            },
        ],
    };
    memory.learn(
        plain("Tap"),
        single_into_variants,
        Provenance::by(Origin::Human(None)),
        &clock,
    );
    let export = export(&memory);
    assert_eq!(export.left_out.len(), 0);
    let import = import(
        export.text.as_bytes(),
        "en-pl.tmx",
        &locale("en"),
        &locale("pl"),
        &clock,
    )
    .unwrap();
    assert_eq!((import.skipped, import.ignored.len()), (0, 0));
    let mut back = Memory::new(locale("en"), locale("pl"));
    for unit in import.units {
        back.insert(unit);
    }
    assert_eq!(back.compacted(), memory.compacted());
    assert_eq!(super::export(&back).text, export.text);
}

#[test]
fn the_units_of_variants_are_numbered_from_one() {
    let mut memory = Memory::new(locale("en"), locale("nl"));
    memory.learn(
        plurals(
            Syntax::Plain,
            &[("one", ":count file"), ("other", ":count files")],
        ),
        plurals(
            Syntax::Plain,
            &[("one", ":count bestand"), ("other", ":count bestanden")],
        ),
        Provenance::by(Origin::Human(None)),
        &still("2026-12-05T10:00:00Z"),
    );
    let text = export(&memory).text;
    assert!(
        text.contains("<prop type=\"x-reef-unit\">1</prop>"),
        "{text}"
    );
    assert!(
        !text.contains("<prop type=\"x-reef-unit\">0</prop>"),
        "{text}"
    );
}

#[test]
fn a_placeholder_of_messageformat_is_written_as_it_is() {
    let mut memory = Memory::new(locale("en"), locale("nl"));
    memory.learn(
        Message::new(Syntax::Mf2, "Hi {$name}"),
        Message::new(Syntax::Mf2, "Hoi {$name}"),
        Provenance::by(Origin::Human(None)),
        &still("2026-12-05T10:00:00Z"),
    );
    let text = export(&memory).text;
    assert!(text.contains("<seg>Hi {$name}</seg>"), "{text}");
    assert!(text.contains("<seg>Hoi {$name}</seg>"), "{text}");
}

#[test]
fn each_pair_of_tags_is_numbered_as_it_closes() {
    let mut memory = Memory::new(locale("en"), locale("nl"));
    memory.learn(
        plain("<i>Save</i> or <b>Cancel</b>"),
        plain("<i>Opslaan</i> of <b>Annuleren</b>"),
        Provenance::by(Origin::Engine("deepl".to_owned())),
        &still("2026-12-05T10:00:00Z"),
    );
    let text = export(&memory).text;
    let source = concat!(
        "<seg><bpt i=\"1\" x=\"1\">&lt;i&gt;</bpt>Save<ept i=\"1\">&lt;/i&gt;</ept>",
        " or <bpt i=\"2\" x=\"2\">&lt;b&gt;</bpt>Cancel<ept i=\"2\">&lt;/b&gt;</ept></seg>",
    );
    assert!(text.contains(source), "{text}");
}

#[test]
fn an_export_is_tmx_as_other_tools_read_it() {
    let mut memory = Memory::new(locale("en"), locale("nl"));
    memory.learn(
        plain("Click <b>Save</b> for :name & 3 more"),
        plain("Klik op <b>Opslaan</b> voor :name & 3 meer"),
        Provenance::by(Origin::Engine("deepl".to_owned())),
        &still("2026-12-05T10:00:00Z"),
    );
    let text = export(&memory).text;
    let expected = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<tmx version=\"1.4\">\n",
        "  <header creationtool=\"Reef\" creationtoolversion=\"0.0.0\" segtype=\"sentence\" o-tmf=\"reef\" adminlang=\"en\" srclang=\"en\" datatype=\"plaintext\"/>\n",
        "  <body>\n",
        "    <tu creationdate=\"20261205T100000Z\">\n",
        "      <prop type=\"x-reef-origin\">engine:deepl</prop>\n",
        "      <tuv xml:lang=\"en\"><seg>Click <bpt i=\"1\" x=\"1\">&lt;b&gt;</bpt>Save<ept i=\"1\">&lt;/b&gt;</ept> for <ph x=\"2\">:name</ph> &amp; 3 more</seg></tuv>\n",
        "      <tuv xml:lang=\"nl\"><seg>Klik op <bpt i=\"1\" x=\"1\">&lt;b&gt;</bpt>Opslaan<ept i=\"1\">&lt;/b&gt;</ept> voor <ph x=\"2\">:name</ph> &amp; 3 meer</seg></tuv>\n",
        "    </tu>\n",
        "  </body>\n",
        "</tmx>\n",
    );
    assert_eq!(text, expected);
}

#[test]
fn a_unit_xml_cannot_hold_is_left_out_of_an_export_and_named() {
    let clock = still("2026-12-05T10:00:00Z");
    let tabbed = || {
        let mut memory = Memory::new(locale("en"), locale("nl"));
        memory.learn(
            plain("Tab\there"),
            plain("Tab\thier"),
            Provenance::by(Origin::Human(None)),
            &clock,
        );
        memory
    };
    let whole = export(&tabbed()).text;
    assert!(whole.contains("Tab\there"));
    // Wherever the character is: in a text, around and in a placeholder or a
    // tag, for one condition, and in what is said of the unit.
    let by = || Provenance::by(Origin::Human(None));
    let cases = [
        ("\u{7} :name", plain("Bel"), by(), '\u{7}'),
        ("<b>", plain("<b title=\"\u{1}\">Bel</b>"), by(), '\u{1}'),
        ("Bell", plain(":name \u{FFFE}"), by(), '\u{FFFE}'),
        (
            "Files",
            plurals(
                Syntax::Plain,
                &[("one", "bestand"), ("other", "bestanden\u{8}")],
            ),
            by(),
            '\u{8}',
        ),
        (
            "Noted",
            plain("Genoteerd"),
            Provenance {
                note: Some("a\u{2}".to_owned()),
                ..by()
            },
            '\u{2}',
        ),
        (
            "Keyed",
            plain("Sleutel"),
            Provenance {
                key: Some(Key::new("a\u{3}")),
                ..by()
            },
            '\u{3}',
        ),
        (
            "State",
            plain("Stand"),
            Provenance {
                state: Some(State::new("a\u{4}")),
                ..by()
            },
            '\u{4}',
        ),
        (
            "Who",
            plain("Wie"),
            Provenance::by(Origin::Human(Some("a\u{5}".to_owned()))),
            '\u{5}',
        ),
        (
            "Which",
            plain("Welke"),
            Provenance::by(Origin::Engine("a\u{6}".to_owned())),
            '\u{6}',
        ),
    ];
    for (source, target, provenance, character) in cases {
        let mut memory = tabbed();
        memory.learn(plain(source), target, provenance, &clock);
        let export = export(&memory);
        assert_eq!(export.left_out.len(), 1, "{source}");
        let left = export.left_out[0];
        assert_eq!(left.unit.source.variants[0].text, source);
        assert_eq!(left.character, character);
        // The others are written as if it were not there.
        assert_eq!(export.text, whole, "{source}");
    }
}

#[test]
fn a_file_that_is_no_tmx_says_why_and_where() {
    let wrong = |text: &[u8]| {
        let errors = import_from(text, "en", "nl").unwrap_err();
        assert_eq!(errors.file, "sample.tmx");
        let mistake = &errors.mistakes[0];
        (mistake.line, mistake.what.clone(), mistake.fix.clone())
    };
    assert_eq!(
        wrong(b"\xff\xfe<\x00?"),
        (
            1,
            "this is neither UTF-8 nor UTF-16".to_owned(),
            "save the file as UTF-8".to_owned()
        )
    );
    let (line, what, _) = wrong(b"<tmx>\n\xc3\x28");
    assert_eq!(
        (line, what.as_str()),
        (2, "this is neither UTF-8 nor UTF-16")
    );
    assert_eq!(
        wrong(b"\xff\xfe\x00\xd8").1,
        "this is neither UTF-8 nor UTF-16"
    );
    assert_eq!(
        wrong(b"<?xml version=\"1.0\"?>\n<other/>"),
        (
            1,
            "this is no TMX: it has no <tmx>".to_owned(),
            "export a TMX file from the tool".to_owned()
        )
    );
    let (line, what, _) = wrong(b"<tmx>\n<body>\n</tmx>");
    assert_eq!(line, 3);
    assert!(what.starts_with("this is no XML: "), "{what}");
    let (line, what, fix) =
        wrong(b"<tmx><body>\n<tu><tuv xml:lang=\"en\"><seg>&bogus;</seg></tuv></tu></body></tmx>");
    assert_eq!(line, 2);
    assert_eq!(what, "`&bogus;` is no character XML defines");
    assert_eq!(fix, "write the character itself, or `&#` and its number");
    let (_, what, _) = wrong(b"<tmx><body><tu creationdate=\"a&bogus;\"></tu></body></tmx>");
    assert_eq!(what, "`&bogus;` is no character XML defines");
    let (_, what, _) = wrong(b"<tmx><body><tu loose creationdate=\"a\"></tu></body></tmx>");
    assert_eq!(
        what,
        "this is no XML: the markup is not written as XML writes it"
    );
    let (_, what, _) = wrong(b"<tmx><body><tu creationdate=\"a&#0;\"></tu></body></tmx>");
    assert_eq!(
        what,
        "this is no XML: a character is one XML does not allow"
    );
    let (line, what, _) =
        wrong(b"<tmx><body>\n<tu><tuv xml:lang=\"en\"><seg>a</b></seg></tuv></tu></body></tmx>");
    assert_eq!(
        (line, what.as_str()),
        (
            2,
            "this is no XML: an end tag does not close the element that is open"
        )
    );
    assert_eq!(
        wrong(b"<!DOCTYPE tmx [<!ENTITY a \"b\">]>\n<tmx/>"),
        (
            1,
            "this TMX declares what its document type holds, which is not read".to_owned(),
            "remove the declarations between `[` and `]`, or the document type".to_owned()
        )
    );
}

#[test]
fn what_a_segment_says_of_itself_is_the_units() {
    let text = concat!(
        "<!DOCTYPE tmx SYSTEM \"tmx14.dtd\">\n",
        "<tmx version=\"1.4\"><body><tu>",
        "<prop>untyped</prop>",
        "<tuv><seg>no language</seg></tuv>",
        "<tuv xml:lang=\"en\"><prop type=\"x-reef-key\">files.count</prop><note>Shown once</note><seg>a</seg></tuv>",
        "<tuv xml:lang=\"nl\"><seg>b</seg></tuv>",
        "</tu></body></tmx>",
    );
    let import = import_from(text.as_bytes(), "en", "nl").unwrap();
    assert_eq!(pairs(&import), [("a", "b")]);
    let unit = &import.units[0];
    assert_eq!(
        unit.key.as_ref().map(reef_model::Key::as_str),
        Some("files.count")
    );
    assert_eq!(unit.note.as_deref(), Some("Shown once"));
    assert_eq!(import.ignored.len(), 0);
}

#[test]
fn a_unit_with_a_wrong_property_or_date_is_named() {
    let tu = |inside: &str| {
        let text = format!(
            "<tmx><body>\n<tu{inside}<tuv xml:lang=\"en\"><seg>a</seg></tuv><tuv xml:lang=\"nl\"><seg>b</seg></tuv></tu></body></tmx>"
        );
        import_from(text.as_bytes(), "en", "nl").map(|import| import.units.len())
    };
    let what = |inside: &str| {
        let errors = tu(inside).unwrap_err();
        assert_eq!(errors.mistakes[0].line, 2);
        errors.mistakes[0].what.clone()
    };
    assert_eq!(tu(">"), Ok(1));
    assert_eq!(
        what(" changedate=\"2024-01-01\">"),
        "`2024-01-01` is no TMX date"
    );
    assert_eq!(
        what(" changedate=\"20241301T000000Z\">"),
        "`20241301T000000Z` is no TMX date"
    );
    assert_eq!(what(" changedate=\"2024\">"), "`2024` is no TMX date");
    assert!(what("><prop type=\"x-reef-origin\">robot</prop>").starts_with("`robot` is no origin"));
    assert_eq!(
        what("><prop type=\"x-reef-syntax\">fluent</prop>"),
        "`fluent` is no syntax; it is `plain`, `icu` or `mf2`"
    );
    assert_eq!(
        what("><prop type=\"x-reef-when\">=x</prop>"),
        "`=x` is a count, and `x` is no whole number or `*`"
    );
    for order in ["1", "x,1", "1,y"] {
        assert_eq!(
            what(&format!("><prop type=\"x-reef-order\">{order}</prop>")),
            format!("`{order}` is no order; it is two places, as `0,2` or `-,1`")
        );
    }
    assert_eq!(tu("><prop type=\"x-reef-syntax\">plain</prop>"), Ok(1));
}

#[test]
fn a_group_without_a_side_is_skipped() {
    let text = "<tmx><body><tu><prop type=\"x-reef-unit\">1</prop><prop type=\"x-reef-when\">one</prop><tuv xml:lang=\"en\"><seg>a</seg></tuv></tu></body></tmx>";
    let import = import_from(text.as_bytes(), "en", "nl").unwrap();
    assert_eq!((import.units.len(), import.skipped), (0, 1));
}

#[test]
fn a_unit_is_dated_by_when_it_was_changed_or_else_made() {
    let at = |dates: &str| {
        let text = format!(
            "<tmx><body><tu {dates}><tuv xml:lang=\"en\" changedate=\"20200101T000000Z\"><seg>a</seg></tuv><tuv xml:lang=\"nl\"><seg>b</seg></tuv></tu></body></tmx>"
        );
        import_from(text.as_bytes(), "en", "nl").unwrap().units[0].at
    };
    let made = "creationdate=\"20240102T030405Z\"";
    assert_eq!(at(made), instant("2024-01-02T03:04:05Z"));
    assert_eq!(
        at(&format!("{made} changedate=\"20250102T030405Z\"")),
        instant("2025-01-02T03:04:05Z")
    );
}

#[test]
fn the_forms_of_a_group_without_an_order_stay_as_the_file_has_them() {
    let form = |when: &str, source: &str, target: &str| {
        format!(
            "<tu><prop type=\"x-reef-unit\">1</prop><prop type=\"x-reef-when\">{when}</prop><tuv xml:lang=\"en\"><seg>{source}</seg></tuv><tuv xml:lang=\"nl\"><seg>{target}</seg></tuv></tu>"
        )
    };
    let forms = [
        form("one", "a file", "een bestand"),
        form("few", "few files", "enkele bestanden"),
        form("other", "files", "bestanden"),
    ];
    let text = format!("<tmx><body>{}</body></tmx>", forms.concat());
    let import = import_from(text.as_bytes(), "en", "nl").unwrap();
    assert_eq!((import.units.len(), import.skipped), (1, 0));
    let texts = |message: &Message| -> Vec<String> {
        let variants = message.variants.iter();
        variants.map(|variant| variant.text.clone()).collect()
    };
    assert_eq!(
        texts(&import.units[0].source),
        ["a file", "few files", "files"]
    );
    assert_eq!(
        texts(&import.units[0].target),
        ["een bestand", "enkele bestanden", "bestanden"]
    );
}

#[test]
fn a_unit_with_one_of_the_languages_is_skipped() {
    let text = "<tmx><body><tu><tuv xml:lang=\"en\"><seg>a</seg></tuv></tu><tu><tuv xml:lang=\"nl\"><seg>b</seg></tuv></tu></body></tmx>";
    let import = import_from(text.as_bytes(), "en", "nl").unwrap();
    assert_eq!((import.units.len(), import.skipped), (0, 2));
}
