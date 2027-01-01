//! The store's messages as the files they would be exported to: what `store`
//! and `hybrid` truth are read and written through by whatever reads and
//! writes a project's files.
//!
//! A [`View`] has each catalog's file say what the store holds, and each state
//! sidecar say where that stands, in place of what the checkout has at their
//! paths ([`View::instead`]). The checkout says which catalogs there are and
//! gives each its format and its shape, and nothing of it is written.
//!
//! What a text stands at is said of that text alone:
//!
//! - a text nothing is recorded of has no record in the view, and is
//!   `untracked` to whoever reads it, whatever its file says;
//! - neither has one whose record is of another text, as an edit that was
//!   stopped halfway leaves it;
//! - a text the checkout has where the store has none is shown as one copied
//!   from its source, which is no translation.
//!
//! # The order an edit is written in
//!
//! [`View::write`] makes what a file and its sidecar were made to say into
//! edits of the store, each conditional on what the view was read from:
//!
//! 1. a record that does not say which text it is of, as an older Reef wrote it,
//!    is made to say that it is of the text there now;
//! 2. the messages;
//! 3. where they stand.
//!
//! It may stop between any two. A message without its record is then one whose
//! record is of another text, or that has none, so that it is `untracked`:
//! nothing that was approved of the text before it is said of it, and what
//! somebody wrote is not lost. The other way round, the text there now would
//! have lost its record to a text that is not there.
//!
//! Where the store refuses a write, as somebody else's came first, those made
//! before it are taken back, each only where it is still there, so that who
//! came second changed nothing. A text somebody approved in between stays.

use std::collections::BTreeMap;
use std::fmt;

use lunarlight_files::Files;
use lunarlight_store::{Kv, RecordError};
use reef_config::{Authority, Config};
use reef_model::{Entry, Fingerprint, Key, Locale, Message};
use reef_workflow::{
    By, Change, Kept, Ledger as _, LedgerError, Sheet, Sidecar, SidecarError, Standing,
};

use crate::catalogs::{CatalogFile, Family, Wanted, catalogs, text};
use crate::export::export;
use crate::space::Space;
use crate::stand::is_of;
use crate::synced::Failure;
use crate::{Edit, Held, SheetError, Sheets, StoreLedger, Stored};

/// The store's messages and where they stand, as the files of a project.
#[derive(Clone)]
pub struct View<'c> {
    instead: BTreeMap<String, Option<Vec<u8>>>,
    paths: Vec<String>,
    /// The catalogs in the source language that it shows.
    sources: Vec<CatalogFile<'c>>,
    sheets: Vec<Viewed<'c>>,
    unfilled: Vec<String>,
    unread: Vec<(String, String)>,
}

/// A sheet of a translation, as the view shows it.
#[derive(Clone)]
struct Viewed<'c> {
    file: CatalogFile<'c>,
    /// The path of its state sidecar.
    sidecar: String,
    /// What the store holds, and its record of where that stands.
    stored: Stored,
    kept: Kept,
    /// Each message as its file reads it back, and what its sidecar says.
    shown: BTreeMap<Key, Message>,
    seen: Kept,
}

/// Which files it has alone: what a project's texts are is not for a log.
impl fmt::Debug for View<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let files: Vec<&String> = self.instead.keys().collect();
        let mut view = f.debug_struct("View");
        view.field("files", &files).finish_non_exhaustive()
    }
}

/// The store is out of reach, so that nothing it holds is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Away;

/// Why an edit was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmade {
    /// A message of the catalog at this path changed since the view was read.
    Stale(String),
    /// The store did not take it, or did not say that it did. What the store
    /// says next is what came of it.
    Failed,
}

/// Why one write was refused.
enum Refused {
    Stale,
    Failed,
}

impl Refused {
    /// Why nothing was written, where this stopped the write of `sheet`.
    fn of(self, sheet: &Sheet) -> Unmade {
        match self {
            Self::Stale => Unmade::Stale(sheet.path.clone()),
            Self::Failed => Unmade::Failed,
        }
    }
}

