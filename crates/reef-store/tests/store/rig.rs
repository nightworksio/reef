//! A project in `hybrid` truth, in memory, whose store may be told to stop
//! answering after so many writes.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lunarlight_files::{Below, Files as _, Kept as Written};
use lunarlight_store::{Kv, Pair, Stamped, StoreError, Versionstamp};
use lunarlight_testkit::{FakeClock, FakeFiles, FakeKv, answered};
use reef_config::Config;
use reef_model::{Entry, Fingerprint, Key};
use reef_store::merge::Holding;
use reef_store::{
    Choice, Conflict, Edit, Gathered, Held, Hybrid, Kind, Queued, Settled, Sheets, Space,
    StoreLedger, Synced, Unchosen,
};
use reef_workflow::{Change, Ledger as _, Sheet, Sidecars, Standing};

use crate::{held, locale};

/// A store that is out of reach once it was written to so many times.
pub(crate) struct Stops {
    pub(crate) kv: Arc<FakeKv>,
    left: AtomicUsize,
}

impl Stops {
    /// Counts a write, or refuses it.
    fn write(&self) -> Result<(), StoreError> {
        let one_less = |left: usize| left.checked_sub(1);
        let counted = self
            .left
            .try_update(Ordering::Relaxed, Ordering::Relaxed, one_less);
        counted
            .map(|_| ())
            .map_err(|_| StoreError::refused("it was stopped"))
    }
}

impl Kv for Stops {
    async fn get(&self, key: &[String]) -> Result<Option<Stamped>, StoreError> {
        self.kv.get(key).await
    }

    async fn set_if(
        &self,
        key: &[String],
        value: Vec<u8>,
        expected: Option<Versionstamp>,
    ) -> Result<Option<Versionstamp>, StoreError> {
        self.write()?;
        self.kv.set_if(key, value, expected).await
    }

    async fn delete_if(&self, key: &[String], expected: Versionstamp) -> Result<bool, StoreError> {
        self.write()?;
        self.kv.delete_if(key, expected).await
    }

    async fn list(&self, prefix: &[String]) -> Result<Vec<Pair>, StoreError> {
        self.kv.list(prefix).await
    }
}

/// Everything a project's files and its store hold, by name.
type All = BTreeMap<String, Vec<u8>>;

pub(crate) struct Rig {
    pub(crate) config: Config,
    pub(crate) files: FakeFiles,
    pub(crate) kv: Stops,
    clock: FakeClock,
}

pub(crate) fn below(path: &str) -> Below {
    Below::new(path).unwrap()
}

pub(crate) fn space() -> Space {
    Space::new("app")
}

/// The Dutch sheet at `path`.
pub(crate) fn dutch(path: &str) -> Sheet {
    crate::sheet(path)
}

/// `one` as the record of a translation that says `text`.
pub(crate) fn of(text: &str, one: Standing) -> Standing {
    let text = Some(Fingerprint::of_message(&held(text).message));
    Standing { text, ..one }
}

impl Rig {
    /// A project translated into Dutch, whose one catalog is of `format`, at
    /// `path`, holding `files`.
    pub(crate) fn new(format: &str, path: &str, files: &[(&str, &str)]) -> Self {
        let text = format!(
            "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"hybrid\"\n\n\
             [[catalog]]\nformat = \"{format}\"\npath = \"{path}\"\n"
        );
        let rig = Self {
            config: reef_config::read("reef.toml", &text).unwrap(),
            files: FakeFiles::new(),
            kv: Stops {
                kv: Arc::default(),
                left: AtomicUsize::new(usize::MAX),
            },
            clock: FakeClock::default(),
        };
        for (path, text) in files {
            rig.write(path, text);
        }
        rig
    }

    /// The same, of `lang/{locale}.json`, holding `english` and `dutch`.
    pub(crate) fn json(english: &str, dutch: &str) -> Self {
        let files = [("lang/en.json", english), ("lang/nl.json", dutch)];
        Self::new("laravel-json", "lang/{locale}.json", &files)
    }

    /// Lets the store be written to `writes` times more.
    pub(crate) fn stop_after(&self, writes: usize) {
        self.kv.left.store(writes, Ordering::Relaxed);
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let written = self
            .files
            .hold_file(&below(path), text.as_bytes(), Written::SHARED);
        written.unwrap();
    }

    pub(crate) fn text(&self, path: &str) -> Option<String> {
        let bytes = answered(self.files.read(&below(path), u64::MAX)).unwrap();
        bytes
            .unwrap()
            .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    pub(crate) fn hybrid(&self) -> Hybrid<'_, FakeFiles, Stops> {
        Hybrid::new(&self.config, &self.files, &self.kv, space())
    }

    /// What a sync gathers, with the store's side of it written.
    pub(crate) fn gather(&self) -> Gathered {
        answered(self.hybrid().gather(&self.files.paths(), &self.clock)).unwrap()
    }

    /// Writes the files of `gathered`, as one commit does.
    pub(crate) fn commit(&self, gathered: &Gathered) {
        for file in gathered.files() {
            assert_eq!(self.text(file.path.as_str()), file.before);
        }
        for file in gathered.files() {
            if file.after.is_empty() {
                answered(self.files.remove(&file.path)).unwrap().unwrap();
            } else {
                self.write(file.path.as_str(), &file.after);
            }
        }
    }

    pub(crate) fn agree(&self, gathered: Gathered) -> Synced {
        answered(self.hybrid().agree(gathered)).unwrap()
    }

    /// What a sync comes to, which writes nothing where it is `dry`.
    pub(crate) fn run(&self, dry: bool) -> Synced {
        let paths = self.files.paths();
        answered(self.hybrid().sync(&paths, &self.clock, dry)).unwrap()
    }

