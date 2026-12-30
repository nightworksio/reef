//! What each side of a conflict changed: every text of it beside the one both
//! sides last agreed on, so that somebody sees which of several differs.

use crate::api::{Conflict, Side, Text, Which};

/// What a side did to a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// It is as it was.
    Same,
    /// It is another.
    Changed,
    /// There was none.
    Added,
    /// It is gone, and is shown as it was.
    Gone,
}

/// A text of a side, and what was done to it, where that is known.
pub type Marked = (Text, Option<Mark>);

impl Conflict {
    /// The texts both sides last agreed on, where there were any.
    fn base(&self) -> Option<&[Text]> {
        let mut sides = self.sides.iter();
        let base = sides.find(|side| side.side == Which::Base)?;
        base.texts.as_deref()
    }

    /// Each text of `side` with what was done to it, and those it took out
    /// after them. Nothing is known of the base itself, nor where there is
    /// none; and a side the message is gone from has no text.
    #[must_use]
    pub fn marked(&self, side: &Side) -> Vec<Marked> {
        let texts = side.texts.as_deref().unwrap_or_default();
        let base = self.base().filter(|_| side.side != Which::Base);
        let (Some(base), Some(_)) = (base, &side.texts) else {
            return texts.iter().map(|text| (text.clone(), None)).collect();
        };
        let of = |texts: &[Text], when: &str| texts.iter().find(|text| text.when == when).cloned();
        let there = texts.iter().map(|text| {
            let mark = match of(base, &text.when) {
                None => Mark::Added,
                Some(was) if was == *text => Mark::Same,
                Some(_) => Mark::Changed,
            };
            (text.clone(), Some(mark))
        });
        let gone = base.iter().filter(|was| of(texts, &was.when).is_none());
        let gone = gone.map(|was| (was.clone(), Some(Mark::Gone)));
        there.chain(gone).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(side: Which, texts: Option<&[(&str, &str)]>) -> Side {
        let texts = texts.map(|texts| {
            let texts = texts.iter().map(|(when, text)| Text {
                when: (*when).to_owned(),
                text: (*text).to_owned(),
            });
            texts.collect()
        });
        Side {
            side,
            id: None,
            texts,
            state: None,
            by: None,
            name: None,
            at: None,
        }
    }

    fn conflict(sides: Vec<Side>) -> Conflict {
        Conflict {
            path: String::new(),
            key: String::new(),
            what: String::new(),
            choices: Vec::new(),
            sides,
        }
    }

    fn marks(conflict: &Conflict, at: usize) -> Vec<(String, Option<Mark>)> {
        let marked = conflict.marked(&conflict.sides[at]).into_iter();
        marked.map(|(text, mark)| (text.text, mark)).collect()
    }

    #[test]
    fn each_text_says_what_its_side_did_to_it() {
        let conflict = conflict(vec![
            side(
                Which::File,
                Some(&[("one", "a"), ("few", "x"), ("=0", "n")]),
            ),
            side(
                Which::Base,
                Some(&[("one", "a"), ("few", "b"), ("many", "c")]),
            ),
            side(Which::Store, None),
        ]);
        let said = |text: &str, mark| (text.to_owned(), mark);
        assert_eq!(
            marks(&conflict, 0),
            [
                said("a", Some(Mark::Same)),
                said("x", Some(Mark::Changed)),
                said("n", Some(Mark::Added)),
                said("c", Some(Mark::Gone)),
            ]
        );
        let base = ["a", "b", "c"].map(|text| said(text, None));
        assert_eq!(marks(&conflict, 1), base);
        // One the message is gone from has nothing to say of a text.
        assert_eq!(marks(&conflict, 2), []);
    }

    #[test]
    fn without_a_text_to_go_by_nothing_is_said_of_any() {
        let file = || side(Which::File, Some(&[("", "a")]));
        let said = [("a".to_owned(), None)];
        assert_eq!(marks(&conflict(vec![file()]), 0), said);
        let gone = conflict(vec![file(), side(Which::Base, None)]);
        assert_eq!(marks(&gone, 0), said);
    }
}
