//! The tools over a store, as `reef serve` hands it to them.

use lunarlight_store::{Kv, Pair, Stamped, StoreError, Versionstamp};
use lunarlight_testkit::{FakeClock, FakeFiles, FakeKv};
use reef_engines::{Ask, Engine, Kind as Made, Proposed};
use reef_model::{Message, Syntax};
use reef_store::{Edit, Held, Hybrid, Queued, Sheets, Synced};
use reef_workflow::{Conflict as Standings, Sheet, Standing};
use serde_json::{Value, json};

use super::*;
use crate::Engines;
use crate::testing::{CONFIG, NOW, Scripted, all, by, call, each, files, now, put, text};

/// A project whose truth is in a store.
struct Kept {
    files: Arc<FakeFiles>,
    kv: Arc<FakeKv>,
    text: String,
}

fn space() -> Space {
    Space::new("app")
}

fn sheet(path: &str, locale: &str) -> Sheet {
    Sheet {
        path: path.to_owned(),
        locale: locale.parse().unwrap(),
    }
}

fn says(text: &str) -> Held {
    Held {
        message: Message::new(Syntax::Plain, text),
        description: None,
    }
}

impl Kept {
    /// One of `truth`, whose store holds nothing yet.
    fn empty(truth: &str) -> Self {
        let truth = format!("truth = \"{truth}\"\nlayer = \"container\"\nlocales");
        Self {
            files: files(&[]),
            kv: Arc::default(),
            text: format!(
                "{}[mcp]\ntranslate = true\n",
                CONFIG.replace("locales", &truth)
            ),
        }
    }

    /// The same, its store filled from its files.
    fn new(truth: &str) -> Self {
        let kept = Self::empty(truth);
        if truth == "hybrid" {
            assert!(kept.sync().is_settled());
        } else {
            let config = reef_config::read("reef.toml", &kept.text).unwrap();
            let from = (&*kept.files, &*kept.kv, &space());
            let clock = FakeClock::at(NOW.parse().unwrap());
            let paths = kept.files.paths();
            let imported = reef_store::import(&config, from, &paths, &clock);
            assert_eq!(now(imported).failed, []);
        }
        kept
    }

    fn sync(&self) -> Synced {
        let config = reef_config::read("reef.toml", &self.text).unwrap();
        let hybrid = Hybrid::new(&config, &*self.files, &*self.kv, space());
        let clock = FakeClock::at(NOW.parse().unwrap());
        now(hybrid.sync(&self.files.paths(), &clock, false))
    }

    fn translated(&self, engine: Scripted) -> Reef {
        let reef = by(&self.text, &self.files, engine);
        reef.over(Arc::clone(&self.kv) as Store, space())
    }

    fn reef(&self) -> Reef {
        self.translated(Scripted::default())
    }

    /// What the store holds of `key`.
    fn held(&self, sheet: &Sheet, key: &str) -> Option<String> {
        let stored = now(Sheets::new(&*self.kv, space()).read(sheet)).unwrap();
        let held = stored.messages.get(&Key::new(key))?;
        Some(held.message.variants[0].text.clone())
    }

    /// Has the store hold `text` of `key`.
    fn keep(&self, sheet: &Sheet, key: &str, text: &str) {
        keep(&self.kv, sheet, key, text);
    }
}

fn keep(kv: &FakeKv, sheet: &Sheet, key: &str, text: &str) {
    let sheets = Sheets::new(kv, space());
    let key = Key::new(key);
    let was = now(sheets.read(sheet)).unwrap().messages.remove(&key);
    let now_says = Some(says(text));
    let edit = Edit {
        key,
        was,
        now: now_says,
    };
    now(sheets.write(sheet, &[edit])).unwrap();
}

/// The Dutch of `shown`, what `show` answered of a key of one catalog.
fn dutch(shown: &Value) -> Value {
    let translations = &shown["catalogs"][0]["translations"];
    let mut translations = translations.as_array().unwrap().iter();
    translations
        .find(|one| one["locale"] == json!("nl"))
        .unwrap()
        .clone()
}

