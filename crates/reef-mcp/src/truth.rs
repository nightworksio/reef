//! The project a call reads and writes, wherever its truth is: the one seam
//! every tool goes through.
//!
//! - In `files` truth, the one `reef mcp` works in, it is the files of the
//!   checkout.
//! - Served beside the editor in `store` or `hybrid` truth, it is the store,
//!   shown as the files its messages would be exported to
//!   ([`reef_store::View`]), as the editor reads and writes it. The code, the
//!   glossary, the style guides and the memory are the checkout's in each.
//!
//! In `hybrid` truth a message the files and the store each changed waits in
//! the conflict queue. Nothing is asked of an engine for it until somebody
//! chose.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use lunarlight_store::DynKv;
use reef_checks::{Note, Unsourced};
use reef_config::Truth;
use reef_engines::project::{
    self, Asked, Instead, Project, Survey, Uncommitted, Written, commit, survey_over,
};
use reef_model::{Key, Locale};
use reef_store::{Conflict, Queue, Space, Unmade, View, believed};
use serde_json::json;

use crate::Reef;
use crate::answer::{Answer, short};
use crate::reef::{Port, unread};

/// The store of a project whose truth is in one, as a host hands it over.
pub type Store = Arc<dyn DynKv + Send>;

/// The project as one call reads it.
pub(crate) struct Reading<'r> {
    /// The paths of its files.
    pub(crate) paths: Vec<String>,
    /// What its catalogs and sidecars hold in place of what the checkout has.
    pub(crate) instead: Instead,
    /// The messages that wait for somebody to choose, by the path of their
    /// catalog and their key.
    pub(crate) apart: BTreeSet<(String, Key)>,
    /// The same, and whatever else waits, each with what is in conflict.
    pub(crate) waiting: Vec<Note>,
    /// The catalogs the store does not show, with why.
    pub(crate) unshown: Vec<Note>,
    /// What has no source in the checkout itself.
    unsourced: Option<Unsourced>,
    /// The store, where that is what is read.
    view: Option<(View<'r>, &'r (Store, Space))>,
}

impl Reef {
    /// The same project, whose truth is what `kv` holds of it in `space`, as
    /// `store` and `hybrid` truth have it.
    #[must_use]
    pub fn over(mut self, kv: Store, space: Space) -> Self {
        self.config = believed(&self.config);
        self.stored = Some((kv, space));
        self
    }

