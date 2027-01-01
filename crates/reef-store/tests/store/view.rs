//! The store's messages shown as files, and edits of those written back.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use lunarlight_store::{Kv, Pair, Stamped, StoreError, Versionstamp};
use lunarlight_testkit::{FakeKv, answered};
use reef_config::{Authority, Config};
use reef_model::{Fingerprint, FormatId, Key};
use reef_store::{Away, Edit, Kind, Sheets, StoreLedger, Unmade, View, believed};
use reef_workflow::{By, Ledger as _, Sheet, Sidecar, Standing};

use crate::rig::{Rig, dutch, english, entry, of, put, space};
use crate::{change, held, locale, standing};

const EN: &str = "{\n    \"a\": \"A\",\n    \"b\": \"B\"\n}\n";
const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

/// What `rig` shows of its store in Dutch.
fn view<'c>(rig: &Rig, config: &'c Config) -> Result<View<'c>, Away> {
    let from = (&rig.files, &rig.kv, &space());
    let paths = rig.files.paths();
    answered(View::read(config, from, &paths, &[locale("nl")])).unwrap()
}

/// What `view` has at `path`.
fn at(view: &View<'_>, path: &str) -> Option<String> {
    let held = view.instead().get(path);
    let held = held.unwrap_or_else(|| panic!("{path} is not in {view:?}"));
    held.clone().map(|bytes| String::from_utf8(bytes).unwrap())
}

/// A sidecar that says where each of `keys` stands.
fn record(keys: &[(&str, &Standing)]) -> String {
    let changes: Vec<_> = keys
        .iter()
        .map(|(key, stands)| change(key, &[], Some(stands)))
        .collect();
    Sidecar::parse("").unwrap().write(&changes)
}

/// A project whose store holds `a` and `b` in English, and `a` in Dutch.
fn filled(dutch_file: &str) -> Rig {
    let rig = Rig::json("{\n    \"b\": \"Bee\",\n    \"c\": \"C\"\n}\n", dutch_file);
    for (key, text) in [("a", "A"), ("b", "B")] {
        rig.store(&english("lang/en.json"), key, Some(held(text)));
    }
    rig.store(&dutch("lang/nl.json"), "a", Some(held("Aap")));
    rig
}

fn written(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    let files = files.iter();
    files
        .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec()))
        .collect()
}

#[test]
fn the_catalogs_say_what_the_store_holds_and_not_what_the_checkout_does() {
    let rig = filled("{\n    \"a\": \"Kat\",\n    \"b\": \"Beer\"\n}\n");
    let approved = of("Aap", standing("approved", 1));
    rig.move_store(&dutch("lang/nl.json"), "a", Some(&approved));
    rig.write(SIDECAR, "not a record\n");
    let config = believed(&rig.config);
    let view = view(&rig, &config).unwrap();
    let en = at(&view, "lang/en.json").unwrap();
    assert_eq!(en, "{\n    \"a\": \"A\",\n    \"b\": \"B\"\n}\n");
    // What the store has not is there as a copy of its source would be, which
    // is no translation.
    assert_eq!(
        at(&view, "lang/nl.json").unwrap(),
        "{\n    \"a\": \"Aap\",\n    \"b\": \"Beer\"\n}\n"
    );
    let copied = Standing::copied(Fingerprint::of(&entry("b", "Beer")));
    assert_eq!(
        at(&view, SIDECAR).unwrap(),
        record(&[("a", &approved), ("b", &copied)])
    );
    assert_eq!(view.instead().len(), 3);
    assert_eq!(view.paths(), rig.files.paths());
    assert_eq!((view.unfilled().len(), view.unread().len()), (0, 0));
    assert!(!view.is_empty());
    // Nothing of a text is in what it says of itself.
    assert_eq!(
        format!("{view:?}"),
        format!("View {{ files: [\"{SIDECAR}\", \"lang/en.json\", \"lang/nl.json\"], .. }}")
    );
}

#[test]
fn a_language_without_a_file_is_shown_as_the_one_it_would_start() {
    let rig = Rig::new(
        "laravel-json",
        "lang/{locale}.json",
        &[("lang/en.json", EN)],
    );
    rig.store(&english("lang/en.json"), "a", Some(held("A")));
    let config = believed(&rig.config);
    let nothing = view(&rig, &config).unwrap();
    assert_eq!(at(&nothing, "lang/nl.json"), None);
    assert_eq!(at(&nothing, SIDECAR).unwrap(), "");
    // What the source has no more is shown nobody.
    rig.store(&dutch("lang/nl.json"), "gone", Some(held("Weg")));
    assert_eq!(at(&view(&rig, &config).unwrap(), "lang/nl.json"), None);
    rig.store(&dutch("lang/nl.json"), "a", Some(held("Aap")));
    let shown = at(&view(&rig, &config).unwrap(), "lang/nl.json").unwrap();
    assert_eq!(shown, "{\n  \"a\": \"Aap\"\n}\n");
}

