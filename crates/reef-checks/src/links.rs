//! The Markdown links of a plain text: `[text](address)`, and `![…](…)` for a
//! picture. An app's mails and notices are often written in Markdown, and a
//! text that is not reads as one without links.

use lunarlight_markdown::{LinkKind, Options, links};

/// A link of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    image: bool,
    /// Where it leads.
    to: String,
}

/// The links of `text`, in their order. A text the reader refuses, as one that
/// is too deep, has none.
fn of(text: &str) -> Vec<Link> {
    // Nothing else is written so, and few texts are.
    if !text.contains("](") {
        return Vec::new();
    }
    let Ok(linked) = links(text, &Options::new()) else {
        return Vec::new();
    };
    let inline = linked.links().iter();
    let inline = inline.filter(|link| link.kind() == LinkKind::Inline);
    let inline = inline.map(|link| Link {
        image: link.is_image(),
        to: link.destination().to_owned(),
    });
    inline.collect()
}

/// What is wrong with the links of `text`, a translation of `source`: how many
/// there are, and, unless a person wrote it, where each leads. A person may
/// well have one lead to a page in their own language.
///
/// No address is quoted, as it may hold a credential.
pub(crate) fn compared(source: &str, text: &str, written: bool) -> Vec<String> {
    let (needs, has) = (of(source), of(text));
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
    let led = |links: Vec<Link>| {
        let mut led: Vec<String> = links.into_iter().map(|link| link.to).collect();
        led.sort_unstable();
        led
    };
    if said.is_empty() && !written && led(needs) != led(has) {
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
    fn what_markdown_reads_as_no_link_is_none() {
        for text in ["`[a](b)`", r"\[a](b)", "[a] (b)", "a](b)", "[a]("] {
            assert_eq!(of(text), [], "{text}");
        }
        assert_eq!(of(&format!("{}[a](b)", "> ".repeat(100_000))), []);
    }
}