#[test]
fn a_text_is_what_the_store_says_and_no_file() {
    for truth in ["store", "hybrid"] {
        let kept = Kept::new(truth);
        kept.keep(&sheet("lang/nl.json", "nl"), "Save", "Bewaren");
        let reef = kept.reef();
        let found = call(
            &reef,
            "search",
            json!({ "words": "bewaren", "locale": "nl" }),
        );
        assert_eq!(found.data["found"], json!(1), "{truth}: {found:?}");
        let shown = call(&reef, "show", json!({ "key": "Save" }));
        let text = &dutch(&shown.data)["text"][0]["text"];
        assert_eq!(text, &json!("Bewaren"), "{truth}: {shown:?}");
        // The code is the checkout's.
        let shown = call(&reef, "show", json!({ "key": "auth.failed" }));
        assert_eq!(shown.data["uses"], json!(1), "{truth}: {shown:?}");
        let checked = call(&reef, "check", json!({}));
        let codes = each(&checked.data["findings"], "code");
        assert!(!codes.contains(&&json!("read")), "{truth}: {checked:?}");
        assert!(!codes.contains(&&json!("conflict")), "{truth}: {checked:?}");
    }
}

#[test]
fn a_translation_is_written_into_the_store_and_what_it_taught_into_the_memory() {
    for truth in ["store", "hybrid"] {
        let kept = Kept::new(truth);
        let (before, nl) = (all(&kept.files), sheet("lang/nl.json", "nl"));
        let reef = kept.translated(Scripted::of(vec![Ok("Sla de factuur op")]));
        let asked = json!({ "keys": ["Save", "Save the invoice"], "locales": ["nl"] });
        let told = call(&reef, "translate", asked);
        assert_eq!(told.data["written"], json!(1), "{truth}: {told:?}");
        let held = |key| kept.held(&nl, key);
        assert_eq!(
            held("Save the invoice").as_deref(),
            Some("Sla de factuur op")
        );
        assert_eq!(held("Save").as_deref(), Some("Opslaan"));
        let shown = call(&reef, "show", json!({ "key": "Save the invoice" }));
        assert_eq!(dutch(&shown.data)["stands"], json!("machine"), "{truth}");
        // No catalog and no record of the checkout is touched.
        let after = all(&kept.files);
        for (path, text) in &before {
            assert_eq!(after.get(path), Some(text), "{truth}: {path}");
        }
        let new = after.keys().filter(|path| !before.contains_key(*path));
        let new: Vec<&String> = new.collect();
        assert!(
            new.iter()
                .all(|path| !path.starts_with("lang/") && !path.starts_with(".reef/state/")),
            "{truth}: {new:?}"
        );
    }
}

#[test]
fn a_key_is_added_to_the_store_and_a_sync_writes_it_into_its_file() {
    let kept = Kept::new("hybrid");
    let (en, before) = (sheet("lang/en.json", "en"), all(&kept.files));
    let reef = kept.reef();
    let close = json!({ "key": "Close", "text": "Close", "catalog": "lang/en.json" });
    let told = call(&reef, "add", close.clone());
    assert!(
        !told.failed && told.words.contains("`reef sync`"),
        "{told:?}"
    );
    assert_eq!(kept.held(&en, "Close").as_deref(), Some("Close"));
    assert_eq!(all(&kept.files), before);
    // It is there for the next call, and is added once.
    let again = call(&reef, "add", close);
    assert_eq!(again.data["refused"], json!("there"), "{again:?}");
    assert!(kept.sync().is_settled());
    let english = text(&kept.files, "lang/en.json").unwrap();
    assert!(english.contains("\"Close\": \"Close\""), "{english}");
    assert!(english.contains("\"Save\": \"Save\""), "{english}");
}

/// A project in which the files and the store each changed the Dutch of
/// `Save`.
fn apart() -> Kept {
    let kept = Kept::new("hybrid");
    kept.keep(&sheet("lang/nl.json", "nl"), "Save", "Bewaren");
    put(
        &kept.files,
        "lang/nl.json",
        "{\n    \"Save\": \"Bewaar\"\n}\n",
    );
    assert!(!kept.sync().is_settled());
    kept
}

