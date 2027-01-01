use lunarlight_clock::SystemClock;
use lunarlight_secret::Secret;
use lunarlight_testkit::{FakeKv, answered};
use reef_model::{Key, Locale, Message, Syntax};
use reef_store::{Edit, Held, Queue, Sheets};
use reef_workflow::Sheet;

use super::*;
use crate::testing::{Heard, Hub, TOKEN};
use crate::told::repository;

const EN: &str = "lang/en.json";
const NL: &str = "lang/nl.json";
const ENGLISH: &str = "{\n    \"a\": \"A\",\n    \"b\": \"B\"\n}\n";
const DUTCH: &str = "{\n    \"a\": \"Aap\"\n}\n";

struct Rig {
    hub: Hub,
    kv: Arc<FakeKv>,
    heard: Heard,
    keeping: Keeping<Hub, SystemClock>,
}

fn sheet(path: &str) -> Sheet {
    let locale: Locale = if path == EN { "en" } else { "nl" }.parse().unwrap();
    Sheet {
        path: path.to_owned(),
        locale,
    }
}

impl Rig {
    /// A project of `truth`, with `more` in its `reef.toml`, whose branch has
    /// `files` in `directory`.
    fn of(truth: &str, more: &str, directory: Option<&str>, files: &[(&str, &str)]) -> Self {
        let (hub, heard, kv) = (Hub::holding(files), Heard::default(), Arc::default());
        let text = format!(
            "[project]\nsource = \"en\"\nlocales = [\"nl\"]\nlayer = \"serverless\"\n\
             truth = \"{truth}\"\n[[catalog]]\nformat = \"laravel-json\"\n\
             path = \"lang/{{locale}}.json\"\n{more}"
        );
        let config = reef_config::read("reef.toml", &text).unwrap();
        let api = Some("https://git.example/api/v1");
        let token = Secret::new(TOKEN.to_owned());
        let repository = repository("forgejo", api, "acme/app", token).unwrap();
        let branch = BranchFiles::new(repository.clone(), "translations", hub.clone());
        let mut branch = branch.unwrap().message("Translate").unwrap();
        if let Some(directory) = directory {
            branch = branch.below(&Below::new(directory).unwrap());
        }
        let files = Arc::new(branch);
        let keeping = Keeping {
            branch: Arc::new(Branch::new(Arc::clone(&files), config.clone(), heard.log())),
            config,
            files,
            store: Arc::clone(&kv) as Store,
            space: Space::new("app"),
            publisher: Publisher {
                http: hub.clone(),
                repository,
                base: "translations".to_owned(),
                directory: directory.map(str::to_owned),
            },
            clock: SystemClock,
            log: heard.log(),
        };
        Self {
            hub,
            kv,
            heard,
            keeping,
        }
    }

    fn hybrid() -> Self {
        let files = [(EN, ENGLISH), (NL, DUTCH)];
        Self::of("hybrid", "[publish]\ninto = \"commit\"\n", None, &files)
    }

    /// One in `store` truth, committed straight onto its branch.
    fn store() -> Self {
        let commit = "[publish]\ninto = \"commit\"\ntitle = \"Translate\"\n";
        Self::of("store", commit, None, &[(EN, ENGLISH), (NL, DUTCH)])
    }

    fn run(&self) {
        answered(self.keeping.run()).unwrap();
    }

    fn sheets(&self) -> Sheets<&FakeKv> {
        Sheets::new(&*self.kv, Space::new("app"))
    }

    /// The Dutch the store holds of `key`.
    fn stored(&self, path: &str, key: &str) -> Option<String> {
        let stored = answered(self.sheets().read(&sheet(path))).unwrap();
        let stored = stored.unwrap();
        let held = stored.messages.get(&Key::new(key))?;
        Some(held.message.variants[0].text.clone())
    }

    /// Has somebody write `text` as the Dutch of `key`, in the store.
    fn edits(&self, key: &str, text: &str) {
        self.puts(NL, key, text, None);
    }

    /// The same, of the catalog at `path` and with what is said of it.
    fn puts(&self, path: &str, key: &str, text: &str, said: Option<&str>) {
        let (key, sheet, sheets) = (Key::new(key), sheet(path), self.sheets());
        let stored = answered(sheets.read(&sheet)).unwrap().unwrap();
        let edit = [Edit {
            was: stored.messages.get(&key).cloned(),
            key,
            now: Some(Held {
                message: Message::new(Syntax::Plain, text),
                description: said.map(str::to_owned),
            }),
        }];
        answered(sheets.write(&sheet, &edit)).unwrap().unwrap();
    }

    /// Every commit but the first, by its message.
    fn commits(&self) -> Vec<String> {
        self.hub.messages().split_off(1)
    }

    fn said(&self) -> Vec<String> {
        self.heard.said()
    }
}

