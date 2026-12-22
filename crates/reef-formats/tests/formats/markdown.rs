use reef_formats::{Change, Error};
use reef_model::{CatalogFiles, FormatId, Key, Syntax};

use crate::{content, golden};

fn catalog(path: &str, source: Option<&str>) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Markdown,
        path: path.to_owned(),
        source: source.map(str::to_owned),
        syntax: Syntax::Plain,
        front_matter: ["title", "description", "hero.name", "hero.tagline"]
            .map(str::to_owned)
            .to_vec(),
        states: None,
        namespace: None,
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("vitepress/docs/{locale}/**/*.md", None));
    golden::check(&catalog(
        "swr-site/content/**/*.{locale}.mdx",
        Some("swr-site/content/**/*.mdx"),
    ));
}

/// A Dutch document at `docs/nl/a.<extension>`, with fields of its front
/// matter translated.
fn dutch(extension: &str) -> (CatalogFiles, String) {
    let mut files = content::catalog(
        FormatId::Markdown,
        &format!("docs/{{locale}}/*.{extension}"),
    );
    files.front_matter = ["title", "hero.name", "hero.tagline", "description"]
        .map(str::to_owned)
        .to_vec();
    (files, format!("docs/nl/a.{extension}"))
}

fn read(text: &str) -> Vec<(String, String)> {
    let (files, path) = dutch("md");
    content::read(&files, &path, text)
}

fn read_mdx(text: &str) -> Vec<(String, String)> {
    let (files, path) = dutch("mdx");
    content::read(&files, &path, text)
}

fn put(text: &str, texts: &[(&str, &str)]) -> Result<String, Error> {
    let (files, path) = dutch("md");
    content::put(&files, &path, text, texts)
}

fn put_mdx(text: &str, texts: &[(&str, &str)]) -> Result<String, Error> {
    let (files, path) = dutch("mdx");
    content::put(&files, &path, text, texts)
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
        .collect()
}

#[test]
fn each_block_is_a_message_in_its_section() {
    let text = "Before\nany heading\n\n# Title {#top}\n\n> quoted\n> more\n\n- one\n- two\n\n\
        1. first\n\n| a | b |\n|---|---|\n| c | d |\n\n## Next [#next]\n\nText[^1].\n\n\
        [^1]: The note.\n\n# Same {#top}\n\n# Plain\n";
    assert_eq!(
        read(text),
        pairs(&[
            ("0.1", "Before any heading"),
            ("#top", "Title"),
            ("#top.1", "quoted more"),
            ("#top.2", "one"),
            ("#top.3", "two"),
            ("#top.4", "first"),
            ("#top.5", "a"),
            ("#top.6", "b"),
            ("#top.7", "c"),
            ("#top.8", "d"),
            ("#next", "Next"),
            ("#next.1", "Text{1}."),
            ("#next.2", "The note."),
            ("3", "Same"),
            ("4", "Plain"),
        ])
    );
}

#[test]
fn what_is_not_translated_is_kept() {
    let text = "```js\ncode\n```\n\n    indented\n\n<div>html</div>\n\n***\n\n\
        Some *emph*, **strong**, ~~gone~~, `code`, [a link](https://x.y \"Title\"), \
        [b](<a b> 't'), [c](/p(1)), [d](\\(x), [e]() and ![alt *x*](i.png).\n\n\
        Text <span>inline</span> <https://auto.link> {1} kept.\n\n\
        [ref][lbl], [Same], [none][], ![d][lbl] and ![](i.png) and ![x\\]y [z]](i.png)\n\n\
        [lbl]: https://a\n[same]: https://b\n";
    assert_eq!(
        read(text),
        pairs(&[
            (
                "0.1",
                "Some *emph*, **strong**, ~~gone~~, {1}, [a link]({2} \"Title\"), \
                 [b]({3} 't'), [c]({4}), [d]({5}), [e]() and ![alt *x*]({6}).",
            ),
            ("0.2", "Text {1}inline{2} {3} {4} kept."),
            (
                "0.3",
                "[ref][{1}], [Same][{2}], [none][], ![d][{3}] and ![]({4}) and ![x\\]y [z]]({5})",
            ),
        ])
    );
}

