//! Where a new message goes among those a file has: beside the one it is
//! beside in the source language.

use reef_model::Key;

/// The keys of a catalog in the source language, in the order of its file. A
/// new message of a translation goes where its key is among them. The order of
/// no key says nothing, and a format then has its own way.
#[derive(Debug, Clone, Copy, Default)]
pub struct Order<'o>(&'o [Key]);

/// What a new message goes beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside<T> {
    /// After this one.
    After(T),
    /// Before this one.
    Before(T),
}

impl<T> Beside<(T, T)> {
    /// The nearest of what has a first and a last part, as a message with
    /// plural forms does: after its last, or before its first.
    pub(crate) fn nearest(self) -> Beside<T> {
        match self {
            Self::After((_, last)) => Beside::After(last),
            Self::Before((first, _)) => Beside::Before(first),
        }
    }
}

impl<'o> Order<'o> {
    /// The order of `keys`.
    #[must_use]
    pub const fn of(keys: &'o [Key]) -> Self {
        Self(keys)
    }

    /// What the new message `key` goes beside, of what `there` finds the file
    /// to have of another: after the nearest one before it in the source, or
    /// else before the nearest one after it. Nothing where the source does not
    /// have the key, or the file has none of the others.
    pub(crate) fn beside<T>(
        self,
        key: &Key,
        there: impl Fn(&Key) -> Option<T>,
    ) -> Option<Beside<T>> {
        let at = self.0.iter().position(|one| one == key)?;
        let (before, after) = self.0.split_at(at);
        let earlier = before.iter().rev().find_map(&there).map(Beside::After);
        earlier.or_else(|| after.iter().find_map(there).map(Beside::Before))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_goes_beside_the_nearest_that_is_there() {
        let keys = ["a", "b", "c", "d", "e"].map(Key::new);
        let beside = |key: &str, has: &str| {
            let there = |other: &Key| has.contains(other.as_str()).then(|| other.to_string());
            Order::of(&keys).beside(&Key::new(key), there)
        };
        let (after, before) = (
            |key: &str| Some(Beside::After(key.to_owned())),
            |key: &str| Some(Beside::Before(key.to_owned())),
        );
        assert_eq!(beside("d", "abe"), after("b"));
        assert_eq!(beside("b", "ae"), after("a"));
        assert_eq!(beside("b", "de"), before("d"));
        assert_eq!(beside("a", "ce"), before("c"));
        assert_eq!(beside("c", ""), None);
        assert_eq!(beside("x", "abe"), None);
        let there = |key: &Key| Some(key.clone());
        let after_a = Some(Beside::After(Key::new("a")));
        assert_eq!(Order::of(&keys).beside(&Key::new("b"), there), after_a);
        assert_eq!(Order::default().beside(&Key::new("a"), there), None);
        assert_eq!(Beside::After((1, 2)).nearest(), Beside::After(2));
        assert_eq!(Beside::Before((1, 2)).nearest(), Beside::Before(1));
    }
}
