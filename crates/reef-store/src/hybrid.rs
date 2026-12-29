//! `hybrid` truth: a project's files and its store, brought together.
//!
//! A sync takes one sheet after another, the source language's before its
//! translations. It reads the base, the file with its state sidecar, and the
//! store, merges the three ([`merge`](crate::merge)), and writes what came of it.
//!
//! # The order it writes in
//!
//! 1. the store's messages, each edit conditional on what was read;
//! 2. the store's record of where they stand, as conditionally;
//! 3. the catalog's file, where it is still what was read;
//! 4. its state sidecar;
//! 5. the base;
//! 6. the conflict queue.
//!
//! A sync may stop between any two of them, and the next one finishes it. The
//! base comes after both sides, so until all four are written the merge still
//! sees each change that was not carried over: a side that has it already
//! holds the same as the other, which is settled, and one that has not is
//! still as the base says. A message before its record leaves the text known
//! not to be the one the record is of, which approves nothing; and a catalog
//! before its sidecar leaves a file that says the state the store's record
//! says, which is taken for that move and not for another one. A conflict is
//! found again for as long as nobody chose, so the queue may come last.
//!
//! A file that is not there yet is the one exception: its sidecar comes
//! first. Where it starts as a copy of its source, as a document does, the
//! sidecar says which texts are copies, and without it they would be read as
//! translations.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_clock::Clock;
use lunarlight_files::{Below, Files, Kept as Written};
use lunarlight_shown::Shown;
use lunarlight_store::{Change as Made, Kv, RecordError, Records};
use reef_config::Config;
use reef_model::{Entry, Fingerprint, Key};
use reef_workflow::{Change, Kept, Ledger, Sheet, Sidecars, Standing};

use crate::catalogs::{CatalogFile, Family, Wanted, catalogs};
use crate::merge::{Holding, Side, Unit, alike, change, merge};
use crate::space::{Kind, Space};
use crate::stand::{Stand, Stands};
use crate::synced::{Failure, Synced, SyncedSheet, Unchosen};
use crate::{Choice, Conflict, Edit, Held, Queue, Queued, Settled, Sheets, StoreLedger, Stored};

/// The most bytes of a catalog that are read, as a run reads them.
const MOST: u64 = 64 << 20;

/// A project in `hybrid` truth: its files, and its records in a store.
///
/// The base says what the files held when they were last synced, so a project
/// is synced in the checkout of one branch, and what a sync writes there is
/// committed: in a checkout without it, the older texts are read as changes
/// made since. One sync at a time writes a checkout.
#[derive(Debug)]
pub struct Hybrid<'s, F, K> {
    config: &'s Config,
    files: &'s F,
    kv: &'s K,
    space: Space,
}

/// What a sheet's translations are of: its catalog in the source language.
struct Origin<'o> {
    file: &'o CatalogFile<'o>,
    /// What the file holds.
    text: String,
    /// What the files and the store agree on of it.
    messages: Stored,
}

/// What was read of one sheet.
#[derive(Default)]
struct Read {
    /// The file's text: nothing for one that is not there yet.
    text: Option<String>,
    /// The text its messages are written into: its own, or the one a new
    /// file starts from.
    start: String,
    /// Its messages, without those that only copy their source.
    entries: BTreeMap<Key, Entry>,
    /// What its sidecar holds.
    kept: Kept,
    /// The store's messages, and its record of where they stand.
    stored: Stored,
    ledger: Kept,
    base: Holding,
}

/// What the merge of one sheet comes to.
struct Agreed {
    /// The keys that are settled, on whichever side they are.
    keys: BTreeSet<Key>,
    /// What both sides are to hold of them.
    settled: Holding,
    conflicts: Vec<Conflict>,
}

