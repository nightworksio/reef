//! `markdown`: Markdown and MDX documents, a message for each block.
//!
//! A document is read by `lunarlight-markdown`, as `CommonMark` with GitHub's tables,
//! footnotes, strikethrough, task lists and autolinks, or as MDX when its
//! name ends in `.mdx`. Each heading, paragraph and table cell is a message,
//! in a list item, a quote, a footnote or a JSX element as much as at the
//! top. So is each field of the front matter the catalog names.
//!
//! A message is the block's Markdown, with its emphasis, its links' text
//! and titles and its images' descriptions, so that a translator writes them
//! as the language needs. What is never translated is a placeholder, `{1}`,
//! `{2}`, …: inline code, a link's address or reference, an autolink,
//! inline HTML and JSX tags, MDX expressions and footnote references. Code
//! blocks, HTML blocks, MDX imports and exports, definitions and thematic
//! breaks are no message at all. A line the text runs over is a space in the
//! message, and a hard break is `\n`.
//!
//! A heading starts a section. Its key is its number among the headings,
//! or `#id` where it ends in an explicit `{#id}`, and the blocks after it
//! are `<section>.1`, `<section>.2`, …, so a block added to one section
//! leaves the keys of the others. Those before the first heading are in
//! section `0`.
//!
//! A new text is written where the old one was. Its lines are wrapped as the
//! block's were: on one line, a sentence to a line, or at the width of its
//! longest line, with each line's `>` and indentation. What is written is
//! read again, and a text that would change the document's blocks is
//! refused.

mod tree;

use reef_model::{Catalog, Locale};

use crate::document::{self, Document};
use crate::segment::Segment;
use crate::{Change, Error, File, Format, Order};

/// Markdown and MDX.
pub(crate) struct Markdown;

impl Format for Markdown {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        document::read(self, file)
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        String::new()
    }

    fn write_in(&self, file: &File<'_>, changes: &[Change], _: Order<'_>) -> Result<String, Error> {
        document::write(self, file, changes)
    }

    fn start(&self, source: &File<'_>, _: &Locale) -> String {
        source.text.to_owned()
    }
}

impl Document for Markdown {
    fn segments(&self, file: &File<'_>, text: &str) -> Result<Vec<Segment>, Error> {
        let mdx = document::extension(file, "mdx");
        tree::segments(text, mdx, &file.files.front_matter)
    }

    fn starts(&self, word: &str) -> bool {
        // What would start a block of its own at the start of a line.
        word.chars()
            .next()
            .is_some_and(|first| !"#>-+*=|<`~:".contains(first) && !first.is_ascii_digit())
    }
}
