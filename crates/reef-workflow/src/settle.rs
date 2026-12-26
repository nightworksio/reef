//! A conflict of where a translation stands, settled as the workflow lets
//! whoever settles it.

use jiff::Timestamp;
use reef_model::{Fingerprint, State};

use crate::{Actor, By, Conflict, Flow, Refusal, Standing};

/// One way to settle a conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice<'c> {
    /// One of the standings two branches gave the key.
    Given {
        /// Each it was given.
        kept: &'c [Standing],
        /// The one chosen.
        given: &'c Standing,
    },
    /// The state the file says, which its record then follows.
    File {
        /// What the record holds.
        kept: &'c Standing,
        /// The state the file says.
        file: &'c State,
    },
}

impl Choice<'_> {
    /// The state it names.
    #[must_use]
    pub const fn state(&self) -> &State {
        match self {
            Self::Given { given, .. } => &given.state,
            Self::File { file, .. } => file,
        }
    }
}

impl Conflict {
    /// Every way to settle it: each standing the key was given, or the
    /// state its file says.
    #[must_use]
    pub fn choices(&self) -> Vec<Choice<'_>> {
        match self {
            Self::Twice { kept, .. } => {
                let each = kept.iter();
                each.map(|given| Choice::Given { kept, given }).collect()
            }
            Self::Disagree { kept, file, .. } => vec![Choice::File { kept, file }],
        }
    }
}