#[test]
fn a_document_is_shown_with_its_source_where_the_store_has_no_translation() {
    let rig = Rig::new(
        "markdown",
        "docs/{locale}.md",
        &[("docs/en.md", "One.\n\nTwo.\n")],
    );
    let read = {
        let families = reef_store::catalogs(&rig.config, &rig.files.paths());
        families[0].source.read("One.\n\nTwo.\n").unwrap()
    };
    let keys: Vec<Key> = read.keys().cloned().collect();
    for (key, entry) in &read {
        let held = reef_store::Held::of(entry);
        rig.store(&english("docs/en.md"), key.as_str(), Some(held));
    }
    let one = read
        .iter()
        .find(|(_, entry)| entry.message.variants[0].text == "One.")
        .unwrap()
        .0;
    rig.store(&dutch("docs/nl.md"), one.as_str(), Some(held("Een.")));
    let config = believed(&rig.config);
    let view = view(&rig, &config).unwrap();
    assert_eq!(view.unread(), []);
    assert_eq!(at(&view, "docs/nl.md").unwrap(), "Een.\n\nTwo.\n");
    let other = keys.iter().find(|key| *key != one).unwrap();
    let copied = Standing::copied(Fingerprint::of(&entry(other.as_str(), "Two.")));
    assert_eq!(
        at(&view, ".reef/state/nl/docs/nl.md.jsonl").unwrap(),
        record(&[(other.as_str(), &copied)])
    );
}

#[test]
fn a_record_of_another_text_says_nothing_of_the_one_there() {
    let rig = filled("{}\n");
    let nl = dutch("lang/nl.json");
    let config = believed(&rig.config);
    let other = of("Kat", standing("approved", 1));
    rig.move_store(&nl, "a", Some(&other));
    assert_eq!(at(&view(&rig, &config).unwrap(), SIDECAR).unwrap(), "");
    // One that does not say which is taken at its word.
    let silent = standing("approved", 1);
    rig.move_store(&nl, "a", Some(&silent));
    let says = at(&view(&rig, &config).unwrap(), SIDECAR).unwrap();
    assert_eq!(says, record(&[("a", &silent)]));
}

#[test]
fn a_record_that_does_not_read_is_handed_on_as_it_is() {
    let rig = filled("{}\n");
    let key = space().sheet(Kind::Ledger, &dutch("lang/nl.json"));
    let set = answered(rig.kv.kv.set_if(&key, b"not a record\n".to_vec(), None));
    assert!(set.unwrap().unwrap().is_some());
    let config = believed(&rig.config);
    let view = view(&rig, &config).unwrap();
    assert_eq!(at(&view, SIDECAR).unwrap(), "not a record\n");
}

#[test]
fn a_catalog_the_store_does_not_hold_or_show_is_named_and_left_out() {
    let rig = Rig::json(EN, "{}\n");
    let config = believed(&rig.config);
    let empty = view(&rig, &config).unwrap();
    assert!(empty.is_empty());
    assert_eq!(empty.unfilled(), ["lang/en.json"]);
    assert_eq!(empty.paths(), ["lang/nl.json"]);
    assert_eq!(empty.instead().len(), 0);

    // A project without a catalog is not one nobody filled the store of.
    let bare = Rig::new("laravel-json", "lang/{locale}.json", &[]);
    assert!(!view(&bare, &config).unwrap().is_empty());

    let damaged = filled("{}\n");
    damaged.damage(Kind::Sheet, &english("lang/en.json"), b"{");
    let shown = view(&damaged, &config).unwrap();
    assert!(!shown.is_empty());
    let [(path, why)] = shown.unread() else {
        panic!("{shown:?}");
    };
    assert_eq!(path, "lang/en.json");
    assert!(
        why.contains("a sheet is not JSON as Reef writes one"),
        "{why}"
    );
    assert_eq!(shown.paths(), ["lang/nl.json"]);

    let broken = filled("{");
    let shown = view(&broken, &config).unwrap();
    let [(_, why)] = shown.unread() else {
        panic!("{shown:?}");
    };
    assert!(why.starts_with("it cannot be read: "), "{why}");
    assert_eq!(shown.instead().len(), 0);

    let away = filled("{}\n");
    let down = StoreError::unavailable("the test took it away");
    away.kv.kv.fail_next(down);
    assert_eq!(view(&away, &config).unwrap_err(), Away);
}

