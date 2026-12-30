//! A message the files and the store each changed, in `hybrid` truth: what
//! each side holds, and one of them chosen by a reviewer.
//!
//! A sync finds such a message and puts it in the store's conflict queue, with
//! both sides as they were. What is chosen is made of what was seen: the side
//! that is not chosen becomes the base of the merge
//! ([`Hybrid::choose`](reef_store::Hybrid::choose)), so that the next sync
//! writes the one that is, and a side that changed again since is in conflict
//! again.
//!
//! Choosing is no way around the workflow, as settling where a translation
//! stands is none ([`Flow::settle`]): a side is taken standing where it stands
//! there only by whoever might have moved it there.

use lunarlight_clock::{Clock as _, Timestamp};
use lunarlight_crypto::{Framing, Parts};
use lunarlight_problem::Problem;
use reef_checks::said;
use reef_model::{Fingerprint, Key, Locale, State};
use reef_store::merge::{Side, Sides};
use reef_store::{Choice, Conflict, Held, Hybrid, Queue, Queued, Settled, Unchosen};
use reef_workflow::{Choice as Given, Flow, Person, Sheet, Standing, kept_text};
use serde::Serialize;

use crate::api::{Text, surveyed, texts};
use crate::settle::{self, Conflicted, standing};
use crate::{Server, notes, problem, truth};

/// What one side of a conflict holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sided {
    /// Which: `base`, what the two last agreed on, `file` or `store`.
    pub side: &'static str,
    /// What a request to settle the conflict with it names: none for a base
    /// that holds no message, which nobody takes back.
    pub id: Option<String>,
    /// Its texts, each by its condition: none where the message is gone there,
    /// and choosing that takes it out of the other side too.
    pub texts: Option<Vec<Text>>,
    /// Where it stands, where that is recorded.
    pub state: Option<String>,
    /// Who made the last move, where a record says.
    pub by: Option<String>,
    /// What they are called, where that is another than their id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// When.
    pub at: Option<Timestamp>,
}

/// Each side, by the name the API gives it.
const SIDES: [(&str, Side); 3] = [
    ("base", Side::Base),
    ("file", Side::File),
    ("store", Side::Store),
];

/// A message in the queue.
pub(crate) struct Contest {
    queued: Queued,
    key: Key,
    sides: Sides,
    standings: Sides<Standing>,
}

/// The conflict queue of the project.
fn queue(server: &Server) -> Result<Queue<&crate::Store>, Problem> {
    let (kv, space) = truth::store(server)?;
    Ok(Queue::new(kv, space.clone()))
}

/// Each message of `locale` the files and the store both changed.
pub(crate) async fn all(server: &Server, locale: &Locale) -> Result<Vec<Contest>, Problem> {
    let queued = queue(server)?.all().await;
    let queued = queued.map_err(problem::failed)?.queued.into_iter();
    let queued = queued.filter(|one| one.sheet.locale == *locale);
    let contests = queued.filter_map(|queued| match &queued.conflict {
        Conflict::Message {
            key,
            sides,
            standings,
        } => Some(Contest {
            key: key.clone(),
            sides: sides.clone(),
            standings: (**standings).clone(),
            queued,
        }),
        Conflict::State(_) => None,
    });
    Ok(contests.collect())
}

impl Contest {
    /// Whether it is of the message `key` of the catalog at `path`.
    pub(crate) fn is_at(&self, path: &str, key: &str) -> bool {
        self.queued.sheet.path == path && self.key.as_str() == key
    }

    /// The conflict as the API lists it.
    pub(crate) fn listed(&self) -> Conflicted {
        let sides = SIDES.iter().map(|(name, side)| {
            let (held, stands) = (self.sides.get(*side), self.standings.get(*side));
            let texts = |held: &Held| texts(&said(&held.entry(self.key.clone())));
            Sided {
                side: name,
                id: self.offered(*side).then(|| self.id(name)),
                texts: held.map(texts),
                state: stands.map(|stands| stands.state.to_string()),
                by: stands.and_then(|stands| stands.by.as_ref().map(ToString::to_string)),
                name: None,
                at: stands.and_then(|stands| stands.at),
            }
        });
        Conflicted {
            path: self.queued.sheet.path.clone(),
            key: self.key.to_string(),
            what: self.queued.conflict.to_string(),
            choices: Vec::new(),
            sides: sides.collect(),
        }
    }

    /// Whether `side` may be chosen: either that changed, and the base where
    /// there was a message to take back.
    fn offered(&self, side: Side) -> bool {
        side != Side::Base || self.sides.base.is_some()
    }