    /// The project as it is now, in the source language and `locales`: every
    /// language where that names none, and no translation without it.
    pub(crate) async fn reading(&self, locales: Option<&[Locale]>) -> Result<Reading<'_>, Answer> {
        let paths = (self.listing)();
        let Some(stored) = &self.stored else {
            return Ok(Reading {
                paths,
                instead: Instead::new(),
                apart: BTreeSet::new(),
                waiting: Vec::new(),
                unshown: Vec::new(),
                unsourced: None,
                view: None,
            });
        };
        let (kv, space) = stored;
        let locales = match locales {
            Some([]) => &self.config.project.locales,
            Some(named) => named,
            None => &[],
        };
        let from = (&self.files, kv, space);
        let view = View::read(&self.config, from, &paths, locales).await;
        let view = view.map_err(|_| away())?;
        let both = self.config.truth == Truth::Hybrid;
        let fill = if both { "reef sync" } else { "reef import" };
        if view.is_empty() {
            return Err(Answer::refused(
                "unfilled",
                "The store holds no text of the project yet, so there is nothing to work on. Tell \
                 the person whose project it is: `run` puts them there.",
                json!({ "run": fill }),
            ));
        }
        let note = |path: &String, what: String| Note {
            path: path.clone(),
            what,
        };
        let unfilled = view.unfilled().iter().map(|path| {
            let what = format!("the store holds no message of it; `{fill}` puts them there");
            note(path, what)
        });
        let unread = view.unread().iter();
        let unread =
            unread.map(|(path, why)| note(path, format!("the store does not show it: {why}")));
        let unshown = unfilled.chain(unread).collect();
        let queued = if both {
            let queued = Queue::new(kv, space.clone()).all().await;
            queued.map_err(|_| away())?.queued
        } else {
            Vec::new()
        };
        let apart = queued.iter().filter_map(|one| match &one.conflict {
            Conflict::Message { key, .. } => Some((one.sheet.path.clone(), key.clone())),
            Conflict::State(_) => None,
        });
        let waiting = queued.iter();
        let waiting = waiting.map(|one| note(&one.sheet.path, one.conflict.to_string()));
        Ok(Reading {
            apart: apart.collect(),
            waiting: waiting.collect(),
            unshown,
            unsourced: Some(Unsourced::of(&self.config, &paths)),
            paths: view.paths().to_vec(),
            instead: view.instead().clone(),
            view: Some((view, stored)),
        })
    }

    /// The project `reading` read.
    pub(crate) fn project<'p>(&'p self, reading: &'p Reading<'_>) -> Project<'p, Port> {
        Project {
            config: &self.config,
            files: &self.files,
            paths: &reading.paths,
            code: None,
        }
    }

    /// The texts of `reading`, with its translations into `locales`, or in the
    /// source language alone where that is none. What the store does not show
    /// was passed over, and what waits for somebody is in conflict.
    pub(crate) async fn read(
        &self,
        reading: &Reading<'_>,
        locales: Option<Vec<Locale>>,
    ) -> Result<Survey, Answer> {
        let (project, instead) = (self.project(reading), &reading.instead);
        let read = match locales {
            Some(locales) => {
                let asked = Asked {
                    locales,
                    ..Asked::default()
                };
                survey_over(&project, instead, &asked, &self.clock).await
            }
            None => project::sources(&project, instead, &self.clock).await,
        };
        let mut survey = read.map_err(|why| unread(&why))?;
        let read = &mut survey.project;
        read.passed.extend_from_slice(&reading.unshown);
        read.conflicts.extend_from_slice(&reading.waiting);
        if let Some(unsourced) = &reading.unsourced {
            // A translation of a catalog the store does not show has a source.
            let files = &mut read.unsourced.files;
            files.retain(|path, _| unsourced.files.contains_key(path));
            read.unsourced.catalogs.clone_from(&unsourced.catalogs);
        }
        Ok(survey)
    }

    /// Writes `written`, which was made of `reading`, all of it or none, each
    /// only where it is still what was read: into the files, or into the store.
    /// Whoever calls it holds [`writing`](Self::writing).
    ///
    /// The memory is a file of the checkout in every truth. Beside a store it is
    /// written last: what it learned is left out where it cannot be written, and
    /// what the store took stands.
    pub(crate) async fn write(
        &self,
        reading: &Reading<'_>,
        written: Vec<Written>,
    ) -> Result<(), Answer> {
        let Some((view, (kv, space))) = &reading.view else {
            return commit(&self.files, &written).await.map_err(uncommitted);
        };
        let (held, others): (Vec<Written>, Vec<Written>) = written
            .into_iter()
            .partition(|file| reading.instead.contains_key(&file.path));
        let held = held.into_iter().map(|file| (file.path, file.after));
        let held: BTreeMap<String, Vec<u8>> = held.collect();
        view.write((kv, space), &held).await.map_err(unmade)?;
        let _learned = commit(&self.files, &others).await;
        Ok(())
    }

    /// Writes `file`, a catalog in the source language with a key added to it,
    /// as [`write`](Self::write) writes: into the store that key alone.
    pub(crate) async fn insert(&self, reading: &Reading<'_>, file: &Written) -> Result<(), Answer> {
        match &reading.view {
            None => self.write(reading, vec![file.clone()]).await,
            Some((view, (kv, space))) => {
                let added = view.add((kv, space), &file.path, &file.after);
                added.await.map_err(unmade)
            }
        }
    }
}

/// That the store is out of reach.
fn away() -> Answer {
    Answer::refused(
        "store",
        "The store the texts are kept in did not answer, so what was asked is not known to be \
         done. Look at the key with `show`, and call the tool again.",
        json!({}),
    )
}

/// That what is at `path` changed since it was read.
fn changed(path: &str) -> Answer {
    Answer::refused(
        "changed",
        "What it goes in changed since it was read, so nothing was written. Call the tool again.",
        json!({ "path": short(path) }),
    )
}

fn uncommitted(why: Uncommitted) -> Answer {
    match why {
        Uncommitted::Changed(path) => changed(&path),
        Uncommitted::Unwritten { path, .. } => Answer::refused(
            "unwritten",
            "A file could not be written, so nothing was. Tell the person whose project it \
             is: its directory may be read-only.",
            json!({ "path": path }),
        ),
    }
}

fn unmade(why: Unmade) -> Answer {
    match why {
        Unmade::Stale(path) => changed(&path),
        Unmade::Failed => away(),
    }
}

#[cfg(test)]
mod tests;
