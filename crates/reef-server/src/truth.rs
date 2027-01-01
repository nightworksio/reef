//! The project a request reads and edits, wherever its truth is: the one
//! seam every handler goes through.
//!
//! - In `files` truth it is the checkout: its catalogs, and the state sidecars
//!   beside them.
//! - In `store` and `hybrid` truth it is the store, shown as the files its
//!   messages would be exported to ([`reef_store::View`]). The catalogs of the
//!   checkout say which there are and in what format, and no edit writes them.
//!   The glossary, the style guides and the memory are the checkout's in every
//!   truth.
//!
//! In `hybrid` truth a message the files and the store each changed waits in
//! the conflict queue. Until somebody chooses, nothing of it is written here.

use std::collections::BTreeMap;
use std::sync::Arc;

use lunarlight_files::DynFiles;
use lunarlight_problem::Problem;
use reef_config::{Config, Layer};
use reef_context::Code;
use reef_engines::project::{
    self, Asked, Edit, Edited, Edits, Instead, Plan, Project, Refused, Survey, Uncommitted, Written,
};
use reef_model::{Key, Locale};
use reef_store::{Conflict, Mode, Queue, Space, Unmade, View, believed};
use reef_workflow::{Ahead, By, Person};

use crate::api::Noted;
use crate::server::Store;
use crate::{Checkout as _, Server, Unlisted, problem};

/// What the project is read by: its settings, as its truth has them read.
pub(crate) fn settings(server: &Server, config: Config) -> Config {
    match Mode::of(server.config.truth) {
        Mode::Files => config,
        Mode::Store | Mode::Hybrid => believed(&config),
    }
}

/// The store of a project whose truth is in one.
pub(crate) fn store(server: &Server) -> Result<&(Store, Space), Problem> {
    server.store.as_ref().ok_or_else(problem::untruthful)
}

/// The project, read once: what a handler shows, or makes an edit of.
pub(crate) struct Reading<'r> {
    server: &'r Server,
    config: &'r Config,
    /// The paths of its files.
    paths: Vec<String>,
    /// What its catalogs and sidecars hold in place of what the checkout has.
    instead: Instead,
    /// The store, where that is what is read.
    view: Option<(View<'r>, &'r (Store, Space))>,
    /// Each message in conflict between the files and the store, by the path
    /// of its catalog and its key, with what is in conflict.
    apart: BTreeMap<(String, Key), String>,
    /// What waits for somebody to choose, in the order it is listed.
    waiting: Vec<Noted>,
    /// The catalogs the store does not show, with why.
    unshown: Vec<Noted>,
}

/// Why an edit was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unwritten {
    /// What is at this path changed since it was read.
    Changed(String),
    /// The file at this path could not be written, and so none was.
    File(String),
    /// The store failed.
    Store,
}

impl From<Uncommitted> for Unwritten {
    fn from(uncommitted: Uncommitted) -> Self {
        match uncommitted {
            Uncommitted::Changed(path) => Self::Changed(path),
            Uncommitted::Unwritten { path, .. } => Self::File(path),
        }
    }
}

impl From<Unmade> for Unwritten {
    fn from(unmade: Unmade) -> Self {
        match unmade {
            Unmade::Stale(path) => Self::Changed(path),
            Unmade::Failed => Self::Store,
        }
    }
}

impl<'r> Reading<'r> {
    /// The files of the checkout, whatever the truth.
    ///
    /// # Errors
    ///
    /// They could not be listed.
    pub(crate) async fn files(server: &'r Server, config: &'r Config) -> Result<Self, Problem> {
        let paths = server.checkout.paths().await;
        Ok(Self {
            server,
            config,
            paths: paths.map_err(|Unlisted| problem::unlisted_files())?,
            instead: Instead::new(),
            view: None,
            apart: BTreeMap::new(),
            waiting: Vec::new(),
            unshown: Vec::new(),
        })
    }

