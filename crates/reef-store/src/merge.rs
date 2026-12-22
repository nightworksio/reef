//! What a message is to the three-way merge of `hybrid` truth.
//!
//! In `hybrid` truth both the files and the store are written, and a sync
//! brings them together key by key: a three-way merge of the **base**, what
//! the two last agreed on, with the **file**'s value and the **store**'s.
//! The merge is `lunarlight-merge`'s, for any value by key, with its laws held
//! by its own property tests. Until it lands, `hybrid` is refused
//! ([`Mode::of`](crate::Mode::of)), and nothing here merges.
//!
//! What Reef says of a catalog to it:
//!
//! - **A message merges whole**, every variant and its description together,
//!   as a [`Held`]. A plural form is never taken from one side and its
//!   neighbour from the other: the result would be a message nobody wrote.
//! - **Two messages are the same where their fingerprints are**
//!   ([`Held::fingerprint`]): a side that did not change a message holds the
//!   base's fingerprint for it, whatever else differs.
//! - **The base is kept whole**, as a [`Stored`] for each sheet at
//!   [`Kind::Base`](crate::Kind::Base), and not only its fingerprints, so a
//!   conflict shows all three sides ([`Sides`]).
//! - **A conflict goes to the [`Queue`](crate::Queue)** as a
//!   [`Conflict::Message`](crate::Conflict::Message): an edit on both sides,
//!   an edit on one and a removal on the other, or the same key added on both
//!   with different messages. Neither side is changed until someone chooses.
//!
//! What Reef holds of a catalog once the merge is here, by its own property
//! tests: a catalog merged with itself is the same bytes, and a change to one
//! key, in the file or in the store, survives a sync.
//!
//! [`Held`]: crate::Held
//! [`Held::fingerprint`]: crate::Held::fingerprint
//! [`Stored`]: crate::Stored

use crate::Held;

/// One of the three sides of a merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// What the files and the store last agreed on.
    Base,
    /// What the catalog's file holds.
    File,
    /// What the store holds.
    Store,
}

/// What each side holds of one key: nothing where it has no message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sides {
    /// What the files and the store last agreed on.
    pub base: Option<Held>,
    /// What the file holds.
    pub file: Option<Held>,
    /// What the store holds.
    pub store: Option<Held>,
}

impl Sides {
    /// What `side` holds.
    #[must_use]
    pub const fn get(&self, side: Side) -> Option<&Held> {
        match side {
            Side::Base => self.base.as_ref(),
            Side::File => self.file.as_ref(),
            Side::Store => self.store.as_ref(),
        }
    }
}