    pub(crate) fn sync(&self) -> Synced {
        self.run(false)
    }

    /// Syncs, and holds it to have settled everything.
    pub(crate) fn settle(&self) {
        let synced = self.sync();
        assert!(synced.is_settled(), "{synced:?}");
    }

    /// Everything in the files and in the store.
    pub(crate) fn all(&self) -> All {
        let paths = self.files.paths().into_iter();
        let files = paths.map(|path| (path.clone(), self.text(&path).unwrap().into_bytes()));
        let pairs = answered(self.kv.kv.list(&[])).unwrap().unwrap();
        let pairs = pairs
            .into_iter()
            .map(|pair| (format!("store:{}", pair.key.join("|")), pair.value));
        files.chain(pairs).collect()
    }

    /// The text the store holds of `key`.
    pub(crate) fn stored(&self, sheet: &Sheet, key: &str) -> Option<String> {
        let sheets = Sheets::new(self.kv.kv.as_ref(), space());
        let stored = answered(sheets.read(sheet)).unwrap().unwrap();
        let held = stored.messages.get(&Key::new(key))?;
        Some(held.message.variants[0].text.clone())
    }

    /// Has the store hold `now` of `key`.
    pub(crate) fn store(&self, sheet: &Sheet, key: &str, now: Option<Held>) {
        let sheets = Sheets::new(self.kv.kv.as_ref(), space());
        let key = Key::new(key);
        let stored = answered(sheets.read(sheet)).unwrap().unwrap();
        let was = stored.messages.get(&key).cloned();
        answered(sheets.write(sheet, &[Edit { key, was, now }]))
            .unwrap()
            .unwrap();
    }

    fn ledger(&self) -> StoreLedger<&FakeKv> {
        StoreLedger::new(self.kv.kv.as_ref(), space())
    }

    pub(crate) fn sidecars(&self) -> Sidecars<&FakeFiles> {
        Sidecars::new(".reef/state", &self.files)
    }

    /// Where the store and the sidecar say `key` stands.
    pub(crate) fn stand(&self, sheet: &Sheet, key: &str) -> [Option<Standing>; 2] {
        let key = Key::new(key);
        let store = answered(self.ledger().read(sheet)).unwrap().unwrap();
        let file = answered(self.sidecars().read(sheet)).unwrap().unwrap();
        [store, file].map(|kept| kept.standings.get(&key).cloned())
    }

    /// Has the store say that `key` stands at `now`.
    pub(crate) fn move_store(&self, sheet: &Sheet, key: &str, now: Option<&Standing>) {
        let was = self.stand(sheet, key)[0].clone();
        let change = moved(key, was, now);
        answered(self.ledger().write(sheet, &[change]))
            .unwrap()
            .unwrap();
    }

    /// Has the sidecar say so.
    pub(crate) fn move_file(&self, sheet: &Sheet, key: &str, now: Option<&Standing>) {
        let was = self.stand(sheet, key)[1].clone();
        let change = moved(key, was, now);
        answered(self.sidecars().write(sheet, &[change]))
            .unwrap()
            .unwrap();
    }

    /// Everything in the queue.
    pub(crate) fn queued(&self) -> Vec<Queued> {
        let listed = answered(self.hybrid().queue().all()).unwrap().unwrap();
        listed.queued
    }

    /// The one message in the queue, as what each side says: the base, the
    /// file and the store.
    pub(crate) fn sides(&self) -> [Option<String>; 3] {
        let queued = self.queued();
        let [
            Queued {
                conflict: Conflict::Message { sides, .. },
                ..
            },
        ] = queued.as_slice()
        else {
            panic!("not one message: {queued:?}");
        };
        let text = |held: &Option<Held>| {
            held.as_ref()
                .map(|one| one.message.variants[0].text.clone())
        };
        [&sides.base, &sides.file, &sides.store].map(text)
    }

    pub(crate) fn choose(&self, seen: &Queued, choice: Choice) -> Result<Settled, Unchosen> {
        answered(self.hybrid().choose(seen, choice)).unwrap()
    }

    /// Puts `bytes` at the record of `kind` of `sheet`, whatever it holds.
    pub(crate) fn damage(&self, kind: Kind, sheet: &Sheet, bytes: &[u8]) {
        put(&self.kv.kv, kind, sheet, bytes);
    }
}

/// Puts `bytes` at the record of `kind` of `sheet` in `kv`.
pub(crate) fn put(kv: &FakeKv, kind: Kind, sheet: &Sheet, bytes: &[u8]) {
    let key = space().sheet(kind, sheet);
    let there = answered(kv.get(&key)).unwrap().unwrap();
    let at = there.map(|one| one.versionstamp);
    let set = answered(kv.set_if(&key, bytes.to_vec(), at)).unwrap();
    assert!(set.unwrap().is_some());
}

fn moved(key: &str, was: Option<Standing>, now: Option<&Standing>) -> Change {
    Change {
        key: Key::new(key),
        was: was.into_iter().collect(),
        now: now.cloned(),
    }
}

/// What a side holds that says `texts`, each standing as it does.
pub(crate) fn holding(texts: &BTreeMap<Key, (Held, Option<Standing>)>) -> Holding {
    let mut holding = Holding::default();
    for (key, (held, standing)) in texts {
        holding.set(key, (Some(held.clone()), standing.clone()));
    }
    holding
}

/// The English sheet at `path`.
pub(crate) fn english(path: &str) -> Sheet {
    Sheet {
        path: path.to_owned(),
        locale: locale("en"),
    }
}

/// `held` as the entry of `key`.
pub(crate) fn entry(key: &str, text: &str) -> Entry {
    held(text).entry(Key::new(key))
}
