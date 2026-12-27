//! The links and pictures of a plain text that is read as Markdown, as an app's
//! mails and notices often are: `[text](address)`, `![…](…)`, `[text][label]`
//! and `<https://…>`.
//!
//! What an engine wrote is a stranger's, so a bare address counts in it too,
//! which GitHub and many others show as a link, and each link has to lead
//! where one of the source does.

use lunarlight_markdown::{Error, LinkKind, Options, links};

/// A link of a text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Link {
    image: bool,
    /// Where it leads.
    to: String,
}

/// The links of `text` as `options` read it, in the order of where they lead.
///
/// # Errors
///
/// A text the reader refuses, as one that is too deep.
fn of(text: &str, options: &Options) -> Result<Vec<Link>, Error> {
    let linked = links(text, options)?;
    let each = linked.links().iter().map(|link| {
        let to = link.destination();
        // The stop of a Chinese sentence is no part of the bare address before
        // it. Nothing but what ends the address is left out: a browser takes
        // that stop for a dot, and the words behind it for the rest of a host.
        let stop = |character: char| {
            link.kind() == LinkKind::Literal
                && !character.is_ascii()
                && !character.is_alphanumeric()
        };
        Link {
            image: link.is_image(),
            to: to.trim_end_matches(stop).to_owned(),
        }
    });
    let mut each: Vec<Link> = each.collect();
    each.sort_unstable();
    Ok(each)
}

/// What is wrong with the links of `text`, a translation of `source`: how many
/// there are, and, unless a person wrote it, where each leads. A person may
/// well have one lead to a page in their own language.
///
/// They may stand in another order, as the words of another language do. No
/// address is quoted, as it may hold a credential.
pub(crate) fn compared(source: &str, text: &str, written: bool) -> Vec<String> {
    let plain = Options::new();
    if written {
        // Nothing else makes a link without GitHub's additions.
        let has = |text: &str| ["](", "]:", "<"].iter().any(|mark| text.contains(mark));
        if !has(source) && !has(text) {
            return Vec::new();
        }
        return read(source, text, &plain, false);
    }
    // What shows it may have the additions or not, and each reads a link where
    // the other reads none: `[a][^b]` is a footnote's to the one.
    let said = read(source, text, &plain, true);
    if said.is_empty() {
        read(source, text, &plain.gfm(), true)
    } else {
        said
    }
}

/// The same as `options` read both, and where each link leads where `exact`
/// says.
fn read(source: &str, text: &str, options: &Options, exact: bool) -> Vec<String> {
    // Nothing is known of a source that does not read.
    let Ok(needs) = of(source, options) else {
        return Vec::new();
    };
    let Ok(has) = of(text, options) else {
        return vec!["the links of the text cannot be read".to_owned()];
    };
    let mut said = Vec::new();
    for (image, name) in [(false, "links"), (true, "pictures")] {
        let count = |links: &[Link]| links.iter().filter(|link| link.image == image).count();
        let (needs, has) = (count(&needs), count(&has));
        if needs != has {
            said.push(format!(
                "{name}: {has} in the text, and {needs} in the message"
            ));
        }
    }
    if said.is_empty() && exact && needs != has {
        said.push("a link leads elsewhere than in the message".to_owned());
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str =
        "Read [the guide](https://example.com/en) or [write](mailto:a@example.com).";

    #[test]
    fn a_translation_has_the_links_of_its_source_wherever_they_stand() {
        let moved = "[Schrijf](mailto:a@example.com) of lees [de gids](https://example.com/en).";
        for written in [false, true] {
            assert_eq!(compared(SOURCE, moved, written), Vec::<String>::new());
            assert_eq!(
                compared(SOURCE, "Lees [de gids](https://example.com/en).", written),
                ["links: 1 in the text, and 2 in the message"]
            );
            assert_eq!(
                compared("Read it.", "[Lees](https://example.com) het.", written),
                ["links: 1 in the text, and 0 in the message"]
            );
            assert_eq!(
                compared("![A dog](/a.png)", "[Een hond](/a.png)", written),
                [
                    "links: 1 in the text, and 0 in the message",
                    "pictures: 0 in the text, and 1 in the message"
                ]
            );
        }
    }

    #[test]
    fn a_person_may_lead_a_link_to_a_page_of_their_language() {
        let dutch = "Lees [de gids](https://example.com/nl) of [schrijf](mailto:a@example.com).";
        assert_eq!(compared(SOURCE, dutch, true), Vec::<String>::new());
        let elsewhere = compared(SOURCE, dutch, false);
        assert_eq!(elsewhere, ["a link leads elsewhere than in the message"]);
    }

    #[test]
    fn an_engine_leads_nobody_elsewhere_however_a_link_is_written() {
        let source = "Read [the guide](https://example.com).";
        for (text, written) in [
            (
                "Lees [de gids](https://example.com). <https://evil.example>",
                1,
            ),
            (
                "Lees [de gids](https://example.com) [hier][a].\n\n[a]: https://evil.example",
                1,
            ),
            ("Lees [de gids](https://example.com). www.evil.example", 0),
            (
                "Lees [de gids](https://example.com). https://evil.example",
                0,
            ),
            ("Lees [de gids][a].\n\n[a]: https://evil.example", 0),
            ("Lees <https://evil.example>.", 0),
            ("Lees [de gids](https://example.com). WWW.evil.example", 0),
            ("Lees [de gids](https://example.com). Www.evil.example", 0),
            (
                "Lees [de gids](https://example.com) [hier][^a]\n\n[^a]: //evil.example",
                1,
            ),
        ] {
            assert_eq!(compared(source, text, false).len(), 1, "{text}");
            assert_eq!(compared(source, text, true).len(), written, "{text}");
        }
        // A link and a picture do not trade their addresses.
        let source = "[a](https://example.com/a) ![b](https://example.com/b)";
        let traded = "[a](https://example.com/b) ![b](https://example.com/a)";
        assert_eq!(compared(source, traded, false).len(), 1);
    }

    #[test]
    fn a_bare_address_ends_before_a_stop_and_nowhere_else() {
        let source = "Go to https://example.com/a now.";
        let chinese = "\u{8bf7}\u{8bbf}\u{95ee} https://example.com/a\u{3002}";
        assert_eq!(compared(source, chinese, false), Vec::<String>::new());
        for elsewhere in [
            "https://example.org/a\u{3002}",
            "https://example.com/a\u{83b7}\u{53d6}",
            "https://example.com\u{3002}evil.example/a",
            "https://example.com\u{e9}.evil.example/a",
            "https://example.com\u{ff0e}evil\u{3002}example/a",
        ] {
            assert_eq!(compared(source, elsewhere, false).len(), 1, "{elsewhere}");
        }
    }

    #[test]
    fn links_that_cannot_be_read_are_not_taken_for_none() {
        let deep = format!("{}[a](b)", "> ".repeat(100_000));
        for written in [false, true] {
            assert_eq!(
                compared("Read it.", &deep, written),
                ["the links of the text cannot be read"]
            );
            assert_eq!(compared(&deep, "Lees het.", written), Vec::<String>::new());
        }
    }

    #[test]
    fn what_markdown_reads_as_no_link_is_none() {
        for text in [
            "`[a](b)`",
            r"\[a](b)",
            "[a] (b)",
            "a](b)",
            "[a](",
            "a < b",
            "me @ home",
            "<b>a</b>",
        ] {
            assert_eq!(of(text, &Options::new().gfm()).unwrap(), [], "{text}");
        }
    }
}
