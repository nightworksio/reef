//! Blade templates: where the PHP in them is.
//!
//! A template is HTML with PHP in some places. This finds those places, and
//! each is read by `lunarlight-facts` as the PHP Blade compiles it to, so that
//! nothing here reads PHP itself:
//!
//! | In the template | Read as |
//! |---|---|
//! | `{{ e }}`, `{!! e !!}` | `<?php echo e;` |
//! | `@name(args)` | `<?php __reef_directive(args);`, a call of `@name` |
//! | `@foreach(…)`, `@forelse(…)`, `@for(…)` | `<?php foreach(…){}`, `for(…){}` |
//! | `@php … @endphp`, `@php(e)` | `<?php … ;`, `<?php echo (e);` |
//! | `<?php … ?>`, `<?= … ?>` | itself |
//! | `:name="e"` on `<x-…>` | `<?php echo e;` |
//!
//! Passed over are `{{-- comments --}}`, `@{{ … }}` and `@@name`, which Blade
//! writes out as they are, and `@verbatim … @endverbatim`. A `@` after a
//! letter or a digit starts no directive, so an address is no directive.
//!
//! A directive Blade does not know, such as CSS's `@media (…)`, is read as
//! any other. Its arguments need not be PHP, so what cannot be read of it is
//! not reported.

use std::ops::Range;

use lunarlight_facts::php;

use crate::read::{Reader, Source};

/// A place in a template that holds PHP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Region {
    /// The bytes of the PHP.
    pub(crate) code: Range<usize>,
    /// What is written before them, so that they are read as PHP.
    before: &'static str,
    /// And after them.
    after: &'static str,
    /// The directive they are the arguments of, with its bytes.
    directive: Option<(String, Range<usize>)>,
}

/// What could not be read of a template: a place, and what is wrong.
type Unread = (Range<usize>, &'static str);

/// Keeps the usages of the template `text`.
pub(crate) fn read(reader: &mut Reader<'_>, text: &str) {
    let (regions, unread) = regions(text);
    for (at, what) in unread {
        reader.problem(at, "unclosed", format!("nothing closes this {what}"));
    }
    for region in regions {
        let code = text.get(region.code.clone()).unwrap_or_default();
        let php = format!("{}{code}{}", region.before, region.after);
        let facts = php::read(&php);
        let directive = region.directive.as_ref();
        reader.read(&Source {
            text: &php,
            facts: &facts,
            at: region.before.len(),
            region: region.code.clone(),
            directive: directive.map(|(name, at)| (name.as_str(), at.clone())),
            report: directive.is_none(),
        });
    }
}

/// The name of the view at `path`, as Laravel names it: `checkout.summary`
/// for `resources/views/checkout/summary.blade.php`, and `tax::page` for a
/// module's.
pub(crate) fn view(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').collect();
    let views = parts.iter().rposition(|part| *part == "views")?;
    let name = parts.get(views + 1..)?.join(".");
    let name = name.strip_suffix(".blade.php")?;
    let module = match parts.as_slice() {
        ["Modules", module, ..] if views > 1 => Some(module.to_lowercase()),
        _ => None,
    };
    Some(match module {
        Some(module) => format!("{module}::{name}"),
        None => name.to_owned(),
    })
}

/// The places in `text` that hold PHP, and what could not be read.
pub(crate) fn regions(text: &str) -> (Vec<Region>, Vec<Unread>) {
    let mut scanner = Scanner {
        bytes: text.as_bytes(),
        regions: Vec::new(),
        unread: Vec::new(),
    };
    let mut at = 0;
    while at < scanner.bytes.len() {
        at = scanner.next(at);
    }
    (scanner.regions, scanner.unread)
}

struct Scanner<'t> {
    bytes: &'t [u8],
    regions: Vec<Region>,
    unread: Vec<Unread>,
}