#[test]
fn what_waits_for_somebody_to_choose_is_in_conflict_and_no_engine_is_asked_of_it() {
    let kept = apart();
    let nl = sheet("lang/nl.json", "nl");
    // The store has it no more, so that it would be missing.
    let sheets = Sheets::new(&*kept.kv, space());
    let gone = Edit {
        key: Key::new("Save"),
        was: Some(says("Bewaren")),
        now: None,
    };
    now(sheets.write(&nl, &[gone])).unwrap();
    let engine = Scripted::of(vec![Ok("Opslaan")]);
    let sent = Arc::clone(&engine.sent);
    let reef = kept.translated(engine);
    let shown = call(&reef, "show", json!({ "key": "Save" }));
    assert_eq!(dutch(&shown.data)["stands"], json!("conflict"), "{shown:?}");
    let checked = call(&reef, "check", json!({ "code": "conflict" }));
    assert_eq!(checked.data["found"], json!(1), "{checked:?}");
    let asked = json!({ "keys": ["Save"], "locales": ["nl"] });
    let told = call(&reef, "translate", asked);
    assert_eq!(told.data["written"], json!(0), "{told:?}");
    let passed = each(&told.data["passed_over"], "path");
    assert_eq!(passed, [&json!("lang/nl.json")], "{told:?}");
    assert!(sent.lock().unwrap().is_empty());
    assert_eq!(kept.held(&nl, "Save"), None);
}

#[test]
fn what_two_branches_moved_apart_waits_too() {
    let kept = Kept::new("hybrid");
    let queued = Queued {
        sheet: sheet("lang/nl.json", "nl"),
        conflict: Conflict::State(Standings::Twice {
            key: Key::new("Save"),
            kept: vec![Standing::missing(), Standing::missing()],
        }),
    };
    now(Queue::new(&*kept.kv, space()).put(&queued)).unwrap();
    let checked = call(&kept.reef(), "check", json!({ "code": "conflict" }));
    assert_eq!(checked.data["found"], json!(1), "{checked:?}");
}

#[test]
fn a_store_that_holds_nothing_yet_says_who_fills_it() {
    for (truth, run) in [("store", "reef import"), ("hybrid", "reef sync")] {
        let reef = Kept::empty(truth).reef();
        for (tool, arguments) in [
            ("search", json!({ "words": "save" })),
            ("check", json!({})),
            ("translate", json!({ "keys": ["Save"] })),
        ] {
            let told = call(&reef, tool, arguments);
            let said = (&told.data["refused"], &told.data["run"]);
            assert_eq!(said, (&json!("unfilled"), &json!(run)), "{tool}");
        }
    }
}

#[test]
fn a_catalog_the_store_does_not_show_is_said_and_its_translation_is_no_orphan() {
    let kept = Kept::new("store");
    put(
        &kept.files,
        "lang/en/new.php",
        "<?php\n\nreturn [\n    'a' => 'A',\n];\n",
    );
    put(
        &kept.files,
        "lang/nl/new.php",
        "<?php\n\nreturn [\n    'a' => 'B',\n];\n",
    );
    let reef = kept.reef();
    let found = call(&reef, "search", json!({ "words": "new.a" }));
    assert_eq!(found.data["found"], json!(0));
    let unread = each(&found.data["unread"], "path");
    assert_eq!(unread, [&json!("lang/en/new.php")]);
    let why = found.data["unread"][0]["what"].as_str().unwrap();
    assert!(why.contains("`reef import` puts them there"), "{why}");
    let checked = call(&reef, "check", json!({}));
    let of_it = checked.data["findings"].as_array().unwrap().iter();
    let of_it = of_it.filter(|one| one.to_string().contains("new.php"));
    let codes: Vec<&Value> = of_it.map(|one| &one["code"]).collect();
    assert_eq!(codes, [&json!("read")], "{checked:?}");

    // Nor is one whose file does not read.
    put(&kept.files, "lang/en.json", "{");
    let found = call(&reef, "search", json!({ "words": "save" }));
    let unread = each(&found.data["unread"], "what");
    let shown = unread.iter().filter(|one| {
        let what = one.as_str().unwrap();
        what.starts_with("the store does not show it: ")
    });
    assert_eq!(shown.count(), 1, "{found:?}");
}