    /// What names the side called `chosen` of this conflict, as long as each
    /// side holds what it does.
    fn id(&self, chosen: &str) -> String {
        let mut parts = Parts::new(Framing::LittleEndian, "reef/conflict/message/1");
        parts.push(chosen);
        for (name, each) in SIDES {
            let held = self.sides.get(each).map(Held::fingerprint);
            parts.push(name);
            parts.push(settle::said(held.as_ref()));
            if let Some(stands) = self.standings.get(each) {
                standing(&mut parts, stands);
            }
        }
        parts.digest().half_hex()
    }

    /// The fingerprint of its source, where the store has one.
    async fn source(&self, server: &Server) -> Result<Option<Fingerprint>, Problem> {
        let sheet = &self.queued.sheet;
        let project = surveyed(server, &sheet.locale).await?.project;
        let mut targets = project.targets.iter();
        let target = targets.find(|target| target.path == sheet.path);
        let source = target.and_then(|target| project.sources.get(target.source));
        let mut entries = source.into_iter().flat_map(|read| &read.catalog.entries);
        let entry = entries.find(|entry| entry.key == self.key);
        Ok(entry.map(Fingerprint::of))
    }

    /// What choosing `side` comes to for `person`, and the state the message
    /// then stands in. Its source's fingerprint is now `source`.
    ///
    /// # Errors
    ///
    /// The workflow does not let them.
    fn chosen(
        &self,
        server: &Server,
        person: &Person,
        (side, source): (Side, Option<Fingerprint>),
    ) -> Result<(Choice, State), Problem> {
        let locale = &self.queued.sheet.locale;
        let flow = Flow::of(&server.config, locale);
        let Some(held) = self.sides.get(side) else {
            return Ok((Choice::Side(side), State::new(State::MISSING)));
        };
        let text = kept_text(&held.entry(self.key.clone()));
        let now = server.clock.now();
        let Some(given) = self.standings.get(side) else {
            // Nobody is known to have looked at it. That is recorded, or the
            // sync would take its record for lost and give it the other
            // side's.
            let stands = Standing {
                state: flow.workflow().untracked.clone(),
                fingerprint: source,
                text,
                at: Some(now),
                ..Standing::missing()
            };
            let state = stands.state.clone();
            let whole = (Some(held.clone()), Some(stands));
            return Ok((Choice::Message(Box::new(whole)), state));
        };
        let kept = SIDES.iter();
        let kept = kept.filter_map(|(_, side)| self.standings.get(*side).cloned());
        let kept: Vec<Standing> = kept.collect();
        let given = Given::Given { kept: &kept, given };
        let actor = person.actor(locale);
        let of = (source.as_ref(), text.as_ref());
        let stands = flow.settle(&given, &actor, of, now);
        let stands = stands.map_err(|why| problem::unsettled(self.key.as_str(), &why))?;
        let state = stands.state.clone();
        let choice = if self.standings.get(side) == Some(&stands) {
            Choice::Side(side)
        } else {
            Choice::Message(Box::new((Some(held.clone()), Some(stands))))
        };
        Ok((choice, state))
    }
}

/// `contest` settled by `person` as the side `id` names, for the next sync to
/// write, and the state its message then stands in.
pub(crate) async fn settle(
    server: &Server,
    person: &Person,
    contest: &Contest,
    id: &str,
) -> Result<settle::Settled, Problem> {
    let key = contest.key.as_str();
    let mut sides = SIDES.iter();
    let side = sides.find(|(name, side)| contest.offered(*side) && contest.id(name) == id);
    let (_, side) = *side.ok_or_else(|| problem::resettled(key))?;
    let source = contest.source(server).await?;
    let (choice, state) = contest.chosen(server, person, (side, source))?;
    // Anything else that was chosen is written to the store at once.
    let waits = matches!(choice, Choice::Side(Side::File));
    let (kv, space) = truth::store(server)?;
    let hybrid = Hybrid::new(&server.config, &server.files, kv, space.clone());
    match hybrid.choose(&contest.queued, choice).await {
        Ok(Settled::Done | Settled::Gone) => {
            let sheet = &contest.queued.sheet;
            notes::did(server, person, (sheet, &contest.key), &state, false).await;
            Ok(settle::Settled {
                state: state.to_string(),
                waits,
            })
        }
        Ok(Settled::Moved(_)) | Err(Unchosen::Moved) => Err(problem::resettled(key)),
        Err(_) => Err(problem::unstored()),
    }
}

/// Takes the conflict of where `key` of `sheet` stands out of the queue, once
/// it is settled in the files. One that stays there goes with the next sync.
///
/// # Errors
///
/// This server has no store.
pub(crate) async fn left(server: &Server, sheet: &Sheet, key: &Key) -> Result<(), Problem> {
    let queue = queue(server)?;
    let queued = queue.of(sheet).await.unwrap_or_default().queued;
    for one in queued.iter().filter(|one| one.conflict.key() == key) {
        let _gone = queue.settle(one).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
