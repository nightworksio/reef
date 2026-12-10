//! Damaged documents, templates and listings, many of them, made from real
//! ones: a reader never panics, what it reads is written back as it was, and
//! a new text is written so that it reads back as itself, or refused.
//!
//! The rounds are few, so the suite stays quick. Build with
//! `REEF_FUZZ_ROUNDS=100000` (and another `REEF_FUZZ_SEED`) to run longer.

use std::collections::BTreeMap;

use reef_formats::{Change, Format};
use reef_model::{CatalogFiles, FormatId};

use crate::content;

/// What is put into a Markdown document: what its syntax is made of.
const MARKDOWN: [&str; 44] = [
    "\n", "\r\n", "\n\n", " ", "  \n", "\\\n", "\t", "#", "## ", ">", "> ", "- ", "* ", "+ ",
    "1. ", "10) ", "*", "**", "_", "~~", "`", "```", "~~~", "    ", "[", "]", "](", ")", "![",
    "[^1]", "<", ">", "</x>", "<!--", "-->", "{", "}", "{#id}", "---\n", "+++\n", "| a |", "|---|",
    ":::", "é",
];

/// What is put into an MDX document, beyond Markdown's.
const MDX: [&str; 10] = [
    "import a from 'b'\n",
    "export const a = {\n",
    "<X>",
    "</X>",
    "<X />",
    "{props.a}",
    "{/* c */}",
    "`",
    "'",
    "\"",
];

/// What is put into a template.
const EMAIL: [&str; 34] = [
    "\n",
    "\r\n",
    "\n\n",
    " ",
    "<",
    ">",
    "/>",
    "</",
    "&",
    "&amp;",
    "&#",
    "&#x0;",
    ";",
    "\"",
    "'",
    "<!--",
    "-->",
    "<![CDATA[",
    "]]>",
    "<p>",
    "</p>",
    "<mj-text>",
    "</mj-text>",
    "{{",
    "}}",
    "{{ name }}",
    "{%",
    "%}",
    "@if (",
    ")",
    "*|",
    "|*",
    "Subject: ",
    "https://",
];

/// What is put into a field of a listing.
const LISTING: [&str; 6] = ["\n", "\r\n", "\u{feff}", " ", "é", "https://"];

/// A small, fixed source of numbers, so that a failure is found again.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        // xorshift64
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % bound.max(1) as u64).expect("it fits")
    }

    fn piece<'p>(&mut self, pieces: &[&'p str]) -> &'p str {
        pieces[self.below(pieces.len())]
    }
}

fn rounds() -> usize {
    option_env!("REEF_FUZZ_ROUNDS").map_or(150, |rounds| rounds.parse().expect("a number"))
}

fn seed() -> u64 {
    option_env!("REEF_FUZZ_SEED").map_or(0x5eed_5eed_5eed_5eed, |seed| {
        seed.parse().expect("a number")
    })
}

/// `text` with up to four pieces cut out, put in or written twice.
fn damage(text: &str, pieces: &[&str], random: &mut Random) -> String {
    let mut text = text.to_owned();
    for _ in 0..=random.below(4) {
        let starts: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain([text.len()])
            .collect();
        let at = starts[random.below(starts.len())];
        let end = starts
            .iter()
            .copied()
            .filter(|end| *end >= at)
            .nth(random.below(64))
            .unwrap_or(text.len());
        match random.below(3) {
            0 => text.replace_range(at..end, ""),
            1 => text.insert_str(at, random.piece(pieces)),
            _ => {
                let twice = text[at..end].to_owned();
                text.insert_str(at, &twice);
            }
        }
    }
    text
}

/// The messages of `text`, by key.
fn messages(
    format: &dyn Format,
    files: &CatalogFiles,
    path: &str,
    text: &str,
) -> Option<BTreeMap<String, String>> {
    content::file(files, path, text, |_, file| format.read(file).ok()).map(|catalogs| {
        catalogs
            .iter()
            .flat_map(|catalog| &catalog.entries)
            .map(|entry| {
                let text = entry
                    .message
                    .variants
                    .first()
                    .map(|variant| variant.text.clone());
                (entry.key.as_str().to_owned(), text.unwrap_or_default())
            })
            .collect()
    })
}