impl Agreed {
    /// What the file and the store, as `read`, come to: a message in the
    /// source language stands nowhere, and one of a translation as `judge`
    /// finds it.
    fn of<C: Clock>(judge: &Stand<'_, C>, stands: bool, read: &Read) -> Self {
        let (standings, undecided) = if stands {
            judge.stands(&read.entries, &read.kept)
        } else {
            Stands::default()
        };
        let messages = read.entries.iter();
        let messages = messages.map(|(key, entry)| (key.clone(), Held::of(entry)));
        let messages = Stored {
            messages: messages.collect(),
        };
        let mut left: BTreeSet<Key> = undecided.keys().cloned().collect();
        let base = read.base.clone().without(&left);
        let file = Holding::new(messages, standings).without(&left);
        let store = judge.store.clone().without(&left);
        let merged = merge(&base, &file, &store);
        let mut conflicts = merged.conflicts;
        conflicts.extend(undecided.into_values().map(Conflict::State));
        conflicts.sort_by(|a, b| a.key().cmp(b.key()));
        left.extend(conflicts.iter().map(|one| one.key().clone()));
        let sides = [&base, &file, &store].into_iter();
        let keys = sides.flat_map(|side| side.messages.messages.keys().cloned());
        Self {
            keys: keys.filter(|key| !left.contains(key)).collect(),
            settled: merged.settled,
            conflicts,
        }
    }

    /// Leaves `key` as it is on both sides.
    fn leave(&mut self, key: &Key) {
        self.keys.remove(key);
        self.settled.set(key, (None, None));
    }
}

/// What a sync is to write of one sheet.
struct Planned {
    read: Read,
    /// What the store is to hold, and its record.
    edits: Vec<Edit>,
    moves: Vec<Change>,
    /// The file's text, where it changes, and its sidecar.
    text: Option<String>,
    sidecar: Vec<Change>,
    base: Holding,
    /// What both sides hold then.
    settled: Stored,
    said: SyncedSheet,
}

impl Planned {
    /// What makes the store, its record and the sidecar of `sheet` hold what
    /// was `agreed`, from what was `read`, the file being written those
    /// `asked` of it.
    fn of(sheet: &Sheet, read: &Read, agreed: &Agreed, asked: &BTreeSet<Key>) -> Self {
        let mut planned = Self {
            read: Read::default(),
            edits: Vec::new(),
            moves: Vec::new(),
            text: None,
            sidecar: Vec::new(),
            base: read.base.clone(),
            settled: Stored::default(),
            said: SyncedSheet::of(sheet),
        };
        for key in &agreed.keys {
            let (now, stands) = agreed.settled.of(key);
            let was = read.stored.messages.get(key);
            let edit = (was != now.as_ref()).then(|| Edit {
                key: key.clone(),
                was: was.cloned(),
                now: now.clone(),
            });
            let moved = change(key, &read.ledger, stands.as_ref());
            if edit.is_some() || moved.is_some() {
                planned.said.to_store.push(key.clone());
            }
            planned.edits.extend(edit);
            planned.moves.extend(moved);
            let recorded = change(key, &read.kept, stands.as_ref());
            if asked.contains(key) || recorded.is_some() {
                planned.said.to_file.push(key.clone());
            }
            planned.sidecar.extend(recorded);
            planned.base.set(key, (now, stands));
        }
        planned
    }
}

impl<'s, F: Files, K: Kv> Hybrid<'s, F, K> {
    /// The project `config` configures, whose files are reached through
    /// `files`, rooted at its root, and whose records are `space`'s in `kv`.
    pub const fn new(config: &'s Config, files: &'s F, kv: &'s K, space: Space) -> Self {
        Self {
            config,
            files,
            kv,
            space,
        }
    }

    /// Brings every catalog of the project together with the store at the
    /// time `clock` tells, and answers what came of each. The project's files
    /// are those at `paths`, from its root. Where `dry`, nothing is written,
    /// and what is answered is what would be.
    ///
    /// A sheet that cannot be read or written is said so, and the others go
    /// on, but for a store out of reach, which stops it.
    pub async fn sync(&self, paths: &[String], clock: &impl Clock, dry: bool) -> Synced {
        let mut synced = Synced::default();
        for family in catalogs(self.config, paths) {
            let reached = self.family(&family, clock, dry, &mut synced).await;
            if reached.is_none() {
                break;
            }
        }
        synced
    }