    /// The project in the source language and `locale`, by `config`, which
    /// [`settings`] answered.
    ///
    /// # Errors
    ///
    /// The files could not be listed; or the store is not there, did not
    /// answer, or holds no message yet.
    pub(crate) async fn read(
        server: &'r Server,
        config: &'r Config,
        locale: &Locale,
    ) -> Result<Self, Problem> {
        let mode = Mode::of(server.config.truth);
        let mut reading = Self::files(server, config).await?;
        if mode == Mode::Files {
            let read = project::read_by(config, &reading.paths, &[locale]);
            reading.instead = server.checkout.together(&read).await;
            return Ok(reading);
        }
        let store = store(server)?;
        let (kv, space) = store;
        // The checkout's own, which the store's catalogs are then shown in the
        // place of.
        let read = project::read_by(config, &reading.paths, &[locale]);
        reading.instead = server.checkout.together(&read).await;
        let files = Ahead::new(&server.files, &reading.instead);
        let from = (&files, kv, space);
        let locales = std::slice::from_ref(locale);
        let view = View::read(config, from, &reading.paths, locales).await;
        let view = view.map_err(problem::failed)?;
        let fill = match mode {
            Mode::Hybrid => "reef sync",
            Mode::Files | Mode::Store => "reef import",
        };
        let worker = server.config.layer == Layer::Serverless;
        if view.is_empty() {
            return Err(if worker {
                problem::unsynced(server.config.store.syncs_every())
            } else {
                problem::unfilled(fill)
            });
        }
        let filled = if worker {
            "Reef puts them there by itself, as it next reads the files".to_owned()
        } else {
            format!("`{fill}` puts them there")
        };
        let unfilled = view.unfilled().iter().map(|path| Noted {
            path: path.clone(),
            what: format!("the store holds no message of it; {filled}"),
        });
        let unread = view.unread().iter().map(|(path, why)| Noted {
            path: path.clone(),
            what: format!("the store does not show it: {why}"),
        });
        reading.unshown = unfilled.chain(unread).collect();
        reading.paths = view.paths().to_vec();
        reading.instead.extend(view.instead().clone());
        reading.view = Some((view, store));
        if mode == Mode::Hybrid {
            let queued = Queue::new(kv, space.clone()).all().await;
            let queued = queued.map_err(problem::failed)?.queued;
            for one in queued.iter().filter(|one| one.sheet.locale == *locale) {
                let (path, what) = (one.sheet.path.clone(), one.conflict.to_string());
                if let Conflict::Message { key, .. } = &one.conflict {
                    let at = (path.clone(), key.clone());
                    reading.apart.insert(at, what.clone());
                }
                reading.waiting.push(Noted { path, what });
            }
        }
        Ok(reading)
    }

    /// Whether the files and the store each changed the message `key` of the
    /// catalog at `path`, and nobody chose yet.
    pub(crate) fn apart(&self, path: &str, key: &Key) -> bool {
        self.apart.contains_key(&(path.to_owned(), key.clone()))
    }

    /// What waits for somebody to choose, of what the queue holds.
    pub(crate) fn waiting(&self) -> &[Noted] {
        &self.waiting
    }

    /// The catalogs the store does not show, each with why.
    pub(crate) fn unshown(&self) -> &[Noted] {
        &self.unshown
    }

    fn project(&self) -> Project<'_, Arc<dyn DynFiles + Send>> {
        Project {
            config: self.config,
            files: &self.server.files,
            paths: &self.paths,
            code: None,
        }
    }

    /// The project in `locale`, with where each translation stands.
    pub(crate) async fn survey(&self, locale: &Locale) -> Result<Survey, Problem> {
        let asked = Asked {
            locales: vec![locale.clone()],
            ..Asked::default()
        };
        let clock = &self.server.clock;
        let survey = project::survey_over(&self.project(), &self.instead, &asked, clock).await;
        survey.map_err(|why| problem::unread(&why))
    }

    /// What a run that is `asked` for is to ask, with where the code uses each
    /// key.
    pub(crate) async fn plan(&self, asked: &Asked) -> Result<Plan, Problem> {
        let server = self.server;
        let code = server.code.as_ref();
        let project = Project {
            code: code.map(|code| code.as_ref() as &(dyn Code + Sync)),
            ..self.project()
        };
        let (redactor, clock) = (&server.redactor, &server.clock);
        let plan = project::plan_over(&project, &self.instead, asked, redactor, clock).await;
        plan.map_err(|why| problem::unread(&why))
    }

    /// What `edits` by `person` come to, with nothing written: one of a
    /// message in conflict is refused until somebody chooses.
    pub(crate) async fn edit(&self, person: &Person, edits: &[Edit]) -> Result<Edits, Problem> {
        let held = |edit: &Edit| {
            let at = (edit.path.clone(), edit.key.clone());
            let what = self.apart.get(&at)?;
            Some(Edited::Refused(Refused::Unkept(format!(
                "{what}; settle it in the conflict queue first"
            ))))
        };
        let free = edits.iter().filter(|edit| held(edit).is_none());
        let free: Vec<Edit> = free.cloned().collect();
        let (project, clock) = (self.project(), &self.server.clock);
        let made = project::edit_over(&project, &self.instead, person, &free, clock).await;
        let made = made.map_err(|why| problem::unread(&why))?;
        let mut came = made.edits.into_iter();
        let edits = edits
            .iter()
            .filter_map(|edit| held(edit).or_else(|| came.next()));
        Ok(Edits {
            edits: edits.collect(),
            files: made.files,
        })
    }

    /// Writes what was made of this reading, `by` whoever edited it, all or none, each only where it
    /// is still what was read: into the files, or into the store.
    ///
    /// The memory is a file of the checkout in every truth. Beside a store it
    /// is written last: what it learned is left out where it cannot be
    /// written, and what the store took stands.
    pub(crate) async fn write(&self, written: Vec<Written>, by: &By) -> Result<(), Unwritten> {
        let checkout = &self.server.checkout;
        let Some((view, (kv, space))) = &self.view else {
            return Ok(checkout.commit(&written, by).await?);
        };
        let (held, others): (Vec<Written>, Vec<Written>) = written
            .into_iter()
            .partition(|file| view.instead().contains_key(&file.path));
        let held = held.into_iter().map(|file| (file.path, file.after));
        view.write((kv, space), &held.collect()).await?;
        let _learned = checkout.commit(&others, by).await;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
