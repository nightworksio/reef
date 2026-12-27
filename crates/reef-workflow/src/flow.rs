//! Moving a translation through one locale's workflow.

use std::fmt;

use jiff::Timestamp;
use reef_config::{Config, Transition, UnknownAuthor, Workflow};
use reef_model::{Fingerprint, Locale, Role, State};

use crate::{Actor, By, Standing};

/// One locale's workflow, as the rules a move is held to.
#[derive(Debug, Clone, Copy)]
pub struct Flow<'w> {
    workflow: &'w Workflow,
}

impl<'w> Flow<'w> {
    /// The rules of `workflow`.
    #[must_use]
    pub const fn new(workflow: &'w Workflow) -> Self {
        Self { workflow }
    }

    /// The rules of `locale`'s workflow in `config`.
    #[must_use]
    pub fn of(config: &'w Config, locale: &Locale) -> Self {
        Self::new(config.workflow.get(locale))
    }

    /// The workflow.
    #[must_use]
    pub const fn workflow(&self) -> &'w Workflow {
        self.workflow
    }

    /// The transition `actor` would make, moving a translation that stands
    /// at `standing` to `to`.
    ///
    /// # Errors
    ///
    /// Why they may not: there is no such transition, it needs a role they
    /// do not hold, or it needs someone other than who made the move before
    /// or wrote the translation. One without a role needs the translator's
    /// of a person, unless the workflow is open to anyone, and none of an
    /// engine.
    pub fn may(
        &self,
        standing: &Standing,
        to: &State,
        actor: &Actor,
    ) -> Result<&'w Transition, Refusal> {
        let way = self
            .workflow
            .transition(&standing.state, to)
            .ok_or_else(|| Refusal::NoWay {
                from: standing.state.clone(),
                to: to.clone(),
            })?;
        let (held, needed): (&[Role], _) = match actor {
            Actor::Person { roles, .. } => (roles, self.workflow.needs(way)),
            Actor::Engine(_) => (&[], way.role.clone()),
        };
        if let Some(needed) = needed
            && !held.iter().any(|role| self.workflow.holds(role, &needed))
        {
            return Err(Refusal::Role { needed });
        }
        let by = actor.by();
        if way.someone_else && (standing.by.as_ref() == Some(&by) || standing.writer() == Some(&by))
        {
            return Err(Refusal::SomeoneElse);
        }
        if way.someone_else && self.unattributed(standing) {
            return Err(Refusal::Unattributed);
        }
        Ok(way)
    }

    /// Whether who wrote the translation at `standing` may be anyone, the
    /// one who moves it too: Reef cannot name them
    /// ([`Standing::unattributed`]), and the workflow says such an author
    /// may be anyone.
    #[must_use]
    pub fn unattributed(&self, standing: &Standing) -> bool {
        self.workflow.unknown_author == UnknownAuthor::Anyone && standing.unattributed()
    }

    /// The states `actor` may move a translation that stands at `standing`
    /// to, in the workflow's order.
    #[must_use]
    pub fn moves(&self, standing: &Standing, actor: &Actor) -> Vec<&'w State> {
        let workflow = self.workflow;
        workflow
            .states
            .iter()
            .filter(|to| self.may(standing, to, actor).is_ok())
            .collect()
    }

    /// The translation at `standing`, moved to `to` by `actor` at `at`. Its
    /// source's fingerprint is now `source`.
    ///
    /// # Errors
    ///
    /// Why it may not be moved: as [`may`](Self::may) says, or because its
    /// source changed since and its state does not say so yet
    /// ([`refresh`](Self::refresh) moves it first).
    pub fn advance(
        &self,
        standing: &Standing,
        to: &State,
        actor: &Actor,
        source: &Fingerprint,
        at: Timestamp,
    ) -> Result<Standing, Refusal> {
        let changed = &self.workflow.source_changed;
        if standing.is_behind(source) && standing.state != *changed {
            return Err(Refusal::Behind {
                changed: changed.clone(),
            });
        }
        self.may(standing, to, actor)?;
        let by = actor.by();
        let author = standing.kept_author(Some(&by));
        Ok(Standing {
            state: to.clone(),
            fingerprint: Some(source.clone()),
            by: Some(by),
            author,
            text: standing.text.clone(),
            at: Some(at),
        })
    }

    /// The translation at `standing` once `actor` wrote it anew at `at`, its
    /// source's fingerprint now `source` and its text's `text`
    /// ([`Fingerprint::of_message`]), in `to` or, without one, where a new
    /// translation of theirs lands first.
    ///
    /// A text written anew is theirs, and starts again: from `missing`, or
    /// from `source_changed` where the one it replaces is outdated. It lands
    /// in `to` where that is reached from there by moves each theirs to make
    /// as its writer, so that none on the way needs someone else; and
    /// without a state named, in the first state a new translation of
    /// theirs may go to that is not where an engine's lands, or that one
    /// where it is the only one. To write anew a translation that is there,
    /// they hold the translator's role, or the role of a move into the state
    /// it stands in: a transition open to anyone opens the writing of a new
    /// one, never the replacing of one someone looked at.
    ///
    /// # Errors
    ///
    /// Why it may not land there: the role it asks, as [`may`](Self::may)
    /// says of the first move on the way that is not theirs, or that no
    /// move leads there.
    pub fn write(
        &self,
        standing: &Standing,
        to: Option<&State>,
        actor: &Actor,
        (source, text): (&Fingerprint, &Fingerprint),
        at: Timestamp,
    ) -> Result<Standing, Refusal> {
        let workflow = self.workflow;
        let missing = State::new(State::MISSING);
        if standing.state != missing {
            self.replaces(standing, actor)?;
        }
        let start = if standing.state == workflow.source_changed {
            &standing.state
        } else {
            &missing
        };
        // Nothing of the text it replaces counts for theirs.
        let theirs = |state: &State| Standing {
            state: state.clone(),
            by: Some(actor.by()),
            ..Standing::missing()
        };
        let to = if let Some(to) = to {
            to.clone()
        } else {
            self.lands(&theirs(start), actor)?
        };
        let reached = self.reached(start, actor, &theirs);
        if reached.contains(&&to) {
            return Ok(Standing {
                state: to,
                fingerprint: Some(source.clone()),
                by: Some(actor.by()),
                author: None,
                text: Some(text.clone()),
                at: Some(at),
            });
        }
        // The first move on a way there that is not theirs says why.
        let towards = workflow.transitions.iter().filter(|way| {
            (way.from == *start || reached.contains(&&way.from))
                && !reached.contains(&&way.to)
                && (way.to == to || workflow.reachable(&way.to).contains(&to))
        });
        let mut why = towards.filter_map(|way| self.may(&theirs(&way.from), &way.to, actor).err());
        Err(why
            .find(|why| !matches!(why, Refusal::NoWay { .. }))
            .unwrap_or_else(|| Refusal::NoWay {
                from: start.clone(),
                to,
            }))
    }

    /// Whether `actor` may write anew the translation at `standing`, which
    /// is there: they hold the translator's role, or the role of a move into
    /// the state it stands in.
    fn replaces(self, standing: &Standing, actor: &Actor) -> Result<(), Refusal> {
        let workflow = self.workflow;
        let translator = Role::new(Role::TRANSLATOR);
        let held: &[Role] = match actor {
            Actor::Person { roles, .. } => roles,
            Actor::Engine(_) => &[],
        };
        let into = workflow
            .transitions
            .iter()
            .filter(|way| way.to == standing.state);
        let mut needed = into
            .filter_map(|way| way.role.as_ref())
            .chain([&translator]);
        if needed.any(|needed| held.iter().any(|role| workflow.holds(role, needed))) {
            return Ok(());
        }
        Err(Refusal::Role {
            needed: translator.clone(),
        })
    }

    /// The states a text `actor` wrote reaches from `start`, by moves each
    /// theirs to make as its writer, in the order they are reached.
    fn reached(
        self,
        start: &State,
        actor: &Actor,
        theirs: &dyn Fn(&State) -> Standing,
    ) -> Vec<&'w State> {
        let mut reached: Vec<&'w State> = Vec::new();
        let mut next: Vec<State> = vec![start.clone()];
        while let Some(from) = next.pop() {
            for way in self
                .workflow
                .transitions
                .iter()
                .filter(|way| way.from == from)
            {
                if !reached.contains(&&way.to) && self.may(&theirs(&from), &way.to, actor).is_ok() {
                    reached.push(&way.to);
                    next.push(way.to.clone());
                }
            }
        }
        reached
    }

    /// Where a new translation of `actor`'s that stands at `standing` lands
    /// first: the first state they may move it to that is not where an
    /// engine's lands, or that one where it is the only one.
    ///
    /// # Errors
    ///
    /// There is none: what the first state they may not move it to asks of
    /// them, or that no transition leads anywhere from it.
    fn lands(self, standing: &Standing, actor: &Actor) -> Result<State, Refusal> {
        let moves = self.moves(standing, actor);
        let machine = self.workflow.machine.as_ref();
        let human = moves.iter().find(|state| Some(**state) != machine);
        if let Some(first) = human.or_else(|| moves.first()) {
            return Ok((*first).clone());
        }
        let states = self.workflow.states.iter();
        let refusals = states.filter_map(|to| self.may(standing, to, actor).err());
        let mut refusals = refusals.filter(|why| !matches!(why, Refusal::NoWay { .. }));
        Err(refusals.next().unwrap_or_else(|| Refusal::NoWay {
            from: standing.state.clone(),
            to: standing.state.clone(),
        }))
    }

    /// The translation at `standing`, after the engine `engine` proposed a
    /// new one at `at`, of the source `source`, its text `text`: in the
    /// state the workflow keeps an engine's translation in, and never
    /// further.
    ///
    /// An engine may propose again for a translation in that state, and
    /// otherwise makes the transition to it, which must need no role.
    ///
    /// # Errors
    ///
    /// The workflow keeps no engine's translation, or the transition to that
    /// state is not the engine's to make from where the translation stands.
    pub fn propose(
        &self,
        standing: &Standing,
        engine: &str,
        (source, text): (&Fingerprint, &Fingerprint),
        at: Timestamp,
    ) -> Result<Standing, Refusal> {
        let machine = self.workflow.machine.as_ref().ok_or(Refusal::NoMachine)?;
        let actor = Actor::Engine(engine.to_owned());
        if standing.state != *machine {
            let changed = &self.workflow.source_changed;
            if standing.is_behind(source) && standing.state != *changed {
                return Err(Refusal::Behind {
                    changed: changed.clone(),
                });
            }
            self.may(standing, machine, &actor)?;
        }
        Ok(Standing {
            state: machine.clone(),
            fingerprint: Some(source.clone()),
            by: Some(actor.by()),
            author: None,
            text: Some(text.clone()),
            at: Some(at),
        })
    }

    /// The translation at `standing` once its source's fingerprint is
    /// `source`, if that moves it: a translation whose source changed goes
    /// to [`source_changed`](Workflow::source_changed) at `at`, and keeps
    /// the fingerprint of the source it translates.
    ///
    /// A missing translation stays missing, and one that is already there
    /// stays.
    #[must_use]
    pub fn refresh(
        &self,
        standing: &Standing,
        source: &Fingerprint,
        at: Timestamp,
    ) -> Option<Standing> {
        let changed = &self.workflow.source_changed;
        let stays = standing.state.as_str() == State::MISSING || standing.state == *changed;
        (!stays && standing.is_behind(source)).then(|| Standing {
            state: changed.clone(),
            fingerprint: standing.fingerprint.clone(),
            by: Some(By::Reef),
            author: standing.kept_author(None),
            text: standing.text.clone(),
            at: Some(at),
        })
    }
}