impl From<SheetError> for Refused {
    fn from(error: SheetError) -> Self {
        match error {
            SheetError::Stale(_) => Self::Stale,
            SheetError::Store(_) => Self::Failed,
        }
    }
}

impl From<LedgerError<RecordError>> for Refused {
    fn from(error: LedgerError<RecordError>) -> Self {
        match error {
            LedgerError::Stale(_) => Self::Stale,
            _ => Self::Failed,
        }
    }
}

impl From<reef_formats::Error> for Unmade {
    fn from(_: reef_formats::Error) -> Self {
        Self::Failed
    }
}

impl From<SidecarError> for Unmade {
    fn from(_: SidecarError) -> Self {
        Self::Failed
    }
}

/// One conditional write of a sheet, or of its record.
enum Step {
    Record(Vec<Change>),
    Messages(Vec<Edit>),
}

/// The settings `config` has for reading a [`View`]: the store's record is
/// believed over what a file says in every format, as the file is only how the
/// store is shown. `[state.authority]` says who is believed of the files
/// themselves.
#[must_use]
pub fn believed(config: &Config) -> Config {
    let mut config = config.clone();
    let formats = config.project.catalogs.iter().map(|files| files.format);
    let believed = formats.map(|format| (format, Authority::Sidecar));
    config.states.authority = believed.collect();
    config
}

impl<'c> View<'c> {
    /// What the store `kv` holds, in `space`, of the catalogs of the project
    /// `config` configures in its source language and in each of `locales`.
    /// The checkout is reached through `files`, and has the files at `paths`.
    ///
    /// A catalog the store holds nothing of is in no path of the view
    /// ([`unfilled`](Self::unfilled)), and neither is one that cannot be shown
    /// ([`unread`](Self::unread)).
    ///
    /// # Errors
    ///
    /// The store is out of reach.
    pub async fn read<F: Files, K: Kv>(
        config: &'c Config,
        (files, kv, space): (&F, &K, &Space),
        paths: &[String],
        locales: &[Locale],
    ) -> Result<Self, Away> {
        let reads = Reads {
            config,
            files,
            sheets: Sheets::new(kv, space.clone()),
            ledger: StoreLedger::new(kv, space.clone()),
            locales,
        };
        let mut view = Self {
            instead: BTreeMap::new(),
            paths: paths.to_vec(),
            sources: Vec::new(),
            sheets: Vec::new(),
            unfilled: Vec::new(),
            unread: Vec::new(),
        };
        for family in catalogs(config, paths) {
            let path = family.source.sheet.path.clone();
            match view.family(&reads, family).await {
                Ok(true) => continue,
                Ok(false) => view.unfilled.push(path.clone()),
                Err(failure) if failure.away => return Err(Away),
                Err(failure) => view.unread.push((path.clone(), failure.why)),
            }
            view.paths.retain(|one| *one != path);
        }
        Ok(view)
    }

    /// Adds a catalog and its translations to the view, and answers whether
    /// the store holds anything of it.
    async fn family<F: Files, K: Kv>(
        &mut self,
        reads: &Reads<'c, '_, F, K>,
        mut family: Family<'c>,
    ) -> Result<bool, Failure> {
        family.beside(reads.files).await?;
        let source = family.source;
        let messages = reads.sheets.read(&source.sheet).await?;
        if messages.messages.is_empty() {
            return Ok(false);
        }
        let there = text(reads.files, &source.sheet.path).await?;
        let holds = (&messages, &Kept::default());
        let there = there.unwrap_or_default();
        let original = export(reads.config, &source, &there, holds, &Stored::default())?;
        let mut shown = BTreeMap::from([(source.sheet.path.clone(), Some(original.clone()))]);
        let mut sidecars = BTreeMap::new();
        let mut viewed = Vec::new();
        let wanted = family.translations.into_iter();
        for file in wanted.filter(|file| reads.locales.contains(&file.sheet.locale)) {
            let sheet = &file.sheet;
            let stored = reads.sheets.read(sheet).await?;
            let record = reads.ledger.text(sheet).await?;
            let there = match shown.get(&sheet.path) {
                Some(there) => there.clone(),
                None => text(reads.files, &sheet.path).await?,
            };
            // A translation of a message the source has no more is shown to
            // nobody, and a document has no place for it.
            let mut held = stored.clone();
            let known = &messages.messages;
            held.messages.retain(|key, _| known.contains_key(key));
            let start = || (!held.messages.is_empty()).then(|| source.start(&original, &file));
            let there = there.or_else(start);
            let says = there.map(|there| holding(&file, &there, &held, &messages));
            let says = says.transpose()?;
            let entries = says.as_deref().map(|text| file.read(text));
            let entries = entries.transpose()?.unwrap_or_default();
            let (kept, seen, record) = recorded(&record, &entries, &stored);
            let sidecar = sheet.sidecar(&reads.config.states.dir)?;
            let sidecar = sidecar.as_str().to_owned();
            sidecars.insert(sidecar.clone(), Some(record));
            shown.insert(sheet.path.clone(), says);
            let entries = entries.into_iter();
            viewed.push(Viewed {
                shown: entries.map(|(key, entry)| (key, entry.message)).collect(),
                file,
                sidecar,
                stored,
                kept,
                seen,
            });
        }
        let shown = shown.into_iter().chain(sidecars);
        let shown = shown.map(|(path, text)| (path, text.map(String::into_bytes)));
        self.instead.extend(shown);
        self.sheets.extend(viewed);
        self.sources.push(source);
        Ok(true)
    }