#[test]
fn a_store_that_does_not_answer_is_said_to_be_away() {
    let kept = Kept::new("hybrid");
    let reef = kept.reef();
    kept.kv.fail_next(StoreError::unavailable("it is down"));
    let told = call(&reef, "search", json!({ "words": "save" }));
    assert_eq!(told.data["refused"], json!("store"), "{told:?}");
    assert!(!format!("{told:?}").contains("it is down"));
}

/// A store that answers for every record it is asked for, and lists none.
struct Unlisted(Arc<FakeKv>);

impl Kv for Unlisted {
    fn get(
        &self,
        key: &[String],
    ) -> impl Future<Output = Result<Option<Stamped>, StoreError>> + Send {
        self.0.get(key)
    }

    fn set_if(
        &self,
        key: &[String],
        value: Vec<u8>,
        expected: Option<Versionstamp>,
    ) -> impl Future<Output = Result<Option<Versionstamp>, StoreError>> + Send {
        self.0.set_if(key, value, expected)
    }

    fn delete_if(
        &self,
        key: &[String],
        expected: Versionstamp,
    ) -> impl Future<Output = Result<bool, StoreError>> + Send {
        self.0.delete_if(key, expected)
    }

    fn list(&self, _: &[String]) -> impl Future<Output = Result<Vec<Pair>, StoreError>> + Send {
        std::future::ready(Err(StoreError::unavailable("it is down")))
    }
}

#[test]
fn a_conflict_that_cannot_be_looked_up_is_not_taken_for_none() {
    let kept = Kept::new("hybrid");
    let reef = by(&kept.text, &kept.files, Scripted::default());
    let reef = reef.over(Arc::new(Unlisted(Arc::clone(&kept.kv))), space());
    let told = call(&reef, "translate", json!({ "keys": ["Save the invoice"] }));
    assert_eq!(told.data["refused"], json!("store"), "{told:?}");
}

/// An engine during whose work somebody does something else.
struct Meanwhile<F>(Scripted, F);

impl<F: Fn() + Send + Sync> Engine for Meanwhile<F> {
    fn id(&self) -> &'static str {
        "scripted"
    }

    fn kind(&self) -> Made {
        self.0.kind()
    }

    fn version(&self) -> String {
        self.0.version()
    }

    fn propose(&self, asks: &[Ask<'_>]) -> impl Future<Output = Proposed> + Send {
        (self.1)();
        self.0.propose(asks)
    }
}

#[test]
fn what_somebody_wrote_while_an_engine_was_asked_is_not_written_over() {
    let kept = Kept::new("store");
    let nl = sheet("lang/nl.json", "nl");
    let asked = json!({ "keys": ["Save the invoice"], "locales": ["nl"] });
    for (away, refused) in [(false, "changed"), (true, "store")] {
        let (kv, at) = (Arc::clone(&kept.kv), nl.clone());
        let scripted = Scripted::of(vec![Ok("Sla de factuur op")]);
        let engine = Meanwhile(scripted, move || {
            if away {
                kv.fail_next(StoreError::unavailable("it is down"));
            } else {
                keep(&kv, &at, "Save the invoice", "Bewaar de factuur");
            }
        });
        let mut reef = kept.reef();
        let id = engine.id().to_owned();
        let built: Box<dyn reef_engines::DynEngine + Send> = Box::new(engine);
        let redactor = reef.engines.redactor.clone();
        reef.engines = Engines::new(BTreeMap::from([(id, built)]), redactor);
        let told = call(&reef, "translate", asked.clone());
        assert_eq!(told.data["refused"], json!(refused), "{told:?}");
        let held = kept.held(&nl, "Save the invoice");
        if !away {
            assert_eq!(held.as_deref(), Some("Bewaar de factuur"));
            // Gone again, for the store to be away from next.
            let gone = Edit {
                key: Key::new("Save the invoice"),
                was: Some(says("Bewaar de factuur")),
                now: None,
            };
            let sheets = Sheets::new(&*kept.kv, space());
            now(sheets.write(&nl, &[gone])).unwrap();
            put(&kept.files, project::CACHE, "");
        }
    }
}