#[test]
fn a_store_with_a_catalog_in_it_is_not_an_empty_one() {
    let mut rig = Rig::json(EN, "{}\n");
    rig.write("more/en.json", EN);
    let more = "\n[[catalog]]\nformat = \"laravel-json\"\npath = \"more/{locale}.json\"\n";
    let toml = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n[[catalog]]\n\
                format = \"laravel-json\"\npath = \"lang/{locale}.json\"\n";
    rig.config = reef_config::read("reef.toml", &format!("{toml}{more}")).unwrap();
    let config = believed(&rig.config);
    assert!(view(&rig, &config).unwrap().is_empty());
    // One that does not read is there.
    put(&rig.kv.kv, Kind::Sheet, &english("lang/en.json"), b"{");
    let shown = view(&rig, &config).unwrap();
    assert_eq!(shown.unfilled(), ["more/en.json"]);
    assert!(!shown.is_empty());
    // And so is one in no language that is asked for.
    rig.store(&english("more/en.json"), "a", Some(held("A")));
    let from = (&rig.files, &rig.kv, &space());
    let more = ["more/en.json".to_owned()];
    let none = View::read(&config, from, &more, &[]);
    let none = none.await_now().unwrap();
    assert_eq!(
        at(&none, "more/en.json").unwrap(),
        "{\n    \"a\": \"A\"\n}\n"
    );
    assert!(!none.is_empty());
}

#[test]
fn the_record_of_the_store_is_believed_in_every_format_of_the_project() {
    let rig = Rig::new("po", "po/{locale}.po", &[]);
    assert_eq!(rig.config.states.authority(FormatId::Po), Authority::Both);
    let config = believed(&rig.config);
    assert_eq!(config.states.authority(FormatId::Po), Authority::Sidecar);
    assert_eq!(config.project, rig.config.project);
}

const AFTER: &str = "{\n    \"a\": \"Hond\"\n}\n";

/// `a` written anew by Bo.
fn hond() -> Standing {
    of(
        "Hond",
        Standing {
            by: Some(By::Person("bo".to_owned())),
            ..standing("reviewed", 5)
        },
    )
}

fn write(rig: &Rig, view: &View<'_>, files: &[(&str, &str)]) -> Result<(), Unmade> {
    answered(view.write((&rig.kv, &space()), &written(files))).unwrap()
}

#[test]
fn an_edit_is_written_into_the_store_and_into_no_file() {
    let rig = filled("{}\n");
    let nl = dutch("lang/nl.json");
    let described = reef_store::Held {
        description: Some("An animal".to_owned()),
        ..held("Aap")
    };
    rig.store(&nl, "a", Some(described));
    let approved = of("Aap", standing("approved", 1));
    rig.move_store(&nl, "a", Some(&approved));
    let files = rig.files.paths().len();
    let config = believed(&rig.config);
    let shown = view(&rig, &config).unwrap();
    let says = record(&[("a", &hond())]);
    // A file that is no part of the view is nobody's here.
    let edited = [("lang/nl.json", AFTER), (SIDECAR, &says), ("x", "y")];
    assert_eq!(write(&rig, &shown, &edited), Ok(()));
    assert_eq!(rig.stand(&nl, "a"), [Some(hond()), None]);
    let sheets = Sheets::new(rig.kv.kv.as_ref(), space());
    let stored = answered(sheets.read(&nl)).unwrap().unwrap();
    let now = &stored.messages[&Key::new("a")];
    assert_eq!(now.message, held("Hond").message);
    // What the store tells translators of it stays.
    assert_eq!(now.description.as_deref(), Some("An animal"));
    assert_eq!(rig.text("lang/nl.json").unwrap(), "{}\n");
    assert_eq!(rig.files.paths().len(), files);
    // Made once more of what was read before, it is of what is no more there.
    let stale = Err(Unmade::Stale("lang/nl.json".to_owned()));
    assert_eq!(write(&rig, &shown, &edited), stale);

    // A move writes the record alone.
    let shown = view(&rig, &config).unwrap();
    let moved = Standing {
        state: reef_model::State::new("approved"),
        ..hond()
    };
    let says = record(&[("a", &moved)]);
    assert_eq!(write(&rig, &shown, &[(SIDECAR, &says)]), Ok(()));
    assert_eq!(rig.stand(&nl, "a")[0], Some(moved));
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Hond"));
}

