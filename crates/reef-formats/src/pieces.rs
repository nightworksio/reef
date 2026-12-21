//! A text as the pieces a file writes it in, for a change of a few of them.

use std::ops::Range;

/// One piece of a text: a character, an escape, or a tag kept as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Piece {
    /// Where it is written.
    pub(crate) at: Range<usize>,
    /// What it stands for.
    pub(crate) text: String,
    /// The place it is in, where one text is written in several: the segments
    /// of an XLIFF unit. A change within one place is written in it.
    pub(crate) place: usize,
}

/// A text, and where it is written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Pieces {
    /// Its pieces, in order.
    pub(crate) pieces: Vec<Piece>,
    /// Where a text goes when there is none yet.
    pub(crate) empty: usize,
}

/// What to write for a new text: `text` in place of the bytes at `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replace {
    pub(crate) at: Range<usize>,
    pub(crate) text: String,
}

impl Pieces {
    /// What its pieces say together.
    pub(crate) fn said(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect()
    }

    /// The smallest replacement that makes the text `new`: the pieces that
    /// both start and end it are kept as they are written. None when it is
    /// `new` already, and an error when the change is in several places.
    pub(crate) fn replace(&self, new: &str) -> Result<Option<Replace>, ()> {
        let mut text = new;
        let mut changed = self.pieces.as_slice();
        let mut before = None;
        while let [piece, pieces @ ..] = changed
            && let Some(rest) = text.strip_prefix(piece.text.as_str())
        {
            (text, changed, before) = (rest, pieces, Some(piece.at.end));
        }
        while let [pieces @ .., piece] = changed
            && let Some(rest) = text.strip_suffix(piece.text.as_str())
        {
            (text, changed) = (rest, pieces);
        }
        let text = text.to_owned();
        let at = match (changed.first(), changed.last()) {
            (Some(first), Some(last)) => {
                if changed.iter().any(|piece| piece.place != first.place) {
                    return Err(());
                }
                first.at.start..last.at.end
            }
            _ if text.is_empty() => return Ok(None),
            _ => {
                let first = self.pieces.first().map(|piece| piece.at.start);
                let at = before.or(first).unwrap_or(self.empty);
                at..at
            }
        };
        Ok(Some(Replace { at, text }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `a`, `&amp;` for `&`, and `b`, in a first place, and `c` in a second.
    fn pieces() -> Pieces {
        let piece = |at: Range<usize>, text: &str, place| Piece {
            at,
            text: text.to_owned(),
            place,
        };
        Pieces {
            pieces: vec![
                piece(0..1, "a", 0),
                piece(1..6, "&", 0),
                piece(6..7, "b", 0),
                piece(10..11, "c", 1),
            ],
            empty: 99,
        }
    }

    fn replace(pieces: &Pieces, new: &str) -> Option<(Range<usize>, String)> {
        let replace = pieces.replace(new).expect("it is in one place")?;
        Some((replace.at, replace.text))
    }

    #[test]
    fn only_what_differs_is_replaced() {
        let pieces = pieces();
        let text: String = pieces
            .pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect();
        assert_eq!(text, "a&bc");
        assert_eq!(replace(&pieces, "a&bc"), None);
        assert_eq!(replace(&pieces, "a&xbc"), Some((6..6, "x".to_owned())));
        assert_eq!(replace(&pieces, "a+bc"), Some((1..6, "+".to_owned())));
        assert_eq!(replace(&pieces, "xa&bc"), Some((0..0, "x".to_owned())));
        assert_eq!(replace(&pieces, "a&bcx"), Some((11..11, "x".to_owned())));
        assert_eq!(replace(&pieces, "c"), Some((0..7, String::new())));
        assert_eq!(replace(&pieces, "a&b"), Some((10..11, String::new())));
    }

    #[test]
    fn a_repeated_piece_is_kept_once() {
        let pieces = pieces();
        assert_eq!(replace(&pieces, "a&bbc"), Some((7..7, "b".to_owned())));
        assert_eq!(replace(&pieces, "aa&bc"), Some((1..1, "a".to_owned())));
        let twice = Pieces {
            pieces: vec![
                Piece {
                    at: 0..1,
                    text: "a".to_owned(),
                    place: 0,
                },
                Piece {
                    at: 1..2,
                    text: "a".to_owned(),
                    place: 0,
                },
            ],
            empty: 0,
        };
        // The piece that ends it is not also the one that starts it.
        assert_eq!(replace(&twice, "a"), Some((1..2, String::new())));
    }

    #[test]
    fn a_change_in_two_places_is_refused() {
        assert_eq!(
            pieces().replace("a&xc"),
            Ok(Some(Replace {
                at: 6..7,
                text: "x".to_owned()
            }))
        );
        assert_eq!(pieces().replace("ax"), Err(()));
    }

    #[test]
    fn a_text_without_pieces_goes_where_it_belongs() {
        let empty = Pieces {
            pieces: vec![],
            empty: 4,
        };
        assert_eq!(replace(&empty, ""), None);
        assert_eq!(replace(&empty, "new"), Some((4..4, "new".to_owned())));
    }
}
