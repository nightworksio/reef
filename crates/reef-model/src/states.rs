//! How a format's own states and a workflow's are mapped to each other.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::State;

/// The states a catalog format keeps, such as PO's `fuzzy` or XLIFF's
/// `needs-review-translation`, and the workflow states they stand for, both
/// ways.
///
/// The two ways need not mirror each other. A format has fewer states than most
/// workflows, so several workflow states are written as one of the format's,
/// and that one is read as only one of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateMap {
    /// The workflow state each of the format's states is read as. A state that
    /// is not here is read as none, as is a message without a state.
    #[serde(default)]
    pub read: BTreeMap<String, State>,
    /// The format's states each workflow state may be written as, the first
    /// first. A format takes the first it has: XLIFF 1.2 and 2 name their
    /// states differently.
    ///
    /// A workflow state that is not here leaves the file's state as it is, and
    /// so does one that the file's state is already read as.
    #[serde(default)]
    pub write: BTreeMap<State, Vec<String>>,
}

impl StateMap {
    /// The map, from pairs of the format's state and the workflow's for each
    /// way.
    #[must_use]
    pub fn of(read: &[(&str, &str)], write: &[(&str, &[&str])]) -> Self {
        Self {
            read: read
                .iter()
                .map(|(native, state)| ((*native).to_owned(), State::new(*state)))
                .collect(),
            write: write
                .iter()
                .map(|(state, natives)| {
                    let natives = natives.iter().map(|native| (*native).to_owned());
                    (State::new(*state), natives.collect())
                })
                .collect(),
        }
    }

    /// The workflow state the format's `native` state is read as.
    #[must_use]
    pub fn read(&self, native: &str) -> Option<&State> {
        self.read.get(native)
    }

    /// The format's state to write for `state`, of those `known` to the file,
    /// or none when the file's state `now` is read as `state` already or the
    /// map has none.
    #[must_use]
    pub fn write(
        &self,
        state: &State,
        now: Option<&str>,
        known: impl Fn(&str) -> bool,
    ) -> Option<&str> {
        if now.and_then(|now| self.read(now)) == Some(state) {
            return None;
        }
        let natives = self.write.get(state)?;
        natives
            .iter()
            .map(String::as_str)
            .find(|native| known(native))
            .filter(|native| Some(*native) != now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> StateMap {
        StateMap::of(
            &[("fuzzy", "machine"), ("translated", "approved")],
            &[
                ("machine", &["fuzzy"]),
                ("reviewed", &["signed-off", "translated"]),
                ("approved", &["translated"]),
            ],
        )
    }

    #[test]
    fn a_state_is_read_as_the_map_says() {
        let map = map();
        assert_eq!(map.read("fuzzy"), Some(&State::new("machine")));
        assert_eq!(map.read("final"), None);
    }

    #[test]
    fn a_state_is_written_as_the_first_the_file_knows() {
        let map = map();
        let po = |native: &str| ["fuzzy", "translated"].contains(&native);
        let write = |state: &str, now| map.write(&State::new(state), now, po);
        assert_eq!(write("machine", None), Some("fuzzy"));
        assert_eq!(write("machine", Some("translated")), Some("fuzzy"));
        assert_eq!(write("reviewed", Some("fuzzy")), Some("translated"));
        assert_eq!(
            map.write(&State::new("reviewed"), None, |_| true),
            Some("signed-off")
        );
    }

    #[test]
    fn a_state_the_file_has_already_or_cannot_say_is_left() {
        let map = map();
        let write = |state: &str, now| map.write(&State::new(state), now, |_| true);
        assert_eq!(write("machine", Some("fuzzy")), None);
        assert_eq!(write("approved", Some("translated")), None);
        assert_eq!(write("reviewed", Some("signed-off")), None);
        assert_eq!(write("done", Some("fuzzy")), None);
        assert_eq!(map.write(&State::new("machine"), None, |_| false), None);
    }

    #[test]
    fn a_map_is_read_from_settings() {
        let map: StateMap = serde_json::from_str(
            r#"{"read": {"fuzzy": "machine"}, "write": {"machine": ["fuzzy"]}}"#,
        )
        .expect("it is a map");
        assert_eq!(
            map,
            StateMap::of(&[("fuzzy", "machine")], &[("machine", &["fuzzy"])])
        );
        assert!(serde_json::from_str::<StateMap>(r#"{"other": {}}"#).is_err());
        assert_eq!(
            serde_json::from_str::<StateMap>("{}").ok(),
            Some(StateMap::default())
        );
    }
}
