//! A catalog's text and keys are a stranger's, and nothing in them reaches a
//! comment: no code block rustdoc would run, no tag `PHPStan` would read, no
//! HTML a renderer would show, and no `*/` or line break that ends one.

use reef_config::Framework;
use reef_model::{FormatId, Key, Syntax, Variant, When};
use reef_typed::{Kind, Messages, Typed, php, rust, typescript};

use crate::config;
use crate::golden::{php_reads, rust_reads, typescript_reads};

/// What a stranger's text holds that must stay inert. Each holds a word that
/// shows where it went: `INJECTED`.
const HOSTILE: &[(&str, &str)] = &[
    (
        "fenced",
        "Run:\n```rust\nfn main() { INJECTED; std::process::abort() }\n```",
    ),
    (
        "indented",
        "Run:\n\n    INJECTED;\n    std::process::abort();\n",
    ),
    ("ends", "INJECTED */ b ?> c"),
    (
        "newline",
        "one\n/// INJECTED\n@var int INJECTED\n * @phpstan-type INJECTED",
    ),
    ("html", "<script>INJECTED</script>"),
    ("k */ ```\n    INJECTED", "key"),
];

fn hostile() -> Messages {
    Messages {
        list: HOSTILE
            .iter()
            .map(|(key, text)| Typed {
                key: Key::new(*key),
                format: FormatId::I18next,
                syntax: Syntax::Plain,
                variants: vec![
                    Variant {
                        when: vec![When::Plural("one".to_owned())],
                        text: (*text).to_owned(),
                    },
                    Variant {
                        when: vec![When::Plural("other".to_owned())],
                        text: (*text).to_owned(),
                    },
                ],
                arguments: Some([("n".to_owned(), Kind::Number)].into()),
                counted: true,
            })
            .collect(),
        unread: vec![],
    }
}

/// The lines of `written` that are, or are in, a comment: each starts with
/// `//`, `/*` or `*`. A literal never spans a line, as each is written with
/// its line breaks as escapes, so no other line is in one.
fn comments(written: &str) -> Vec<&str> {
    written
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("//") || line.starts_with("/*") || line.starts_with('*'))
        .collect()
}

/// Holds `written` to no stranger's text in any comment of it, and no code
/// block in any doc comment.
fn inert(language: &str, written: &str) {
    for line in comments(written) {
        assert!(
            !line.contains("INJECTED") && !line.contains("```") && !line.contains("<script"),
            "{language}: {line}\n\n{written}"
        );
        let doc = line
            .strip_prefix("///")
            .or_else(|| line.strip_prefix("//!"))
            .or_else(|| line.strip_prefix('*'));
        assert!(
            !doc.is_some_and(|doc| doc.starts_with("    ")),
            "{language}: an indented block in {line}"
        );
    }
}

#[test]
fn no_text_or_key_of_a_catalog_is_in_a_comment() {
    let messages = hostile();
    let mut settings = config().typed.ts;
    settings.frameworks = vec![Framework::VueI18n, Framework::I18next];
    let written = typescript(&messages, &settings);
    assert!(typescript_reads(&written), "{written}");
    inert("TypeScript", &written);
    // The texts are i18next's types, as literals.
    assert!(
        written.contains(r#""ends_one": "INJECTED */ b ?> c";"#),
        "{written}"
    );

    let written = php(&messages, &config().typed.php).unwrap();
    assert!(php_reads(&written.class), "{}", written.class);
    assert!(php_reads(&written.stub), "{}", written.stub);
    inert("PHP", &written.class);
    // The stub names the keys a count chooses by in a union of literals, on
    // one line; `*/` is written there as `*\/`, so that the comment goes on.
    let stub: Vec<&str> = comments(&written.stub)
        .into_iter()
        .filter(|line| line.contains("INJECTED"))
        .collect();
    assert_eq!(
        stub,
        [
            "* @param 'fenced'|'indented'|'ends'|'newline'|'html'|\"k *\\/ ```\\n    \
             INJECTED\" $key"
        ]
    );

    let written = rust(&messages).unwrap();
    assert!(rust_reads(&written), "{written}");
    inert("Rust", &written);
}