    /// Syncs a catalog and its translations: nothing where the store is out of
    /// reach.
    async fn family(
        &self,
        family: &Family<'_>,
        clock: &impl Clock,
        dry: bool,
        synced: &mut Synced,
    ) -> Option<()> {
        let source = &family.source;
        for locale in &family.placeless {
            let sheet = Sheet {
                path: source.sheet.path.clone(),
                locale: locale.clone(),
            };
            synced.fail(&sheet, "it has no place for this language beside it");
        }
        let made = self.sheet(source, None, clock, dry).await;
        let messages = match made {
            Ok((said, messages)) => {
                synced.sheets.push(said);
                messages
            }
            Err(failure) => {
                let why = format!("{}; its translations are not synced either", failure.why);
                synced.fail(&source.sheet, &why);
                return (!failure.away).then_some(());
            }
        };
        let text = self.text(&source.sheet.path).await;
        let origin = Origin {
            file: source,
            text: text.ok().flatten().unwrap_or_default(),
            messages,
        };
        for file in &family.translations {
            match self.sheet(file, Some(&origin), clock, dry).await {
                Ok((said, _)) => synced.sheets.push(said),
                Err(failure) => {
                    synced.fail(&file.sheet, &failure.why);
                    if failure.away {
                        return None;
                    }
                }
            }
        }
        Some(())
    }

    /// Syncs one sheet: what came of it, and the messages both sides hold.
    async fn sheet(
        &self,
        file: &CatalogFile<'_>,
        origin: Option<&Origin<'_>>,
        clock: &impl Clock,
        dry: bool,
    ) -> Result<(SyncedSheet, Stored), Failure> {
        let read = self.read(file, origin).await?;
        let planned = self.plan(file, origin, read, clock)?;
        if !dry {
            self.write(&file.sheet, &planned).await?;
        }
        Ok((planned.said, planned.settled))
    }

    async fn text(&self, path: &str) -> Result<Option<String>, Failure> {
        let path = Below::new(path)?;
        let bytes = self.files.read(&path, MOST).await?;
        Ok(bytes.map(String::from_utf8).transpose()?)
    }