    /// What each catalog of the view, and each of its state sidecars, holds in
    /// place of what the checkout has at its path: nothing where there is no
    /// file yet.
    #[must_use]
    pub const fn instead(&self) -> &BTreeMap<String, Option<Vec<u8>>> {
        &self.instead
    }

    /// The paths of the project's files, without the catalogs the view does
    /// not show.
    #[must_use]
    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    /// The path of each catalog in the source language that the store holds no
    /// message of.
    #[must_use]
    pub fn unfilled(&self) -> &[String] {
        &self.unfilled
    }

    /// The path of each catalog in the source language that cannot be shown,
    /// with why: what the store holds of it does not read, or its file in the
    /// checkout does not, or cannot take what the store holds.
    #[must_use]
    pub fn unread(&self) -> &[(String, String)] {
        &self.unread
    }

    /// Whether the store holds no message of any catalog, where the project
    /// has one: nobody put any in it yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instead.is_empty() && self.unread.is_empty() && !self.unfilled.is_empty()
    }

    /// Makes the store `kv`, in `space`, hold what `written` says, each file or
    /// sidecar of the view by its path as it is to be, where the store still
    /// holds what the view was read from; in the order this module says.
    ///
    /// # Errors
    ///
    /// [`Unmade`]: a message changed since, or the store failed. What was
    /// written is taken back where it is still there.
    pub async fn write<K: Kv>(
        &self,
        (kv, space): (&K, &Space),
        written: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), Unmade> {
        let (mut first, mut texts, mut moves) = (Vec::new(), Vec::new(), Vec::new());
        for viewed in &self.sheets {
            // A text is never written without its record.
            let Some(record) = written.get(&viewed.sidecar) else {
                continue;
            };
            let edited = viewed.edited(written.get(&viewed.file.sheet.path), record)?;
            let sheet = &viewed.file.sheet;
            first.push((sheet, edited.named));
            texts.push((sheet, Step::Messages(edited.messages)));
            moves.push((sheet, Step::Record(edited.moves)));
        }
        let writes = Writes {
            sheets: Sheets::new(kv, space.clone()),
            ledger: StoreLedger::new(kv, space.clone()),
        };
        // What a record says of its text is true whatever comes next, and is
        // not taken back.
        for (sheet, named) in first {
            let wrote = writes.make(sheet, &Step::Record(named)).await;
            wrote.map_err(|refused| refused.of(sheet))?;
        }
        let mut made: Vec<(&Sheet, Step)> = Vec::new();
        for (sheet, step) in texts.into_iter().chain(moves) {
            if let Err(refused) = writes.make(sheet, &step).await {
                for (sheet, step) in made.iter().rev() {
                    writes.take_back(sheet, step).await;
                }
                return Err(refused.of(sheet));
            }
            made.push((sheet, step));
        }
        Ok(())
    }

    /// Adds to the store `kv`, in `space`, each message of the source language
    /// that `after` has and the view does not show, `after` being what the
    /// view's file at `path` is to hold. No message that is there is touched.
    ///
    /// It is for `hybrid` truth, where a sync writes what was added into the
    /// files. In `store` truth [`import`](crate::import()) takes a message of
    /// the source language that its file does not have out of the store.
    ///
    /// # Errors
    ///
    /// [`Unmade`]: the view shows no such catalog, the store has a message of
    /// that key since, or it failed. Then nothing is written.
    pub async fn add<K: Kv>(
        &self,
        (kv, space): (&K, &Space),
        path: &str,
        after: &[u8],
    ) -> Result<(), Unmade> {
        let mut sources = self.sources.iter();
        let file = sources.find(|file| file.sheet.path == path);
        let file = file.ok_or_else(|| Unmade::Stale(path.to_owned()))?;
        let shown = self.instead.get(path).and_then(Option::as_deref);
        let read = |text: &[u8]| file.read(&String::from_utf8_lossy(text));
        let (before, after) = (read(shown.unwrap_or_default())?, read(after)?);
        let new = after
            .into_iter()
            .filter(|(key, _)| !before.contains_key(key));
        let edits = new.map(|(key, entry)| Edit {
            key,
            was: None,
            now: Some(Held::of(&entry)),
        });
        let edits: Vec<Edit> = edits.collect();
        let sheets = Sheets::new(kv, space.clone());
        let wrote = sheets.write(&file.sheet, &edits).await;
        wrote.map_err(|error| Refused::from(error).of(&file.sheet))
    }
}