#[test]
fn a_container_and_an_included_file_are_kept() {
    let text = "::: tip Title here\nBody text\n:::\n\n:::note[Bracketed]\nmore\n:::\n\n\
        :::info{open}\nx y\n:::\n\n::: details\n> in\n:::\n\n<<< @/x.js\n";
    assert_eq!(
        read(text),
        pairs(&[
            ("0.1", "Title here"),
            ("0.2", "Body text"),
            ("0.3", "Bracketed"),
            ("0.4", "more"),
            ("0.5", "x y"),
            ("0.6", "in"),
        ])
    );
    // A hard break before the line that closes it ends no line of the text.
    assert_eq!(read("::: tip\nText  \n:::\n"), pairs(&[("0.1", "Text")]));
    assert_eq!(
        read("> ::: tip\n> Text\n> :::\n"),
        pairs(&[("0.1", "Text")])
    );
    let written = put(text, &[("0.1", "Hoofd"), ("0.3", "Haken"), ("0.4", "meer")]);
    assert_eq!(
        written.expect("it is written"),
        text.replace("Title here", "Hoofd")
            .replace("Bracketed", "Haken")
            .replace("more", "meer")
    );
}

#[test]
fn front_matter_is_read_for_the_fields_the_catalog_names() {
    let yaml = "---\ntitle: Hello\nhero:\n  name: Reef\n  other: x\n  tagline: >-\n    Folded\n    \
        text\nlist: [a, {title: b}]\ndescription: |\n  Literal\n---\n\n# Heading\n";
    assert_eq!(
        read(yaml),
        pairs(&[
            ("title", "Hello"),
            ("hero.name", "Reef"),
            ("hero.tagline", "Folded text"),
            ("description", "Literal\n"),
            ("1", "Heading"),
        ])
    );
    let toml = "+++\ntitle = \"Hello\"\nn = 1\n[hero]\nname = 'Reef'\ntagline = \"\"\"\nMore\"\"\"\n\
        description = '''\nraw'''\n+++\n\nBody\n";
    assert_eq!(
        read(toml),
        pairs(&[
            ("title", "Hello"),
            ("hero.name", "Reef"),
            ("hero.tagline", "More"),
            ("0.1", "Body"),
        ])
    );
    // Without a closing fence, it is no front matter.
    assert_eq!(read("---\n\n-"), pairs(&[]));
    assert_eq!(read("+++\ntitle = 1"), pairs(&[("0.1", "+++ title = 1")]));
}

#[test]
fn front_matter_that_does_not_parse_is_an_error() {
    let (files, path) = dutch("md");
    for (text, line) in [
        ("---\ntitle: [\n---\n", 2),
        ("+++\ntitle = \n+++\n", 2),
        ("---\ntitle: a\nx: b\ntitle: c\n---\n", 4),
    ] {
        match content::messages(&files, &path, text) {
            Err(Error::Syntax { line: at, what }) => {
                assert_eq!(at, line, "{what}");
                assert!(what.starts_with("the front matter "), "{what}");
            }
            other => panic!("{text:?} is read: {other:?}"),
        }
    }
}