impl Flow<'_> {
    /// Where a translation in conflict stands once `settler` settles it as
    /// `choice` at `at`. Its source's fingerprint is now `source`, and
    /// `text` is that of the text in its catalog, where there is one
    /// ([`kept_text`](crate::kept_text)).
    ///
    /// Settling is no way around the workflow:
    ///
    /// - A standing the key was given is taken as it was given, where it is
    ///   of the text there now and `settler` might have made a move into its
    ///   state. One of another text says nothing of this one, which then
    ///   stands where a new translation does, moved by `settler`.
    /// - The state its file says is a move `settler` makes from where its
    ///   record stands, held to [`may`](Self::may). Back to `missing`, to
    ///   `source_changed`, to where a text nobody looked at stands, or to a
    ///   state every way to the record's goes through, needs no transition,
    ///   where `settler` might have moved it there. A text its
    ///   record does not know is by someone Reef cannot name, as where the
    ///   record follows its file by itself.
    ///
    /// # Errors
    ///
    /// Why the workflow does not let them, as [`may`](Self::may) says.
    pub fn settle(
        &self,
        choice: &Choice<'_>,
        settler: &Actor,
        (source, text): (Option<&Fingerprint>, Option<&Fingerprint>),
        at: Timestamp,
    ) -> Result<Standing, Refusal> {
        match *choice {
            Choice::Given { kept, given } => self.given(kept, given, settler, text, at),
            Choice::File { kept, file } => self.follows(kept, file, settler, (source, text), at),
        }
    }

    /// `given`, one of the standings `kept`, of the text `text`.
    fn given(
        self,
        kept: &[Standing],
        given: &Standing,
        settler: &Actor,
        text: Option<&Fingerprint>,
        at: Timestamp,
    ) -> Result<Standing, Refusal> {
        let Some(text) = text else {
            return Ok(Standing::missing());
        };
        let of_text = || kept.iter().filter(|one| one.text.as_ref() == Some(text));
        let by = settler.by();
        // Any record that says the settler wrote the text makes it theirs.
        let theirs = of_text().any(|one| one.writer() == Some(&by));
        if given.text.as_ref() == Some(text) {
            self.entered(given, theirs, settler, &|_| true)?;
            return Ok(given.clone());
        }
        let known = of_text().next();
        let writer = match known.and_then(Standing::writer) {
            Some(writer) if of_text().all(|one| one.writer() == Some(writer)) => writer.clone(),
            _ => By::Unknown,
        };
        let anew = Standing {
            state: self.unreviewed(),
            fingerprint: known.unwrap_or(given).fingerprint.clone(),
            author: (writer != by).then_some(writer),
            by: Some(by),
            text: Some(text.clone()),
            at: Some(at),
        };
        self.entered(&anew, theirs, settler, &|_| true)?;
        Ok(anew)
    }

    /// The record `kept`, moved to the state `file` its file says.
    fn follows(
        self,
        kept: &Standing,
        file: &State,
        settler: &Actor,
        (source, text): (Option<&Fingerprint>, Option<&Fingerprint>),
        at: Timestamp,
    ) -> Result<Standing, Refusal> {
        let before = if text.is_some() && kept.text.as_ref() == text {
            kept.clone()
        } else {
            Standing {
                by: None,
                author: None,
                text: text.cloned(),
                ..kept.clone()
            }
        };
        let stands = Standing {
            state: file.clone(),
            ..before.clone()
        };
        if let Err(why) = self.may(&before, file, settler) {
            // No move of theirs leads there: back, or back to a start and on
            // from there, by one they might have made.
            let back = self.is_back(&kept.state, file);
            if !back && (*file != self.unreviewed() || self.is_start(&kept.state)) {
                return Err(why);
            }
            let theirs = before.writer() == Some(&settler.by());
            let out_of = |from: &State| back || self.is_start(from);
            self.entered(&stands, theirs, settler, &out_of)?;
        }
        // Whoever moved on one that was not said to be outdated may have had
        // its old source in front of them: the record keeps the one it
        // translates, and that outdates it.
        let untold = !self.is_start(&kept.state) && source.is_some_and(|now| kept.is_behind(now));
        let by = settler.by();
        Ok(Standing {
            fingerprint: if untold {
                kept.fingerprint.clone()
            } else {
                source.cloned()
            },
            author: stands.kept_author(Some(&by)),
            by: Some(by),
            at: Some(at),
            ..stands
        })
    }

    /// That `actor` might have moved the translation at `standing` into its
    /// state, by any transition that leads there from a state `out_of` takes,
    /// its text by `actor` where it is `theirs`.
    fn entered(
        self,
        standing: &Standing,
        theirs: bool,
        actor: &Actor,
        out_of: &dyn Fn(&State) -> bool,
    ) -> Result<(), Refusal> {
        if self.is_start(&standing.state) {
            return Ok(());
        }
        let author = if theirs {
            Some(actor.by())
        } else {
            standing.kept_author(None)
        };
        let ways = self.workflow().transitions.iter();
        let mut refused = None;
        for way in ways.filter(|way| way.to == standing.state && out_of(&way.from)) {
            let before = Standing {
                state: way.from.clone(),
                by: None,
                author: author.clone(),
                ..standing.clone()
            };
            match self.may(&before, &way.to, actor) {
                Ok(_) => return Ok(()),
                Err(why) => refused = refused.or(Some(why)),
            }
        }
        Err(refused.unwrap_or_else(|| Refusal::NoWay {
            from: State::new(State::MISSING),
            to: standing.state.clone(),
        }))
    }

    /// Where a translation nobody is known to have looked at stands: where
    /// an engine's lands, or the first state a missing one moves to.
    fn unreviewed(self) -> State {
        let workflow = self.workflow();
        let first = || {
            let mut states = workflow.states.iter();
            let missing = State::new(State::MISSING);
            states.find(|state| workflow.transition(&missing, state).is_some())
        };
        let state = workflow.machine.as_ref().or_else(first);
        state.unwrap_or(&workflow.source_changed).clone()
    }

    /// Whether `state` is where a translation starts, or starts again:
    /// `missing` and `source_changed`, which ship nothing anyone approved.
    fn is_start(self, state: &State) -> bool {
        state.as_str() == State::MISSING || *state == self.workflow().source_changed
    }

    /// Whether `to` is back from `from`: a start, or a state every way from a
    /// start to `from` goes through and no way of `from` leads to again.
    /// That `to` merely leads to `from` says nothing, as the translation may
    /// have come by another way; and where `from` leads to it, as from
    /// `rejected` round to `approved`, it is ahead too, and `may` says.
    /// Nothing but a start is back from a start.
    fn is_back(self, from: &State, to: &State) -> bool {
        if self.is_start(to) || self.is_start(from) {
            return self.is_start(to);
        }
        let ahead = self.workflow().reachable(from).contains(to);
        !ahead && self.reached_past(None, from) && !self.reached_past(Some(to), from)
    }

    /// Whether any way leads from a start to `state`, past none that goes
    /// through `without`.
    fn reached_past(self, without: Option<&State>, state: &State) -> bool {
        let workflow = self.workflow();
        let mut next = vec![State::new(State::MISSING), workflow.source_changed.clone()];
        let mut reached = next.clone();
        while let Some(from) = next.pop() {
            for way in workflow.transitions.iter().filter(|way| way.from == from) {
                if Some(&way.to) != without && !reached.contains(&way.to) {
                    reached.push(way.to.clone());
                    next.push(way.to.clone());
                }
            }
        }
        reached.contains(state)
    }
}
