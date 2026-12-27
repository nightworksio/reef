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

/// What a text without a link has none of.
const MARKS: [&str; 6] = ["](", "]:", "<", "://", "www.", "@"];

/// The links of `text`, in the order of where they lead, those that are bare
/// addresses too where `bare` says.
///
/// # Errors
///
/// A text the reader refuses, as one that is too deep.
fn of(text: &str, bare: bool) -> Result<Vec<Link>, Error> {
    if !MARKS.iter().any(|mark| text.contains(mark)) {
        return Ok(Vec::new());
    }
    let options = Options::new();
    let linked = links(text, &if bare { options.gfm() } else { options })?;
    let each = linked.links().iter().map(|link| {
        let to = link.destination();
        // A sentence in Chinese goes on without a space, and its words are no
        // part of the address before them.
        let bare = link.kind() == LinkKind::Literal;
        let end = to.find(|character: char| bare && !character.is_ascii());
        Link {
            image: link.is_image(),
            to: end.and_then(|end| to.get(..end)).unwrap_or(to).to_owned(),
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
    // Nothing is known of a source that does not read.
    let Ok(needs) = of(source, !written) else {
        return Vec::new();
    };
    let Ok(has) = of(text, !written) else {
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
    if said.is_empty() && !written && needs != has {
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
    fn a_bare_address_ends_where_the_words_of_another_script_start() {
        let source = "Go to https://example.com/a now.";
        let chinese = "\u{8bf7}\u{8bbf}\u{95ee} https://example.com/a\u{3002}";
        assert_eq!(compared(source, chinese, false), Vec::<String>::new());
        let elsewhere = "\u{8bf7}\u{8bbf}\u{95ee} https://example.org/a\u{3002}";
        assert_eq!(compared(source, elsewhere, false).len(), 1);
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
            assert_eq!(of(text, true).unwrap(), [], "{text}");
        }
    }
}