#[test]
fn a_field_is_written_as_the_value_was() {
    let yaml = "---\ntitle: Hello\nhero:\n  name: 'Reef'\n  tagline: \"q\"\n\
        description: |\n  Line one\n  two\n---\nx\n";
    assert_eq!(
        put(
            yaml,
            &[
                ("title", "Hallo: daar"),
                ("hero.name", "Rif's"),
                ("hero.tagline", "a\"b\\c\td\u{1}"),
                ("description", "Regel een\ntwee\n"),
            ]
        )
        .expect("it is written"),
        "---\ntitle: \"Hallo: daar\"\nhero:\n  name: 'Rif''s'\n  tagline: \"a\\\"b\\\\c\\td\\u0001\"\n\
         description: |\n  Regel een\n  twee\n---\nx\n"
    );
    assert_eq!(
        put(yaml, &[("title", "Hallo")]).expect("it is written"),
        yaml.replace("Hello", "Hallo")
    );
    let toml = "+++\ntitle = \"Hello\"\ndescription = 'x'\n[hero]\nname = '''Reef'''\n\
        tagline = \"\"\"\nMore\"\"\"\n+++\nx\n";
    assert_eq!(
        put(
            toml,
            &[
                ("title", "Hallo \"daar\""),
                ("description", "it's"),
                ("hero.name", "Rif"),
                ("hero.tagline", "Meer"),
            ]
        )
        .expect("it is written"),
        "+++\ntitle = \"Hallo \\\"daar\\\"\"\ndescription = \"it's\"\n[hero]\nname = '''Rif'''\n\
         tagline = \"\"\"\nMeer\"\"\"\n+++\nx\n"
    );
}

#[test]
fn a_value_its_quotes_cannot_hold_takes_others() {
    let yaml = "---\ntitle: Hello\nhero:\n  name: 'Reef'\n---\n";
    assert_eq!(
        put(yaml, &[("title", "a\nb"), ("hero.name", "c\n\nd\r")]),
        Ok("---\ntitle: \"a\\nb\"\nhero:\n  name: \"c\\n\\nd\\r\"\n---\n".to_owned())
    );
    let toml = "+++\ntitle = 'Hello'\n[hero]\nname = '''Reef'''\n+++\n";
    for (value, written) in [
        ("a\nb", "\"a\\nb\""),
        ("a\u{1}", "\"a\\u0001\""),
        ("a'\nname = 'b", "\"a'\\nname = 'b\""),
    ] {
        assert_eq!(
            put(toml, &[("title", value)]),
            Ok(toml.replace("'Hello'", written)),
            "{value}"
        );
    }
    for (value, written) in [
        ("a\nb", "'''a\nb'''"),
        ("a'''b", "\"a'''b\""),
        ("a\u{1}", "\"a\\u0001\""),
    ] {
        assert_eq!(
            put(toml, &[("hero.name", value)]),
            Ok(toml.replace("'''Reef'''", written)),
            "{value}"
        );
    }
}

#[test]
fn a_text_is_laid_out_as_the_block_was() {
    let cases = [
        (
            "A line that is wrapped at\nsome width for the text\nto go on.\n",
            "Een regel die is afgebroken op een bepaalde breedte zodat de woord doorloopt.",
            "Een regel die is\nafgebroken op een\nbepaalde breedte zodat de\nwoord doorloopt.\n",
        ),
        (
            "One sentence.\nTwo sentence.\n",
            "Een zin. Twee zinnen! Drie?",
            "Een zin.\nTwee zinnen!\nDrie?\n",
        ),
        (
            "> Quoted text that\n> wraps here.\n",
            "Geciteerde woord die hier ook afbreekt.",
            "> Geciteerde woord\n> die hier ook\n> afbreekt.\n",
        ),
        (
            "- item that is\n  wrapped too\n",
            "punt dat is afgebroken",
            "- punt dat is\n  afgebroken\n",
        ),
        ("Hard  \nbreak\n", "Harde\nbreuk", "Harde  \nbreuk\n"),
        (
            "Hard\\\nbreak\n",
            "Harde\nbreuk\nnog",
            "Harde\\\nbreuk\\\nnog\n",
        ),
        ("Text\n", "Woord\nnieuw", "Woord\\\nnieuw\n"),
        // The line after a hard break starts as the block does.
        ("> Text\n", "Woord\nnieuw", "> Woord\\\n> nieuw\n"),
        ("- Text\n", "Woord\nnieuw", "- Woord\\\n  nieuw\n"),
        // On a line of its own, `___` is no text.
        ("aaaa bb\ncccc\n", "woord ___ woord", "woord ___ woord\n"),
        (
            "Link [text](http://a) here and on\nand on\n",
            "Hier [woord]({1}) - 1",
            "Hier [woord](http://a) - 1\n",
        ),
        (
            "Word *a\nb* c d e f\ng h\n",
            "Woord *a b* c d e f g h i j",
            "Woord *a\nb* c d e f\ng h i j\n",
        ),
        (
            "Code `a\nb` and\non\n",
            "Code {1} en zo verder",
            "Code `a\nb` en\nzo\nverder\n",
        ),
        (
            "Line one\r\nline two\r\n",
            "Regel een twee",
            "Regel\r\neen twee\r\n",
        ),
        ("Text\n", "Woord", "Woord\n"),
    ];
    for (text, message, expected) in cases {
        assert_eq!(
            put(text, &[("0.1", message)]).expect("it is written"),
            expected,
            "{text:?}"
        );
    }
}