#[test]
fn a_text_copied_from_its_source_is_not_written_into_the_store() {
    let rig = Rig::json(EN, "{}\n");
    for (key, text) in [("a", "A"), ("b", "B")] {
        rig.store(&english("lang/en.json"), key, Some(held(text)));
    }
    let config = believed(&rig.config);
    let shown = view(&rig, &config).unwrap();
    let copied = Standing::copied(Fingerprint::of(&entry("b", "B")));
    let says = record(&[("a", &hond()), ("b", &copied)]);
    let after = "{\n    \"a\": \"Hond\",\n    \"b\": \"B\"\n}\n";
    let edited = [("lang/nl.json", after), (SIDECAR, says.as_str())];
    assert_eq!(write(&rig, &shown, &edited), Ok(()));
    let nl = dutch("lang/nl.json");
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Hond"));
    assert_eq!(rig.stored(&nl, "b"), None);
    assert_eq!(rig.stand(&nl, "b")[0], None);
}

#[test]
fn an_edit_stopped_anywhere_leaves_nothing_approved_that_nobody_approved() {
    // A record that says which text it is of, and one an older Reef wrote.
    for (approved, writes) in [
        (of("Aap", standing("approved", 1)), 2),
        (standing("approved", 1), 3),
    ] {
        for stopped in 0..=writes {
            let rig = filled("{}\n");
            let nl = dutch("lang/nl.json");
            rig.move_store(&nl, "a", Some(&approved));
            let config = believed(&rig.config);
            let shown = view(&rig, &config).unwrap();
            let says = record(&[("a", &hond())]);
            rig.stop_after(stopped);
            let edited = [("lang/nl.json", AFTER), (SIDECAR, says.as_str())];
            let came = write(&rig, &shown, &edited);
            let whole = stopped == writes;
            assert_eq!(came.is_ok(), whole, "{stopped}: {came:?}");
            // What the next read says: the text, and where that stands.
            let says_now = view(&rig, &config).unwrap();
            let text = rig.stored(&nl, "a").unwrap();
            let says = at(&says_now, SIDECAR).unwrap();
            let known = match approved.text {
                Some(_) => approved.clone(),
                None => Standing {
                    author: Some(By::Unknown),
                    ..of("Aap", approved.clone())
                },
            };
            let expected = match writes - stopped {
                0 => ("Hond", record(&[("a", &hond())])),
                1 => ("Hond", String::new()),
                _ if stopped == 0 => ("Aap", record(&[("a", &approved)])),
                // It says now which text was approved.
                _ => ("Aap", record(&[("a", &known)])),
            };
            assert_eq!((text.as_str(), says), expected, "{stopped} of {writes}");
            rig.stop_after(usize::MAX);
            // Whoever wrote it writes it again.
            let says = record(&[("a", &hond())]);
            let edited = [("lang/nl.json", AFTER), (SIDECAR, says.as_str())];
            assert_eq!(write(&rig, &says_now, &edited), Ok(()));
            assert_eq!(rig.stand(&nl, "a")[0], Some(hond()));
        }
    }
}

#[test]
fn what_is_no_catalog_or_no_record_is_not_written() {
    let rig = filled("{}\n");
    let config = believed(&rig.config);
    let shown = view(&rig, &config).unwrap();
    let before = rig.all();
    let says = record(&[("a", &hond())]);
    let broken = [("lang/nl.json", "{"), (SIDECAR, says.as_str())];
    assert_eq!(write(&rig, &shown, &broken), Err(Unmade::Failed));
    let broken = [("lang/nl.json", AFTER), (SIDECAR, "no record\n")];
    assert_eq!(write(&rig, &shown, &broken), Err(Unmade::Failed));
    // Nor is a text whose record is not beside it.
    assert_eq!(write(&rig, &shown, &[("lang/nl.json", AFTER)]), Ok(()));
    assert_eq!(rig.all(), before);
}

/// What another server does to the store.
type Meddling = Box<dyn FnOnce(&FakeKv) + Send>;

/// A store another server writes to just before one of the writes made here.
struct Shared {
    kv: Arc<FakeKv>,
    /// How many writes come first, and what is done then.
    before: Mutex<Option<(usize, Meddling)>>,
}

