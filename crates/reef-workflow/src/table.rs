//! How a format's own states and a workflow's meet.

use reef_model::{State, StateMap};

/// The states a catalog format writes, such as PO's `fuzzy` or XLIFF's
/// `signed-off`, and the workflow states they stand for, both ways.
///
/// A format reads its own state into a workflow state as it reads a file, so
/// a catalog's entry carries the workflow's. What this table adds is the way
/// back: what a workflow state is written as, and so whether a file that says
/// one state may still hold a translation recorded in another.
///
/// The format's map of its states, [`StateMap`], is one.
pub trait StateTable {
    /// Each of the format's states, with the workflow state it is read as.
    fn reads(&self) -> Vec<(&str, &State)>;

    /// The format's states `state` may be written as, the first first. A file
    /// takes the first it knows. Empty for a state the format cannot say,
    /// which leaves the file's state as it was.
    fn writes(&self, state: &State) -> &[String];

    /// The workflow state the format's `native` state is read as.
    fn read(&self, native: &str) -> Option<&State> {
        self.reads()
            .into_iter()
            .find(|(own, _)| *own == native)
            .map(|(_, state)| state)
    }

    /// The workflow states a translation in `state` is read back as once it
    /// is written: `state` itself where the format can say it, other states
    /// where it says it as one of theirs, and none where it cannot say it.
    fn round_trip(&self, state: &State) -> Vec<&State> {
        let mut back: Vec<&State> = Vec::new();
        for native in self.writes(state) {
            if let Some(read) = self.read(native)
                && !back.contains(&read)
            {
                back.push(read);
            }
        }
        back
    }

    /// Whether a file that says `file` may hold a translation recorded as
    /// `kept`: they are the same, the format writes `kept` as a state it reads
    /// as `file`, or it cannot say `kept` at all and leaves its state be.
    fn agrees(&self, kept: &State, file: &State) -> bool {
        kept == file || self.writes(kept).is_empty() || self.round_trip(kept).contains(&file)
    }

    /// Whether a file that says `file` of a translation, or nothing, says what
    /// is recorded of it, `kept`: as [`agrees`](Self::agrees), and a file that
    /// is silent does only where the format cannot say `kept`.
    fn says(&self, kept: &State, file: Option<&State>) -> bool {
        file.map_or_else(
            || self.writes(kept).is_empty(),
            |file| self.agrees(kept, file),
        )
    }
}

impl StateTable for StateMap {
    fn reads(&self) -> Vec<(&str, &State)> {
        self.read
            .iter()
            .map(|(native, state)| (native.as_str(), state))
            .collect()
    }

    fn writes(&self, state: &State) -> &[String] {
        self.write.get(state).map_or(&[], Vec::as_slice)
    }
}