#[test]
fn a_link_keeps_its_address_or_label() {
    let text = "See [the docs][d], [it][], [that], [][d], ![a][d] and [this]( /b 'c' ).\n\n\
                [d]: x\n[it]: y\n[that]: z\n";
    assert_eq!(
        read(text),
        pairs(&[(
            "0.1",
            "See [the docs][{1}], [it][{2}], [that][{3}], [][{4}], ![a][{5}] and [this]( {6} 'c' )."
        )])
    );
    let dutch =
        "Zie [de docs][{1}], [het][{2}], [dat][{3}], [][{4}], ![een][{5}] en [dit]( {6} 'd' ).";
    let first = text.lines().next().unwrap_or_default();
    assert_eq!(
        put(text, &[("0.1", dutch)]),
        Ok(text.replace(
            first,
            "Zie [de docs][d], [het][it], [dat][that], [][d], ![een][d] en [dit]( /b 'd' )."
        ))
    );
}

#[test]
fn the_description_of_an_image_ends_at_its_own_bracket() {
    assert_eq!(
        read("![a [b](c) d](e) ![f\\](g](h)\n"),
        pairs(&[("0.1", "![a [b](c) d]({1}) ![f\\](g]({2})")])
    );
}

#[test]
fn a_block_of_yaml_keeps_its_indentation() {
    let text = "---\ndescription: |\n\n    One\n    two\n---\n";
    assert_eq!(
        put(text, &[("description", "\nEen\ntwee\n")]),
        Ok(text.replace("One", "Een").replace("two", "twee"))
    );
}

#[test]
fn a_hard_break_is_written_as_the_documents_first() {
    assert_eq!(
        put("> a  \n> b\n\nc\n", &[("0.2", "x\ny")]),
        Ok("> a  \n> b\n\nx  \ny\n".to_owned())
    );
}

#[test]
fn a_text_that_would_change_the_document_is_refused() {
    let refused =
        |text: &str, key: &str, message: &str| content::refused(put(text, &[(key, message)]), key);
    assert_eq!(
        refused("Text\n", "0.1", "# Kop"),
        "the text would not be read back as itself: it changes the document around it"
    );
    assert_eq!(
        refused("Link [a](b)\n", "0.1", "{2}"),
        "it names {2}, which the text does not have"
    );
    assert_eq!(
        refused("Text\n", "9.9", "x"),
        "a document's messages are its blocks, and it has none of this name"
    );
    // A word that would start a list is kept on its line, where the text is
    // wrapped at a width.
    assert_eq!(
        put(
            "Some text\nthat wraps\n",
            &[("0.1", "Wat woord - die - afbreekt")]
        )
        .expect("it is written"),
        "Wat woord -\ndie -\nafbreekt\n"
    );
    // Together, two texts that each hold may not.
    let text = "One\n\nTwo\n";
    assert_eq!(
        put(text, &[("0.1", "Een"), ("0.2", "Twee")]).expect("it is written"),
        "Een\n\nTwee\n"
    );
}