impl Shared {
    fn write(&self) {
        let mut before = self.before.lock().unwrap();
        match before.take() {
            Some((0, meddle)) => meddle(&self.kv),
            Some((left, meddle)) => *before = Some((left - 1, meddle)),
            None => {}
        }
    }
}

impl Kv for Shared {
    async fn get(&self, key: &[String]) -> Result<Option<Stamped>, StoreError> {
        self.kv.get(key).await
    }

    async fn set_if(
        &self,
        key: &[String],
        value: Vec<u8>,
        expected: Option<Versionstamp>,
    ) -> Result<Option<Versionstamp>, StoreError> {
        self.write();
        self.kv.set_if(key, value, expected).await
    }

    async fn delete_if(&self, key: &[String], expected: Versionstamp) -> Result<bool, StoreError> {
        self.write();
        self.kv.delete_if(key, expected).await
    }

    async fn list(&self, prefix: &[String]) -> Result<Vec<Pair>, StoreError> {
        self.kv.list(prefix).await
    }
}

/// Has the ledger in `kv` say that `a` of `sheet` stands at `now`.
fn moved(kv: &FakeKv, sheet: &Sheet, was: &[&Standing], now: &Standing) {
    let ledger = StoreLedger::new(kv, space());
    let write = ledger
        .write(sheet, &[change("a", was, Some(now))])
        .await_now();
    write.unwrap();
}

/// A future answered at once.
trait Now: Future + Sized {
    fn await_now(self) -> Self::Output {
        answered(self).unwrap()
    }
}

impl<F: Future> Now for F {}

/// Writes `a` anew over `rig`'s store, where another server does `meddle`
/// after `writes` of it.
fn beside(rig: &Rig, writes: usize, meddle: Meddling) -> Result<(), Unmade> {
    let config = believed(&rig.config);
    let shown = view(rig, &config).unwrap();
    let kv = Shared {
        kv: Arc::clone(&rig.kv.kv),
        before: Mutex::new(Some((writes, meddle))),
    };
    let says = record(&[("a", &hond())]);
    let edited = written(&[("lang/nl.json", AFTER), (SIDECAR, &says)]);
    let came = view_write(&shown, &kv, &edited);
    assert!(kv.before.lock().unwrap().is_none(), "nobody meddled");
    came
}