/// Why a translation may not be moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// No transition leads from where it stands to where it was to go.
    NoWay {
        /// Where it stands.
        from: State,
        /// Where it was to go.
        to: State,
    },
    /// The transition needs a role the actor does not hold. An engine holds
    /// none.
    Role {
        /// The role.
        needed: Role,
    },
    /// The transition needs a second pair of eyes, and the actor made the
    /// move before it.
    SomeoneElse,
    /// The transition needs someone other than who wrote the text, which
    /// Reef cannot name, and the workflow says such an author may be anyone.
    Unattributed,
    /// The workflow keeps no engine's translation.
    NoMachine,
    /// The source changed since, and the translation is not yet in the
    /// state that says so.
    Behind {
        /// That state.
        changed: State,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoWay { from, to } => write!(
                f,
                "no transition leads from `{from}` to `{to}`; \
                 add a `[[workflow.transition]]`, or move it where one leads"
            ),
            Self::Role { needed } => write!(
                f,
                "the move needs the role `{needed}`; ask someone who holds it in this locale"
            ),
            Self::SomeoneElse => f.write_str(
                "the move needs someone other than who made the one before; ask someone else",
            ),
            Self::Unattributed => f.write_str(
                "the move needs someone other than who wrote the text, and who wrote it is not known; \
                 have the text saved in Reef, then ask someone else",
            ),
            Self::NoMachine => f.write_str(
                "the workflow keeps no engine's translation; set `machine` in `[workflow]`",
            ),
            Self::Behind { changed } => write!(
                f,
                "its source changed since it was translated; move it to `{changed}` first"
            ),
        }
    }
}

impl std::error::Error for Refusal {}