#[test]
fn both_sides_of_a_hybrid_project_are_kept_in_step_by_one_commit() {
    let rig = Rig::hybrid();
    rig.run();
    assert_eq!(rig.stored(NL, "a").as_deref(), Some("Aap"));
    let first = rig.commits().len();
    // One edit in the store and one on the branch, each in the other.
    rig.edits("b", "Beer");
    rig.hub.pushes(NL, Some(&DUTCH.replace("Aap", "Gorilla")));
    rig.run();
    assert_eq!(rig.stored(NL, "a").as_deref(), Some("Gorilla"));
    let text = rig.hub.text(NL).unwrap();
    assert!(text.contains("Gorilla") && text.contains("Beer"), "{text}");
    assert_eq!(rig.commits()[first..], ["A push", "Translate"]);
    // In step, the branch is asked where it is, for the listing and for the
    // files, and nothing is read again or committed.
    rig.run();
    let asked = rig.hub.asked();
    rig.run();
    let asked = rig.hub.since(asked);
    assert!(
        asked
            .iter()
            .all(|url| url.ends_with("/branches/translations")),
        "{asked:?}"
    );
    assert_eq!(asked.len(), 2);
    assert_eq!(rig.commits().len(), first + 2);
    assert_eq!(rig.said(), Vec::<String>::new());
}

#[test]
fn an_edit_waits_where_the_branch_moves_or_the_forge_is_away() {
    let rig = Rig::hybrid();
    rig.run();
    rig.edits("a", "Ape");
    rig.hub.racing(NL, &DUTCH.replace('}', "}\n"));
    rig.run();
    assert_eq!(
        rig.said(),
        ["`lang/nl.json` changed on the branch as it was synced; the next sync reads it again"]
    );
    assert!(rig.hub.text(NL).unwrap().contains("Aap"));
    rig.hub.closes();
    rig.run();
    assert!(rig.said()[1].starts_with("an edit was not committed: "));
    rig.hub.falls();
    rig.run();
    assert!(rig.said()[2].starts_with("the branch could not be listed: "));
    assert_eq!(rig.stored(NL, "a").as_deref(), Some("Ape"));
    rig.hub.rises();
    rig.run();
    assert!(rig.hub.text(NL).unwrap().contains("Ape"));
    assert_eq!(rig.stored(NL, "a").as_deref(), Some("Ape"));
    assert_eq!(rig.said().len(), 3);
}

#[test]
fn what_both_sides_changed_waits_for_somebody() {
    let rig = Rig::hybrid();
    rig.run();
    rig.edits("a", "Ape");
    rig.hub.pushes(NL, Some(&DUTCH.replace("Aap", "Gorilla")));
    rig.run();
    let queue = Queue::new(&*rig.kv, Space::new("app"));
    assert_eq!(answered(queue.all()).unwrap().unwrap().queued.len(), 1);
    assert_eq!(rig.stored(NL, "a").as_deref(), Some("Ape"));
    assert!(rig.hub.text(NL).unwrap().contains("Gorilla"));
    // The editor shows it, and the log need not.
    assert_eq!(rig.said(), Vec::<String>::new());
}

#[test]
fn what_is_not_synced_is_said_and_by_no_text_of_it() {
    let rig = Rig::hybrid();
    rig.run();
    rig.hub.pushes(NL, None);
    rig.run();
    let said = rig.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("`lang/nl.json` (nl) is not synced: its file is gone"),
        "{said:?}"
    );
    // A message its format cannot hold is left, and named.
    let rig = Rig::hybrid();
    rig.run();
    rig.puts(NL, "b", "Beer", Some("An animal."));
    rig.run();
    let said = rig.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("`b` of `lang/nl.json` is left as it is: "),
        "{said:?}"
    );
}

#[test]
fn what_is_edited_on_the_branch_is_brought_by_a_pull_request() {
    for truth in ["files", "hybrid"] {
        let rig = Rig::of(truth, "", None, &[(EN, ENGLISH), (NL, DUTCH)]);
        rig.hub.bases(Some("main"), Some(1));
        rig.run();
        let said = rig.said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with("the branch has no pull request: "),
            "{said:?}"
        );
        rig.hub.opens();
        rig.run();
        rig.run();
        // The second finds it open.
        assert_eq!(rig.hub.made().len(), 2);
        assert_eq!(rig.said().len(), 1);
        // In `files` truth there is no store to fill.
        assert_eq!(rig.stored(NL, "a").is_some(), truth == "hybrid");
    }
}