#[test]
fn a_document_is_not_changed_but_in_its_blocks() {
    let (files, path) = dutch("md");
    let text = "# Title\n\nText\n\n```\ncode\n```\n";
    let dutch = content::language(&files, &path);
    let remove = |key: &str| Change::Remove {
        locale: dutch.clone(),
        key: Key::new(key),
    };
    assert_eq!(
        content::refused(content::write(&files, &path, text, &[remove("1.1")]), "1.1"),
        "a block of a document is not taken out alone: the document takes its source's shape"
    );
    assert_eq!(
        content::write(&files, &path, text, &[remove("1.2")]).expect("it is written"),
        text
    );
    let put = Change::Put {
        locale: dutch.clone(),
        entry: content::variants("1.1"),
    };
    assert_eq!(
        content::refused(content::write(&files, &path, text, &[put]), "1.1"),
        "a block of a document has one text"
    );
    let english = Change::Put {
        locale: content::locale("en"),
        entry: content::entry("1.1", "x"),
    };
    assert_eq!(
        content::refused(content::write(&files, &path, text, &[english]), "1.1"),
        "it belongs in another file"
    );
    // A translation starts as a copy of its source.
    content::file(&files, &path, text, |format, file| {
        assert_eq!(format.start(file, &dutch), text);
        assert_eq!(format.empty(&dutch, &dutch), "");
        assert_eq!(format.limit(file, &Key::new("1")), None);
    });
}

#[test]
fn mdx_keeps_its_code() {
    let text = "import X from './x'\nexport const a = {\n  b: 1, // }\n  c: \"}\", d: '\\'', e: `}`,\n\
        /* } */\n}\n\n# Hello <X /> {props.a}\n\n<Callout type=\"info\">\n  Inside text with **bold**.\n\
        </Callout>\n\nText <B>bold</B> <C></C> end.\n";
    assert_eq!(
        read_mdx(text),
        pairs(&[
            ("1", "Hello {1} {2}"),
            ("1.1", "Inside text with **bold**."),
            ("1.2", "Text {1}bold{2} {3} end."),
        ])
    );
    assert_eq!(
        put_mdx(text, &[("1.2", "Woord {1}vet{2} {3} eind.")]).expect("it is written"),
        text.replace(
            "Text <B>bold</B> <C></C> end.",
            "Woord <B>vet</B> <C></C> eind."
        )
    );
    assert_eq!(
        read_mdx("import { x } from \"a\" // {\n\nok\n"),
        pairs(&[("0.1", "ok")])
    );
    assert_eq!(
        read_mdx("[<X>a</X>](b) <Y>[c](d)</Y> ![e](f) ![g][h]\n\n[h]: i\n"),
        pairs(&[("0.1", "[{1}a{2}]({3}) {4}[c]({5}){6} ![e]({7}) ![g][{8}]")])
    );
    let (files, path) = dutch("mdx");
    for text in [
        "<div>\n\nunclosed\n",
        "export const a = {\n\nok\n",
        "export const s = '\n",
        // `markdown-rs` would end the process on these.
        "[<X>a](b)\n",
        "<X>[a</X>](b)\n",
        "[a<X>](b)</X>\n",
        "![a](<X>) </X>\n",
        "[<X>a](</X>)\n",
    ] {
        assert!(
            matches!(
                content::messages(&files, &path, text),
                Err(Error::Syntax { .. })
            ),
            "{text:?} is read"
        );
    }
}