fn view_write(
    view: &View<'_>,
    kv: &Shared,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Unmade> {
    view.write((kv, &space()), files).await_now()
}

#[test]
fn of_two_servers_the_second_is_told_it_is_stale_and_changes_nothing() {
    let stale = Err(Unmade::Stale("lang/nl.json".to_owned()));
    let nl = dutch("lang/nl.json");
    let machine = of("Aap", standing("machine", 1));

    // Another text was written first.
    let rig = filled("{}\n");
    rig.move_store(&nl, "a", Some(&machine));
    let sheet = nl.clone();
    let other: Meddling = Box::new(move |kv| {
        let edit = Edit {
            key: Key::new("a"),
            was: Some(held("Aap")),
            now: Some(held("Kat")),
        };
        let sheets = Sheets::new(kv, space());
        sheets.write(&sheet, &[edit]).await_now().unwrap();
    });
    assert_eq!(beside(&rig, 0, other), stale);
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Kat"));
    assert_eq!(rig.stand(&nl, "a")[0], Some(machine.clone()));

    // The text there before was approved, once the new one was written and
    // before its record was: it is there again, and approved.
    let rig = filled("{}\n");
    rig.move_store(&nl, "a", Some(&machine));
    let approved = of("Aap", standing("approved", 9));
    let (sheet, was, now) = (nl.clone(), machine.clone(), approved.clone());
    let other: Meddling = Box::new(move |kv| moved(kv, &sheet, &[&was], &now));
    assert_eq!(beside(&rig, 1, other), stale);
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Aap"));
    assert_eq!(rig.stand(&nl, "a")[0], Some(approved));

    // Whoever approved the new one saw it: it stays.
    let rig = filled("{}\n");
    rig.move_store(&nl, "a", Some(&machine));
    let approved = of("Hond", standing("approved", 9));
    let (sheet, was, now) = (nl.clone(), machine, approved.clone());
    let other: Meddling = Box::new(move |kv| moved(kv, &sheet, &[&was], &now));
    assert_eq!(beside(&rig, 1, other), stale);
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Hond"));
    assert_eq!(rig.stand(&nl, "a")[0], Some(approved));
}

#[test]
fn moves_of_two_languages_are_written_both_or_neither() {
    let mut rig = Rig::json(EN, "{}\n");
    let toml = "[project]\nsource = \"en\"\nlocales = [\"de\", \"nl\"]\n\n[[catalog]]\n\
                format = \"laravel-json\"\npath = \"lang/{locale}.json\"\n";
    rig.config = reef_config::read("reef.toml", toml).unwrap();
    let nl = dutch("lang/nl.json");
    let de = Sheet {
        path: "lang/de.json".to_owned(),
        locale: locale("de"),
    };
    rig.store(&english("lang/en.json"), "a", Some(held("A")));
    let machine = of("Aap", standing("machine", 1));
    for sheet in [&de, &nl] {
        rig.store(sheet, "a", Some(held("Aap")));
    }
    // One had no record, and the other one.
    rig.move_store(&nl, "a", Some(&machine));
    let config = believed(&rig.config);
    let from = (&rig.files, &rig.kv, &space());
    let paths = rig.files.paths();
    let both = [locale("de"), locale("nl")];
    let shown = View::read(&config, from, &paths, &both)
        .await_now()
        .unwrap();
    let approved = of("Aap", standing("approved", 5));
    let says = record(&[("a", &approved)]);
    let edited = written(&[
        (".reef/state/de/lang/de.json.jsonl", &says),
        (SIDECAR, &says),
    ]);
    let other = of("Aap", standing("reviewed", 7));
    let (sheet, was, now) = (nl.clone(), machine, other.clone());
    let meddle: Meddling = Box::new(move |kv| moved(kv, &sheet, &[&was], &now));
    let kv = Shared {
        kv: Arc::clone(&rig.kv.kv),
        before: Mutex::new(Some((1, meddle))),
    };
    let stale = Err(Unmade::Stale("lang/nl.json".to_owned()));
    assert_eq!(view_write(&shown, &kv, &edited), stale);
    assert_eq!(rig.stand(&de, "a")[0], None);
    assert_eq!(rig.stand(&nl, "a")[0], Some(other));
}

#[test]
fn a_store_that_holds_no_record_for_a_sheet_is_no_reason_to_write_one() {
    let rig = filled("{}\n");
    let config = believed(&rig.config);
    let shown = view(&rig, &config).unwrap();
    let before = rig.all();
    assert_eq!(write(&rig, &shown, &[(SIDECAR, "")]), Ok(()));
    assert_eq!(rig.all(), before);
    put(&rig.kv.kv, Kind::Sheet, &dutch("lang/nl.json"), b"{");
    let says = record(&[("a", &hond())]);
    let edited = [("lang/nl.json", AFTER), (SIDECAR, says.as_str())];
    assert_eq!(write(&rig, &shown, &edited), Err(Unmade::Failed));
}

/// What the file of a catalog in English is to hold once `c` is added to it.
const ADDED: &str = "{\n    \"a\": \"A\",\n    \"b\": \"B\",\n    \"c\": \"See\"\n}\n";

#[test]
fn a_message_of_the_source_is_added_and_no_other_is_touched() {
    let rig = filled("{}\n");
    let config = believed(&rig.config);
    let view = view(&rig, &config).unwrap();
    let add = |path: &str, after: &str| {
        let to = (&rig.kv, &space());
        answered(view.add(to, path, after.as_bytes())).unwrap()
    };
    let (en, stale) = (english("lang/en.json"), |path: &str| {
        Err(Unmade::Stale(path.to_owned()))
    });
    // A text that reads otherwise than it is shown is no new one.
    add("lang/en.json", &ADDED.replace("\"A\"", "\"Other\"")).unwrap();
    for (key, text) in [("a", "A"), ("b", "B"), ("c", "See")] {
        assert_eq!(rig.stored(&en, key).as_deref(), Some(text), "{key}");
    }
    // One that is there since is not written over.
    let other = ADDED.replace("See", "Sea");
    assert_eq!(add("lang/en.json", &other), stale("lang/en.json"));
    assert_eq!(rig.stored(&en, "c").as_deref(), Some("See"));
    for path in ["lang/nl.json", "lang/fr.json"] {
        assert_eq!(add(path, ADDED), stale(path));
    }
    assert_eq!(add("lang/en.json", "{"), Err(Unmade::Failed));
    rig.stop_after(0);
    let more = ADDED.replace("\"c\"", "\"d\"");
    assert_eq!(add("lang/en.json", &more), Err(Unmade::Failed));
}