impl Scanner<'_> {
    /// Reads what starts at `at`, and answers where to go on.
    fn next(&mut self, at: usize) -> usize {
        let rest = self.bytes.get(at..).unwrap_or_default();
        if rest.starts_with(b"{{--") {
            self.after(at, 4, b"--}}", "comment")
        } else if rest.starts_with(b"@{{") {
            self.after(at, 3, b"}}", "`@{{`")
        } else if rest.starts_with(b"{!!") {
            self.echo(at, 3, b"!!}")
        } else if rest.starts_with(b"{{") {
            self.echo(at, 2, b"}}")
        } else if rest.starts_with(b"<?php") || rest.starts_with(b"<?=") {
            let end = self.find(at, b"?>").map_or(self.bytes.len(), |end| end + 2);
            self.code(at..end, "", "", None);
            end
        } else if rest.starts_with(b"<x-") || rest.starts_with(b"<x:") {
            self.component(at + 3);
            at + 3
        } else if rest.starts_with(b"@") && !self.word(at.wrapping_sub(1)) {
            self.directive(at)
        } else {
            at + 1
        }
    }

    /// Keeps PHP at `code`, read with `before` and `after` around it.
    fn code(
        &mut self,
        code: Range<usize>,
        before: &'static str,
        after: &'static str,
        directive: Option<(String, Range<usize>)>,
    ) {
        self.regions.push(Region {
            code,
            before,
            after,
            directive,
        });
    }

    /// Where `needle` is next, from `at`.
    fn find(&self, at: usize, needle: &[u8]) -> Option<usize> {
        let rest = self.bytes.get(at..)?;
        let found = rest
            .windows(needle.len())
            .position(|window| window == needle);
        found.map(|found| at + found)
    }

    /// The byte after the `end` that closes what opens at `at` and is `open`
    /// bytes long. Without one, it is kept as unread, and the answer is the
    /// end of the template.
    fn after(&mut self, at: usize, open: usize, end: &[u8], what: &'static str) -> usize {
        match self.find(at + open, end) {
            Some(found) => found + end.len(),
            None => self.unclosed(at..at + open, what),
        }
    }

    /// Keeps that what is at `at` is not closed, and answers the end.
    fn unclosed(&mut self, at: Range<usize>, what: &'static str) -> usize {
        self.unread.push((at, what));
        self.bytes.len()
    }

    /// An echo that opens at `at` with `open` bytes and ends with `end`.
    fn echo(&mut self, at: usize, open: usize, end: &[u8]) -> usize {
        let start = at + open;
        match self.find(start, end) {
            Some(found) => {
                self.code(start..found, "<?php echo ", ";", None);
                found + end.len()
            }
            None => self.unclosed(at..start, "echo"),
        }
    }

    /// Whether the byte at `at` is part of a word.
    fn word(&self, at: usize) -> bool {
        let byte = self.bytes.get(at);
        byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'@')
    }

    /// A directive at `at`.
    fn directive(&mut self, at: usize) -> usize {
        let start = at + 1;
        let mut end = start;
        while self.word(end) && self.bytes.get(end) != Some(&b'@') {
            end += 1;
        }
        let name = self.bytes.get(start..end).unwrap_or_default();
        let name = String::from_utf8_lossy(name).into_owned();
        if self.bytes.get(start) == Some(&b'@') {
            // `@@if` is written out as `@if`.
            let mut after = start + 1;
            while self.word(after) {
                after += 1;
            }
            return after;
        }
        let mut open = end;
        while matches!(self.bytes.get(open), Some(b' ' | b'\t')) {
            open += 1;
        }
        let arguments = (self.bytes.get(open) == Some(&b'('))
            .then(|| self.closing(open))
            .flatten();
        match (name.as_str(), arguments) {
            ("", _) => start,
            ("verbatim", _) => self.after(at, end - at, b"@endverbatim", "`@verbatim`"),
            ("php", None) => match self.find(end, b"@endphp") {
                Some(close) => {
                    self.code(end..close, "<?php ", ";", None);
                    close + b"@endphp".len()
                }
                None => self.unclosed(at..end, "`@php`"),
            },
            (_, None) => end,
            ("php", Some(close)) => {
                self.code(open..close + 1, "<?php echo ", ";", None);
                close + 1
            }
            ("foreach" | "forelse", Some(close)) => {
                self.code(open..close + 1, "<?php foreach", "{}", None);
                close + 1
            }
            ("for", Some(close)) => {
                self.code(open..close + 1, "<?php for", "{}", None);
                close + 1
            }
            (_, Some(close)) => {
                let directive = Some((name, at..close + 1));
                self.code(open..close + 1, PHP_DIRECTIVE, ";", directive);
                close + 1
            }
        }
    }

    /// The `)` that closes the `(` at `open`. A parenthesis in a string is
    /// none.
    fn closing(&self, open: usize) -> Option<usize> {
        let mut depth = 0_usize;
        let mut quote = None;
        let mut escaped = false;
        let bytes = self.bytes.iter().enumerate().skip(open);
        for (at, byte) in bytes {
            match (quote, byte) {
                (Some(_), _) if escaped => escaped = false,
                (Some(_), b'\\') => escaped = true,
                (Some(open), byte) if open == *byte => quote = None,
                (None, b'\'' | b'"') => quote = Some(*byte),
                (None, b'(') => depth += 1,
                (None, b')') => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(at);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The attributes of a component's tag, from `at`, whose name starts with
    /// `:` and whose value is PHP.
    fn component(&mut self, mut at: usize) {
        let blank = |byte: &u8| byte.is_ascii_whitespace();
        loop {
            while self.bytes.get(at).is_some_and(blank) {
                at += 1;
            }
            let start = at;
            let name_ends = |byte: &u8| blank(byte) || matches!(byte, b'=' | b'>');
            while self.bytes.get(at).is_some_and(|byte| !name_ends(byte)) {
                at += 1;
            }
            let name = self.bytes.get(start..at).unwrap_or_default();
            match self.bytes.get(at) {
                Some(b'=') => {}
                Some(_) if at > start => continue,
                _ => return,
            }
            let quote = at + 1;
            let Some(&mark @ (b'"' | b'\'')) = self.bytes.get(quote) else {
                // A value without quotes is no PHP.
                at = quote;
                while self.bytes.get(at).is_some_and(|byte| !name_ends(byte)) {
                    at += 1;
                }
                continue;
            };
            let Some(close) = self.find(quote + 1, &[mark]) else {
                return;
            };
            if name.starts_with(b":") && !name.starts_with(b"::") {
                self.code(quote + 1..close, "<?php echo ", ";", None);
            }
            at = close + 1;
        }
    }
}

/// What a directive's arguments are read after: a call of [`DIRECTIVE`].
const PHP_DIRECTIVE: &str = "<?php __reef_directive";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::DIRECTIVE;

    #[test]
    fn the_name_given_to_a_directive_is_the_one_the_reader_knows() {
        assert_eq!(PHP_DIRECTIVE, format!("<?php {DIRECTIVE}"));
    }

    #[test]
    fn a_view_is_named_as_laravel_names_it() {
        assert_eq!(
            view("resources/views/checkout/summary.blade.php").as_deref(),
            Some("checkout.summary")
        );
        assert_eq!(
            view("Modules/Tax/resources/views/page.blade.php").as_deref(),
            Some("tax::page")
        );
        assert_eq!(view("views/a.blade.php").as_deref(), Some("a"));
        assert_eq!(view("resources/reviews/a.blade.php"), None);
        assert_eq!(view("resources/views/a.php"), None);
    }
}