#[test]
fn a_plain_value_is_quoted_where_yaml_would_read_it_otherwise() {
    let text = "---\ntitle: Hello\n---\n";
    for (value, written) in [
        ("Hallo daar", "Hallo daar"),
        ("yes", "\"yes\""),
        ("1st", "\"1st\""),
        ("- a", "\"- a\""),
        ("a #b", "\"a #b\""),
        ("end:", "\"end:\""),
        (" a", "\" a\""),
        ("", "\"\""),
        ("a\u{7}", "\"a\\u0007\""),
    ] {
        assert_eq!(
            put(text, &[("title", value)]).expect("it is written"),
            format!("---\ntitle: {written}\n---\n"),
            "{value:?}"
        );
    }
}

#[test]
fn front_matter_is_written_in_its_own_style() {
    // An alias is no text of its own, and a block keeps its line ends.
    let yaml = "---\nname: &x Reef\ndescription: *x\n*x : y\ntitle: |\r\n  a\r\n  b\r\n---\r\n";
    assert_eq!(read(yaml), pairs(&[("title", "a\nb\n")]));
    assert_eq!(
        put(yaml, &[("title", "c\nd\n")]).expect("it is written"),
        yaml.replace("  a\r\n  b\r\n", "  c\r\n  d\r\n")
    );
    let yaml = "---\r\ntitle: |\r\n  a\r\nx: y\r\n---\r\n";
    assert_eq!(
        put(yaml, &[("title", "b\n")]).expect("it is written"),
        yaml.replace("  a", "  b")
    );
    let toml = "+++\ntitle = 'Hello'\ndescription = \"\"\"\nA\nB\"\"\"\n+++\n";
    assert_eq!(
        put(toml, &[("title", "Hallo"), ("description", "C\nD")]).expect("it is written"),
        "+++\ntitle = 'Hallo'\ndescription = \"\"\"\nC\nD\"\"\"\n+++\n"
    );
}

#[test]
fn a_block_around_a_container_is_read_in_its_runs() {
    let text = "*a\n:::\nb **c***\n";
    assert_eq!(read(text), pairs(&[("0.1", "*a"), ("0.2", "b **c***")]));
}

#[test]
fn front_matter_after_a_byte_order_mark_is_read() {
    let text = "\u{feff}---\ntitle: Hello\n---\n\nText\n";
    assert_eq!(read(text), pairs(&[("title", "Hello"), ("0.1", "Text")]));
    assert_eq!(
        put(text, &[("title", "Hallo"), ("0.1", "Woord")]).expect("it is written"),
        "\u{feff}---\ntitle: Hallo\n---\n\nWoord\n"
    );
}

#[test]
fn a_folded_block_and_a_word_of_yaml_1_1_are_written_as_they_must_be() {
    let text = "---\ntitle: Yes sir\ndescription: >-\n  Folded\n  text\n---\n";
    assert_eq!(
        put(text, &[("title", "no"), ("description", "Een zin")]).expect("it is written"),
        "---\ntitle: \"no\"\ndescription: >-\n  Een zin\n---\n"
    );
}

#[test]
fn a_document_the_parser_cannot_take_is_refused() {
    let (files, path) = dutch("md");
    let refused = |text: &str| match content::messages(&files, &path, text) {
        Err(error) => error.to_string(),
        Ok(messages) => panic!("it is read: {messages:?}"),
    };
    // `markdown-rs` would end the process on the first.
    assert_eq!(
        refused("a\n\n1. ~~~\n- b\n"),
        "line 4: a list item starts where a block of another list's item is still open"
    );
    assert_eq!(
        refused(&"> ".repeat(200)),
        "line 1: the text nests deeper than 128"
    );
    assert_eq!(
        refused(&"a\n".repeat(2 * 1024 * 1024 + 1)),
        "line 2097153: the text is longer than 4194304 bytes"
    );
    let (files, path) = dutch("mdx");
    let error = content::messages(&files, &path, "a\n\n<b>\n").expect_err("it is not whole");
    assert_eq!(
        error.to_string(),
        "line 4: the MDX is not whole (end-tag-mismatch)"
    );
}