    fn sidecars(&self) -> Sidecars<&'s F> {
        Sidecars::new(self.config.states.dir.clone(), self.files)
    }

    fn sheets(&self) -> Sheets<&'s K> {
        Sheets::new(self.kv, self.space.clone())
    }

    fn ledger(&self) -> StoreLedger<&'s K> {
        StoreLedger::new(self.kv, self.space.clone())
    }

    /// The conflict queue a sync puts what only someone can decide in.
    #[must_use]
    pub fn queue(&self) -> Queue<&'s K> {
        Queue::new(self.kv, self.space.clone())
    }

    async fn read(
        &self,
        file: &CatalogFile<'_>,
        origin: Option<&Origin<'_>>,
    ) -> Result<Read, Failure> {
        let sheet = &file.sheet;
        let text = self.text(&sheet.path).await?;
        let base = self.space.sheet(Kind::Base, sheet);
        let base: Option<Holding> = Records::new(self.kv).get(&base).await?;
        let base = base.unwrap_or_default();
        if text.is_none() && !base.messages.messages.is_empty() {
            return Err(Failure::of(
                "its file is gone, and that is not read as every message taken out: put it back, \
                 or take the language or the catalog out of reef.toml",
            ));
        }
        let stored = self.sheets().read(sheet).await?;
        // Where a message in the source language stands is nobody's to say.
        let (kept, ledger) = match origin {
            Some(_) => (
                self.sidecars().read(sheet).await?,
                self.ledger().read(sheet).await?,
            ),
            None => (Kept::default(), Kept::default()),
        };
        if let Some(key) = ledger.twice.keys().next() {
            let key = Shown(key.as_str());
            return Err(Failure::of(format_args!(
                "the store's record of it holds `{key}` more than once, which Reef never writes; \
                 leave the one it stands at"
            )));
        }
        let start = text.clone().unwrap_or_else(|| {
            origin.map_or_else(String::new, |origin| origin.file.start(&origin.text, file))
        });
        let mut entries = file.read(&start)?;
        // What a new file starts from is its source's, and translates nothing.
        entries.retain(|key, entry| {
            let copy = kept.standings.get(key).filter(|one| one.is_copy());
            let source = copy.and_then(|copy| copy.fingerprint.as_ref());
            text.is_some() && source != Some(&Fingerprint::of(entry))
        });
        Ok(Read {
            text,
            start,
            entries,
            kept,
            stored,
            ledger,
            base,
        })
    }

    /// What is to be written, so that both sides hold what the merge settles.
    fn plan(
        &self,
        file: &CatalogFile<'_>,
        origin: Option<&Origin<'_>>,
        read: Read,
        clock: &impl Clock,
    ) -> Result<Planned, Failure> {
        let nothing = Stored::default();
        let table = file.files.states.clone().or_else(|| file.format.states());
        let judge = Stand {
            config: self.config,
            file,
            table: table.as_ref(),
            source: origin.map_or(&nothing, |origin| &origin.messages),
            store: Holding::new(read.stored.clone(), read.ledger.standings.clone()),
            clock,
        };
        let mut agreed = Agreed::of(&judge, origin.is_some(), &read);
        if origin.is_some() {
            for key in &agreed.keys {
                if let Some(stands) = judge.unrecorded(key, &agreed.settled, &read.entries) {
                    let (held, _) = agreed.settled.of(key);
                    agreed.settled.set(key, (held, Some(stands)));
                }
            }
        }
        let there = (&read.entries, &read.kept);
        let wanted = agreed.keys.iter();
        let wanted = wanted.filter_map(|key| judge.wanted(key, &agreed.settled, there));
        let wanted: Vec<Wanted> = wanted.collect();
        let (text, unwritten) = judge.written(&read.start, &wanted);
        for (key, _) in &unwritten {
            agreed.leave(key);
        }
        let changed = text != read.start;
        let mut entries = file.read(&text)?;
        let asked: BTreeSet<Key> = wanted.into_iter().map(|one| one.key).collect();
        let back = entries.iter();
        let back = back.filter(|(key, _)| asked.contains(*key) && agreed.keys.contains(*key));
        let back: BTreeMap<Key, Entry> = back.map(|(k, e)| (k.clone(), e.clone())).collect();
        // Both sides hold a message as its file reads it back, and one without
        // a record stands as its file says.
        let (says, _) = if origin.is_some() {
            judge.stands(&back, &Kept::default())
        } else {
            Stands::default()
        };
        for (key, entry) in &back {
            let (_, kept) = agreed.settled.of(key);
            let stands = kept.or_else(|| says.get(key).cloned());
            agreed.settled.set(key, (Some(Held::of(entry)), stands));
        }

        let mut planned = Planned::of(&file.sheet, &read, &agreed, &asked);
        if read.text.is_none() && changed {
            // What else a new file holds is what it started from.
            entries.retain(|key, _| !agreed.settled.messages.messages.contains_key(key));
            let copies = entries.iter().map(|(key, entry)| Change {
                key: key.clone(),
                was: read.kept.of(key).to_vec(),
                now: Some(Standing::copied(Fingerprint::of(entry))),
            });
            planned.sidecar.extend(copies);
        }
        planned.text = changed.then_some(text);
        planned.settled = agreed.settled.messages;
        planned.said.conflicts = agreed.conflicts;
        planned.said.unwritten = unwritten;
        planned.read = read;
        Ok(planned)
    }

    /// Writes what is `planned`, in the order the module says.
    async fn write(&self, sheet: &Sheet, planned: &Planned) -> Result<(), Failure> {
        let read = &planned.read;
        if planned.text.is_some() {
            self.unchanged(sheet, read).await?;
        }
        if !planned.edits.is_empty() {
            self.sheets().write(sheet, &planned.edits).await?;
        }
        if !planned.moves.is_empty() {
            self.ledger().write(sheet, &planned.moves).await?;
        }
        let new = read.text.is_none();
        if new {
            self.sidecars().write(sheet, &planned.sidecar).await?;
        }
        if let Some(text) = &planned.text {
            self.unchanged(sheet, read).await?;
            let path = Below::new(&sheet.path)?;
            let contents = text.clone().into_bytes();
            let written = self.files.write(&path, contents, Written::SHARED);
            written.await?;
        }
        if !new && !planned.sidecar.is_empty() {
            self.sidecars().write(sheet, &planned.sidecar).await?;
        }
        if planned.base != read.base {
            let seen = &read.base;
            let step = |held: &mut Holding| {
                let same = held == seen;
                held.clone_from(&planned.base);
                same
            };
            if !self.rebase(sheet, step).await? {
                return Err(Failure::of("another sync came between; sync again"));
            }
        }
        let queue = self.queue();
        let queued = queue.of(sheet).await?.queued;
        for conflict in &planned.said.conflicts {
            let now = Queued {
                sheet: sheet.clone(),
                conflict: conflict.clone(),
            };
            if !queued.iter().any(|one| one.is_still(&now)) {
                queue.put(&now).await?;
            }
        }
        for settled in queued {
            let (key, said) = (settled.conflict.key(), &planned.said);
            if !said.conflicts.iter().any(|one| one.key() == key) {
                queue.settle(&settled).await?;
            }
        }
        Ok(())
    }

    /// That the file of `sheet` is still what was `read`.
    async fn unchanged(&self, sheet: &Sheet, read: &Read) -> Result<(), Failure> {
        if self.text(&sheet.path).await? == read.text {
            return Ok(());
        }
        Err(Failure::of(
            "it changed while it was synced, and is left as it is now; sync again",
        ))
    }

    /// Makes the base of `sheet` what `step` makes of it, where it answers
    /// that it knew what was there, and answers whether it did.
    async fn rebase(
        &self,
        sheet: &Sheet,
        mut step: impl FnMut(&mut Holding) -> bool,
    ) -> Result<bool, RecordError> {
        let mut knew = false;
        let change = |held: Option<Holding>| {
            let mut held = held.unwrap_or_default();
            knew = step(&mut held);
            if !knew {
                Made::Leave
            } else if held.messages.messages.is_empty() {
                Made::Remove
            } else {
                Made::Keep(held)
            }
        };
        let key = self.space.sheet(Kind::Base, sheet);
        Records::new(self.kv).update(&key, change).await?;
        Ok(knew)
    }

    /// Settles the message in conflict that was `seen` in the queue, as
    /// someone chose, and takes it out of the queue. The next sync writes what
    /// was chosen to whichever side has it not.
    ///
    /// The other side is made the base of the message, as it was seen, so that
    /// the side chosen is the one that changed it. A side that changed again
    /// since it was seen is in conflict again, and nothing of it is lost.
    /// Where neither side was chosen, the store is written first, and only
    /// where it is still what was seen. Whether the workflow lets them is the
    /// caller's question.
    ///
    /// # Errors
    ///
    /// The conflict is not of a message, it moved since it was seen, or the
    /// store failed.
    pub async fn choose(&self, seen: &Queued, choice: Choice) -> Result<Settled, Unchosen> {
        let Conflict::Message {
            key,
            sides,
            standings,
        } = &seen.conflict
        else {
            return Err(Unchosen::Mismatch);
        };
        let on = |side| (sides.get(side).cloned(), standings.get(side).cloned());
        let (base, file, store) = (on(Side::Base), on(Side::File), on(Side::Store));
        let sheet = &seen.sheet;
        let (from, to) = match choice {
            Choice::Side(Side::Store) => (base, file),
            Choice::Side(Side::File) => (base, store),
            other => {
                let now = match other {
                    Choice::Message(unit) => *unit,
                    Choice::Side(_) => base.clone(),
                };
                // Without a base, two sides that differ stay in conflict
                // until the store holds what was chosen.
                let none = (None, None);
                self.based(sheet, key, &base, &none).await?;
                self.keep(sheet, key, (store, now)).await?;
                (none, file)
            }
        };
        self.based(sheet, key, &from, &to).await?;
        Ok(self.queue().settle(seen).await?)
    }

    /// Makes the base of `key` hold `to`, where it holds `from`.
    async fn based(
        &self,
        sheet: &Sheet,
        key: &Key,
        from: &Unit,
        to: &Unit,
    ) -> Result<(), Unchosen> {
        let step = |held: &mut Holding| {
            let knew = held.of(key) == *from;
            held.set(key, to.clone());
            knew
        };
        if self.rebase(sheet, step).await? {
            Ok(())
        } else {
            Err(Unchosen::Moved)
        }
    }

    /// Makes the store hold `now` of `key`, where it holds what was `seen`.
    async fn keep(
        &self,
        sheet: &Sheet,
        key: &Key,
        (seen, now): (Unit, Unit),
    ) -> Result<(), Unchosen> {
        let ledger = self.ledger();
        let kept = ledger.read(sheet).await?;
        // A record the store lost was seen as the base's.
        let known = kept.standings.get(key);
        if known.is_some() && !alike(known, seen.1.as_ref()) {
            return Err(Unchosen::Moved);
        }
        let edit = Edit {
            key: key.clone(),
            was: seen.0,
            now: now.0,
        };
        self.sheets().write(sheet, &[edit]).await?;
        let moved = change(key, &kept, now.1.as_ref());
        Ok(ledger.write(sheet, moved.as_slice()).await?)
    }
}