fn fuzz(files: &CatalogFiles, path: &str, seeds: &[&str], pieces: &[&str]) {
    let format = reef_formats::format(files.format).expect("it is a format");
    let locale = content::language(files, path);
    let mut random = Random(seed());
    for seed in seeds {
        for _ in 0..rounds() {
            let text = damage(seed, pieces, &mut random);
            let written = content::write(files, path, &text, &[]);
            let Some(read) = messages(format, files, path, &text) else {
                continue;
            };
            assert_eq!(written.as_deref(), Ok(text.as_str()), "{text:?}");
            let same: Vec<Change> = read
                .iter()
                .take(4)
                .map(|(key, message)| Change::Put {
                    locale: locale.clone(),
                    entry: content::entry(key, message),
                })
                .collect();
            assert_eq!(
                content::write(files, path, &text, &same).as_deref(),
                Ok(text.as_str()),
                "{text:?}"
            );
            // A new text, made of the old one, reads back as itself, and
            // leaves every other as it was. Or it is refused.
            let Some((key, message)) = read.iter().nth(random.below(read.len())) else {
                continue;
            };
            let new = damage(message, pieces, &mut random);
            let changed = Change::Put {
                locale: locale.clone(),
                entry: content::entry(key, &new),
            };
            let Ok(written) = content::write(files, path, &text, &[changed]) else {
                continue;
            };
            // A text without a word is no message.
            let mut expected = read.clone();
            if words(&new) {
                expected.insert(key.clone(), new.clone());
            } else {
                expected.remove(key);
            }
            assert_eq!(
                messages(format, files, path, &written).as_ref(),
                Some(&expected),
                "{key} as {new:?} in {text:?} is {written:?}"
            );
        }
    }
}

/// Whether `text` has a letter outside its placeholders.
fn words(text: &str) -> bool {
    let mut rest = text;
    let mut outside = String::new();
    while let Some(open) = rest.find('{') {
        outside.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let digits = after.len()
            - after
                .trim_start_matches(|char: char| char.is_ascii_digit())
                .len();
        if digits > 0 && after[digits..].starts_with('}') {
            rest = &after[digits + 1..];
        } else {
            outside.push('{');
            rest = after;
        }
    }
    outside.push_str(rest);
    outside.contains(char::is_alphabetic)
}

fn markdown(path: &str) -> CatalogFiles {
    let mut files = content::catalog(FormatId::Markdown, path);
    files.front_matter = ["title", "hero.name", "hero.tagline"]
        .map(str::to_owned)
        .to_vec();
    files
}

#[test]
fn a_damaged_markdown_document_is_read_or_refused() {
    fuzz(
        &markdown("docs/{locale}/*.md"),
        "docs/nl/a.md",
        &[
            include_str!("../corpus/markdown/vitepress/docs/en/guide/getting-started.md"),
            include_str!("../corpus/markdown/vitepress/docs/en/index.md"),
            "---\ntitle: A\nhero:\n  name: 'B'\n---\n\n# T {#t}\n\n> a *b*\n> c\\\n> d\n\n\
             - [e](f \"g\") ![h](i)\n- j `k`\n\n| l | m |\n|---|---|\n| n | o |\n\n[p][q]\n\n[q]: r\n",
            "+++\ntitle = \"A\"\n[hero]\ntagline = '''B'''\n+++\n\n::: tip C\nD\n:::\n",
            "---\n\n-",
        ],
        &MARKDOWN,
    );
}

#[test]
fn a_damaged_mdx_document_is_read_or_refused() {
    let pieces: Vec<&str> = MARKDOWN.iter().chain(&MDX).copied().collect();
    fuzz(
        &markdown("docs/{locale}/*.mdx"),
        "docs/nl/a.mdx",
        &[
            include_str!("../corpus/markdown/swr-site/content/docs/advanced/cache.mdx"),
            "import X from './x'\nexport const a = { b: '}' }\n\n# A <X /> {a.b}\n\n\
             <X type=\"c\">\n  D **e**.\n</X>\n\nF <B>g</B> h.\n",
        ],
        &pieces,
    );
}

#[test]
fn a_damaged_template_is_read_or_refused() {
    fuzz(
        &content::catalog(FormatId::Email, "mail/{locale}/*.mjml"),
        "mail/nl/a.mjml",
        &[
            include_str!("../corpus/email/lingo.dev/packages/cli/demo/mjml/en/example.mjml"),
            "<mjml><mj-head><mj-title>A {{ b }}</mj-title><mj-preview>C</mj-preview></mj-head>\
             <mj-body><mj-image alt=\"D &quot;e&quot;\"/><mj-text><p>F <a href=\"g\">h</a>\n i</p>\
             <ul><li>J</li></ul><code>k</code></mj-text><mj-button>L</mj-button></mj-body></mjml>",
        ],
        &EMAIL,
    );
    fuzz(
        &content::catalog(FormatId::Email, "mail/{locale}/*.txt"),
        "mail/nl/a.txt",
        &[
            include_str!(
                "../corpus/email/django-allauth/allauth/templates/account/email/email_confirmation_message.txt"
            ),
            "Subject: A {{ b }}\nPreheader: C\n\nD {% e %},\n  f https://g.h/i.\n\n@if ($j) k @endif\n",
        ],
        &EMAIL,
    );
}

#[test]
fn a_damaged_listing_is_read_or_refused() {
    fuzz(
        &content::catalog(FormatId::Fastlane, "fastlane/metadata/{locale}/*.txt"),
        "fastlane/metadata/nl-NL/description.txt",
        &[include_str!(
            "../corpus/fastlane/home-assistant-ios/fastlane/metadata/nl-NL/description.txt"
        )],
        &LISTING,
    );
}