/// What a view is read through.
struct Reads<'c, 'p, F, K> {
    config: &'c Config,
    files: &'p F,
    sheets: Sheets<&'p K>,
    ledger: StoreLedger<&'p K>,
    locales: &'p [Locale],
}

/// The text `there` of `file`, with each message made what is `held`, and
/// what it has besides left there.
fn holding(
    file: &CatalogFile<'_>,
    there: &str,
    held: &Stored,
    source: &Stored,
) -> Result<String, reef_formats::Error> {
    let entries = file.read(there)?;
    let wanted = held.messages.iter().filter_map(|(key, held)| {
        let there = entries.get(key);
        if there.is_some_and(|entry| entry.message == held.message) {
            return None;
        }
        let entry = Entry {
            message: held.message.clone(),
            ..there.cloned().unwrap_or_else(|| held.entry(key.clone()))
        };
        Some(Wanted {
            key: key.clone(),
            entry: Some(entry),
        })
    });
    let wanted: Vec<Wanted> = wanted.collect();
    file.write(there, &wanted, source)
}

/// The store's `record` of a sheet; what of it is said of the texts its file
/// has, `entries`; and that as a sidecar's text. One that does not read is
/// handed on as it is, for whoever reads the sidecar to say so.
fn recorded(record: &str, entries: &BTreeMap<Key, Entry>, stored: &Stored) -> (Kept, Kept, String) {
    let Ok(sidecar) = Sidecar::parse(record) else {
        return (Kept::default(), Kept::default(), record.to_owned());
    };
    let kept = sidecar.kept();
    let (there, copied): (Vec<_>, Vec<_>) = entries
        .iter()
        .partition(|(key, _)| stored.messages.contains_key(*key));
    let copied = copied.into_iter().map(|(key, entry)| {
        let copy = Standing::copied(Fingerprint::of(entry));
        (key, Some(copy))
    });
    let others = there.into_iter().filter(|(key, entry)| {
        let stands = kept.standings.get(*key);
        stands.is_some() && !is_of(stands, &Held::of(entry))
    });
    let changes = copied.chain(others.map(|(key, _)| (key, None)));
    let changes = changes.map(|(key, now)| Change {
        key: key.clone(),
        was: kept.of(key).to_vec(),
        now,
    });
    let changes: Vec<Change> = changes.collect();
    let mut seen = kept.clone();
    seen.apply(&changes);
    let says = sidecar.write(&changes);
    (kept, seen, says)
}