#[test]
fn a_sync_of_many_files_is_committed_some_at_a_time() {
    let names: Vec<String> = (0..60).map(|at| format!("lang/en/{at:02}.json")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "{}")).collect();
    let mut rig = Rig::of("hybrid", "", None, &files);
    let text = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"hybrid\"\n\
                layer = \"serverless\"\n[publish]\ninto = \"commit\"\n[[catalog]]\nformat = \"laravel-json\"\n\
                path = \"lang/{locale}/*.json\"\n";
    rig.keeping.config = reef_config::read("reef.toml", text).unwrap();
    for name in &names {
        let text = b"{\"a\": \"A\"}";
        rig.hub
            .pushes(name, Some(std::str::from_utf8(text).unwrap()));
    }
    rig.run();
    let before = rig.commits().len();
    for name in &names {
        rig.puts(&name.replace("/en/", "/nl/"), "a", "Aap", None);
    }
    rig.run();
    assert_eq!(rig.said(), Vec::<String>::new());
    let made = rig.commits().len() - before;
    assert!((2..=3).contains(&made), "{made}");
    for name in &names {
        let text = rig.hub.text(&name.replace("/en/", "/nl/")).unwrap();
        assert!(text.contains("Aap"), "{text}");
    }
    rig.run();
    assert_eq!(rig.commits().len() - before, made);
}

#[test]
fn a_store_takes_what_the_branch_has_and_is_published_into_it() {
    let rig = Rig::store();
    rig.run();
    assert_eq!(rig.stored(EN, "b").as_deref(), Some("B"));
    assert_eq!(rig.stored(NL, "a").as_deref(), Some("Aap"));
    // The branch says it all already, so nothing is committed.
    assert_eq!(rig.commits(), Vec::<String>::new());
    rig.edits("a", "Ape");
    rig.edits("b", "Beer");
    rig.hub
        .pushes(EN, Some(&ENGLISH.replace("\"A\"", "\"An ape\"")));
    rig.run();
    assert_eq!(rig.stored(EN, "a").as_deref(), Some("An ape"));
    let text = rig.hub.text(NL).unwrap();
    assert_eq!(text, "{\n    \"a\": \"Ape\",\n    \"b\": \"Beer\"\n}\n");
    assert_eq!(rig.commits(), ["A push", "Translate"]);
    rig.run();
    assert_eq!(rig.commits().len(), 2);
    assert_eq!(rig.said(), Vec::<String>::new());
}

#[test]
fn a_store_is_published_below_the_directory_of_its_project() {
    let (en, nl) = (format!("web/{EN}"), format!("web/{NL}"));
    let files = [(en.as_str(), ENGLISH), (nl.as_str(), DUTCH)];
    let commit = "[publish]\ninto = \"commit\"\n";
    let rig = Rig::of("store", commit, Some("web"), &files);
    rig.run();
    rig.edits("a", "Ape");
    rig.run();
    assert!(rig.hub.text(&nl).unwrap().contains("Ape"));
    assert_eq!(rig.hub.text(NL), None);
    assert_eq!(rig.said(), Vec::<String>::new());
}

#[test]
fn a_pull_request_is_kept_by_the_account_the_token_is_of() {
    let rig = Rig::of("store", "", None, &[(EN, ENGLISH), (NL, DUTCH)]);
    rig.run();
    rig.edits("a", "Ape");
    rig.run();
    let said = rig.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0]
            .starts_with("the store is not published: the forge does not say whose the token is: "),
        "{said:?}"
    );
    assert_eq!(rig.hub.made(), []);
    rig.hub.knows("reef-bot");
    rig.run();
    // The branch of the pull request is asked for, from this one.
    let made = rig.hub.made();
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(made[0].0, "/branches");
    assert_eq!(made[0].1["new_branch_name"], "reef/translations");
    assert_eq!(rig.commits(), Vec::<String>::new());
    assert!(rig.said()[1].starts_with("the store is not published: the forge did not take it: "));
}

#[test]
fn what_is_not_imported_or_published_is_said() {
    let rig = Rig::store();
    rig.hub.pushes(NL, Some("{"));
    rig.run();
    let said = rig.said();
    assert!(
        said[0].starts_with("`lang/nl.json` (nl) is not imported: "),
        "{said:?}"
    );
    // What the store holds of it cannot be written into a file that does not read.
    rig.edits("a", "Ape");
    rig.run();
    let said = rig.said();
    assert!(
        said.last()
            .unwrap()
            .starts_with("the store is not published: "),
        "{said:?}"
    );
    // Two branches each moved one: git merged them by keeping both.
    let rig = Rig::store();
    let line = |state: &str| format!("{{\"key\":\"a\",\"state\":\"{state}\"}}\n\n");
    let twice = format!("{}{}", line("machine"), line("reviewed"));
    rig.hub
        .pushes(".reef/state/nl/lang/nl.json.jsonl", Some(&twice));
    rig.run();
    let said = rig.said();
    assert!(
        said[0].starts_with("not imported of `lang/nl.json`: "),
        "{said:?}"
    );
}

#[test]
fn a_store_that_is_away_is_said_and_nothing_is_committed() {
    let rig = Rig::store();
    rig.run();
    let away = lunarlight_store::StoreError::unavailable("no answer");
    rig.kv.fail_next(away);
    rig.run();
    let said = rig.said();
    assert!(said[0].contains("no answer"), "{said:?}");
    assert_eq!(rig.commits(), Vec::<String>::new());
}