/// The writes an edit of one sheet comes to.
struct Edited {
    /// The records of older texts that are to say so.
    named: Vec<Change>,
    messages: Vec<Edit>,
    moves: Vec<Change>,
}

impl Viewed<'_> {
    /// What makes the store hold what the file's `text`, where it was
    /// written, and its sidecar's, `record`, say.
    fn edited(&self, text: Option<&Vec<u8>>, record: &[u8]) -> Result<Edited, Unmade> {
        let record = String::from_utf8_lossy(record);
        let now = Sidecar::parse(&record)?.kept().standings;
        let copied = |key: &Key| now.get(key).is_some_and(Standing::is_copy);
        let entries = text.map(|text| self.file.read(&String::from_utf8_lossy(text)));
        let entries = entries.transpose()?.unwrap_or_default().into_iter();
        let rewritten = entries.filter(|(key, entry)| {
            // What a file starts from is its source's, and nobody's text.
            !copied(key) && self.shown.get(key) != Some(&entry.message)
        });
        let messages: Vec<Edit> = rewritten
            .map(|(key, entry)| {
                let was = self.stored.messages.get(&key).cloned();
                // What the store is told translators of a message is not an
                // edit's to change.
                let description = was.as_ref().and_then(|was| was.description.clone());
                let now = Some(Held {
                    message: entry.message,
                    description,
                });
                Edit { key, was, now }
            })
            .collect();
        let named = messages.iter().filter_map(|edit| {
            let stands = self.kept.standings.get(&edit.key)?;
            let text = edit.was.as_ref();
            let text = text.map(|was| Fingerprint::of_message(&was.message));
            stands.text.is_none().then(|| Change {
                key: edit.key.clone(),
                was: vec![stands.clone()],
                now: Some(Standing {
                    // As it is told of any text its record did not know.
                    author: Some(By::Unknown),
                    text,
                    ..stands.clone()
                }),
            })
        });
        let named: Vec<Change> = named.collect();
        let mut kept = self.kept.clone();
        kept.apply(&named);
        let others = now.iter().filter(|(key, stands)| {
            !stands.is_copy() && self.seen.standings.get(key) != Some(stands)
        });
        let moves = others.map(|(key, stands)| Change {
            key: key.clone(),
            was: kept.of(key).to_vec(),
            now: Some(stands.clone()),
        });
        let moves = moves.collect();
        Ok(Edited {
            named,
            messages,
            moves,
        })
    }
}

/// What an edit is written through.
struct Writes<'p, K> {
    sheets: Sheets<&'p K>,
    ledger: StoreLedger<&'p K>,
}

impl<K: Kv> Writes<'_, K> {
    async fn make(&self, sheet: &Sheet, step: &Step) -> Result<(), Refused> {
        match step {
            Step::Record(changes) => Ok(self.ledger.write(sheet, changes).await?),
            Step::Messages(edits) => Ok(self.sheets.write(sheet, edits).await?),
        }
    }

    /// Takes back what `step` made of `sheet`, each of it only where it is
    /// still there. What cannot be taken back is as the next read says.
    async fn take_back(&self, sheet: &Sheet, step: &Step) {
        match step {
            Step::Record(changes) => {
                for change in changes {
                    let back = Change {
                        key: change.key.clone(),
                        was: change.now.iter().cloned().collect(),
                        now: change.was.first().cloned(),
                    };
                    let _left = self.ledger.write(sheet, &[back]).await;
                }
            }
            Step::Messages(edits) => {
                let kept = self.ledger.read(sheet).await.unwrap_or_default();
                // Somebody moved the new text on, and saw it.
                let stays = |edit: &&Edit| {
                    let said = edit.now.as_ref();
                    let said = said.map(|held| Fingerprint::of_message(&held.message));
                    let stands = kept.standings.get(&edit.key);
                    stands.is_some_and(|stands| stands.text == said)
                };
                for edit in edits.iter().filter(|edit| !stays(edit)) {
                    let back = Edit {
                        key: edit.key.clone(),
                        was: edit.now.clone(),
                        now: edit.was.clone(),
                    };
                    let _left = self.sheets.write(sheet, &[back]).await;
                }
            }
        }
    }
}
