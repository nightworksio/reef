//! `hybrid` truth: the files and the store, brought together.

use lunarlight_files::{FilesError, FilesErrorKind, Kept};
use lunarlight_store::StoreError;
use lunarlight_testkit::{Fails, FakeClock, answered};
use reef_model::{Fingerprint, Key, State, When};
use reef_store::merge::Side;
use reef_store::{Choice, Conflict, Held, Kind, Settled, SyncedSheet, Unchosen, View, import};
use reef_workflow::{By, Conflict as Standings, Ledger as _, Sheet, Standing};

use crate::rig::{Rig, below, dutch, english, entry, of, put, space};
use crate::{held, standing};

const NL: &str = "lang/nl.json";
const EN: &str = "{\n    \"a\": \"A\",\n    \"b\": \"B\"\n}\n";
const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

fn some(texts: [Option<&str>; 3]) -> [Option<String>; 3] {
    texts.map(|text| text.map(str::to_owned))
}

/// A project synced once, whose `a` is `Aap` on both sides.
fn synced() -> (Rig, Sheet) {
    let rig = Rig::json(EN, "{\n    \"a\": \"Aap\"\n}\n");
    rig.settle();
    (rig, dutch(NL))
}

/// The same, where the file now says `Kat` of `a` and the store `Hond`.
fn apart() -> (Rig, Sheet) {
    let (rig, nl) = synced();
    rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
    rig.store(&nl, "a", Some(held("Hond")));
    let synced = rig.sync();
    assert!(!synced.is_settled());
    (rig, nl)
}

#[test]
fn each_side_gets_what_the_other_has() {
    let rig = Rig::json(EN, "{\n    \"a\": \"Aap\"\n}\n");
    let nl = dutch(NL);
    rig.store(&nl, "b", Some(held("Beer")));
    let machine = of("Beer", standing("machine", 3));
    rig.move_store(&nl, "b", Some(&machine));

    // Looked at first, and nothing is written.
    let before = rig.all();
    let looked = rig.run(true);
    assert_eq!(rig.all(), before);

    let synced = rig.sync();
    assert_eq!(looked, synced);
    let of_nl = &synced.sheets[1];
    assert_eq!(of_nl.to_store, [Key::new("a")]);
    assert_eq!(of_nl.to_file, [Key::new("b")]);
    assert_eq!(synced.sheets[0].to_store.len(), 2);
    let text = "{\n    \"a\": \"Aap\",\n    \"b\": \"Beer\"\n}\n";
    assert_eq!(rig.text(NL).as_deref(), Some(text));
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Aap"));
    assert_eq!(
        rig.stored(&english("lang/en.json"), "b").as_deref(),
        Some("B")
    );
    assert_eq!(rig.stand(&nl, "b"), [Some(machine.clone()), Some(machine)]);
    // Nobody recorded where `a` stands, and a sync makes up no record.
    assert_eq!(rig.stand(&nl, "a"), [None, None]);

    let after = rig.all();
    let again = rig.sync();
    assert!(
        again
            .sheets
            .iter()
            .all(reef_store::SyncedSheet::is_unchanged)
    );
    assert_eq!(rig.all(), after);
}

#[test]
fn a_change_on_one_side_is_brought_to_the_other() {
    let (rig, nl) = synced();
    rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
    rig.settle();
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Kat"));
    rig.store(&nl, "a", Some(held("Hond")));
    rig.settle();
    assert_eq!(rig.text(NL).unwrap(), "{\n    \"a\": \"Hond\"\n}\n");
    // Taken out in the store, with its record.
    let machine = of("Hond", standing("machine", 3));
    rig.move_store(&nl, "a", Some(&machine));
    rig.settle();
    assert_eq!(rig.stand(&nl, "a")[1], Some(machine));
    rig.store(&nl, "a", None);
    rig.settle();
    assert!(!rig.text(NL).unwrap().contains("Hond"));
    assert_eq!(rig.stand(&nl, "a"), [None, None]);
    // The last message of a sheet takes its base along.
    assert!(!rig.all().keys().any(|key| key.contains("|base|nl|")));
}

#[test]
fn a_message_both_changed_waits_with_its_three_sides() {
    let (rig, nl) = apart();
    assert_eq!(rig.sides(), some([Some("Aap"), Some("Kat"), Some("Hond")]));
    assert!(rig.text(NL).unwrap().contains("Kat"));
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Hond"));

    // Found again it is the same, and nothing is written of it. What else
    // changed is not held up.
    let queued = rig.all();
    rig.stop_after(0);
    assert_eq!(rig.sync().failed, []);
    rig.stop_after(usize::MAX);
    assert_eq!(rig.all(), queued);
    rig.store(&nl, "b", Some(held("Beer")));
    rig.sync();
    assert!(rig.text(NL).unwrap().contains("Beer"));
    assert_eq!(rig.sides(), some([Some("Aap"), Some("Kat"), Some("Hond")]));

    // The sides changed again, and the queue shows them as they are now.
    rig.store(&nl, "a", None);
    rig.sync();
    assert_eq!(rig.sides(), some([Some("Aap"), Some("Kat"), None]));

    // Both came to the same by themselves, and it leaves the queue.
    rig.store(&nl, "a", Some(held("Kat")));
    rig.settle();
    assert_eq!(rig.queued(), []);
}

#[test]
fn what_someone_chose_is_written_to_both_sides() {
    let approved = of("Vos", standing("approved", 9));
    let new = Choice::Message(Box::new((Some(held("Vos")), Some(approved))));
    let cases = [
        (Choice::Side(Side::File), Some("Kat")),
        (Choice::Side(Side::Store), Some("Hond")),
        (Choice::Side(Side::Base), Some("Aap")),
        (new, Some("Vos")),
        (Choice::Message(Box::default()), None),
    ];
    for (choice, says) in cases {
        let (rig, nl) = apart();
        let seen = rig.queued().remove(0);
        assert_eq!(rig.choose(&seen, choice.clone()), Ok(Settled::Done));
        assert_eq!(rig.queued(), []);
        rig.settle();
        assert_eq!(rig.stored(&nl, "a").as_deref(), says, "{choice:?}");
        let text = rig.text(NL).unwrap();
        assert_eq!(text.contains("\"a\""), says.is_some(), "{text}");
        assert!(text.contains(says.unwrap_or_default()), "{text}");
        let approved = says == Some("Vos");
        assert_eq!(rig.stand(&nl, "a").map(|one| one.is_some()), [approved; 2]);
    }
}

#[test]
fn a_message_written_anew_takes_the_place_of_one_with_a_record() {
    let (rig, nl) = synced();
    let stands = |text: &str| of(text, standing("machine", 3));
    rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
    rig.move_file(&nl, "a", Some(&stands("Kat")));
    rig.store(&nl, "a", Some(held("Hond")));
    rig.move_store(&nl, "a", Some(&stands("Hond")));
    rig.sync();
    let seen = rig.queued().remove(0);
    let vos = Choice::Message(Box::new((Some(held("Vos")), Some(stands("Vos")))));
    assert_eq!(rig.choose(&seen, vos), Ok(Settled::Done));
    rig.settle();
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Vos"));
    assert_eq!(
        rig.stand(&nl, "a"),
        [Some(stands("Vos")), Some(stands("Vos"))]
    );
}

#[test]
fn a_choice_overwrites_nothing_it_did_not_see() {
    // The file changed again: in conflict again, with nothing lost.
    let (rig, _) = apart();
    let seen = rig.queued().remove(0);
    rig.write(NL, "{\n    \"a\": \"Koe\"\n}\n");
    rig.choose(&seen, Choice::Side(Side::Store)).unwrap();
    rig.sync();
    assert_eq!(rig.sides(), some([Some("Kat"), Some("Koe"), Some("Hond")]));
    // What was seen is of another base now.
    let old = rig.choose(&seen, Choice::Side(Side::Store));
    assert_eq!(old, Err(Unchosen::Moved));
    assert_eq!(
        Unchosen::Moved.to_string(),
        "it moved since it was seen; sync, and look at it again"
    );

    // The store changed its text, or where it stands.
    let (rig, nl) = apart();
    let seen = rig.queued().remove(0);
    rig.store(&nl, "a", Some(held("Koe")));
    let message = || Choice::Message(Box::new((Some(held("Vos")), None)));
    assert_eq!(rig.choose(&seen, message()), Err(Unchosen::Moved));
    rig.sync();
    assert_eq!(rig.sides(), some([None, Some("Kat"), Some("Koe")]));
    let seen = rig.queued().remove(0);
    rig.move_store(&nl, "a", Some(&standing("approved", 4)));
    assert_eq!(rig.choose(&seen, message()), Err(Unchosen::Moved));

    // The store is out of reach, or its record is no record.
    let (rig, nl) = apart();
    let seen = rig.queued().remove(0);
    rig.stop_after(0);
    let away = rig.choose(&seen, message()).unwrap_err().to_string();
    assert!(away.contains("it was stopped"), "{away}");
    rig.stop_after(1);
    let away = rig.choose(&seen, message()).unwrap_err().to_string();
    assert!(away.contains("it was stopped"), "{away}");
    rig.stop_after(9);
    rig.sync();
    let seen = rig.queued().remove(0);
    rig.damage(Kind::Ledger, &nl, b"{");
    let error = rig.choose(&seen, message()).unwrap_err();
    assert!(matches!(&error, Unchosen::Unwritten(_)), "{error:?}");
    let error: &dyn std::error::Error = &error;
    assert!(error.source().is_none());
}

#[test]
fn where_a_message_stands_moves_with_it() {
    let (rig, nl) = synced();
    let machine = of("Aap", standing("machine", 3));
    rig.move_file(&nl, "a", Some(&machine));
    let moved = rig.sync().sheets.remove(1);
    assert_eq!(
        (moved.to_store, moved.to_file),
        (vec![Key::new("a")], vec![])
    );
    assert_eq!(rig.stand(&nl, "a")[0], Some(machine.clone()));
    let approved = of("Aap", standing("approved", 5));
    rig.move_store(&nl, "a", Some(&approved));
    let moved = rig.sync().sheets.remove(1);
    assert_eq!(
        (moved.to_store, moved.to_file),
        (vec![], vec![Key::new("a")])
    );
    assert_eq!(rig.stand(&nl, "a")[1], Some(approved.clone()));

    // A record that was lost is given again, and never taken away alone.
    rig.move_file(&nl, "a", None);
    rig.settle();
    assert_eq!(
        rig.stand(&nl, "a"),
        [Some(approved.clone()), Some(approved)]
    );

    // Moved apart, it waits for someone, saying the same on both sides.
    let reviewed = of("Aap", standing("reviewed", 6));
    rig.move_file(&nl, "a", Some(&reviewed));
    rig.move_store(&nl, "a", Some(&machine));
    let conflicts = rig.sync().sheets.remove(1).conflicts;
    assert_eq!(
        conflicts[0].to_string(),
        "`a` says the same, and stands at `reviewed` by the file and at `machine` by the store"
    );
    let seen = rig.queued().remove(0);
    rig.choose(&seen, Choice::Side(Side::File)).unwrap();
    rig.settle();
    assert_eq!(
        rig.stand(&nl, "a"),
        [Some(reviewed.clone()), Some(reviewed)]
    );
}

#[test]
fn a_text_changed_on_one_side_and_moved_on_the_other_is_a_conflict() {
    for in_file in [true, false] {
        let (rig, nl) = synced();
        let approved = of("Aap", standing("approved", 5));
        if in_file {
            rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
            rig.move_store(&nl, "a", Some(&approved));
        } else {
            rig.store(&nl, "a", Some(held("Kat")));
            rig.move_file(&nl, "a", Some(&approved));
        }
        rig.sync();
        let (file, store) = if in_file {
            ("Kat", "Aap")
        } else {
            ("Aap", "Kat")
        };
        assert_eq!(rig.sides(), some([Some("Aap"), Some(file), Some(store)]));
    }
}

#[test]
fn a_move_of_reefs_own_gives_way_to_a_change() {
    let outdated = Standing {
        by: Some(By::Reef),
        ..of("Aap", standing("outdated", 5))
    };
    let kat = of("Kat", standing("machine", 7));
    let (rig, nl) = synced();
    rig.move_store(&nl, "a", Some(&outdated));
    rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
    rig.move_file(&nl, "a", Some(&kat));
    rig.settle();
    assert_eq!(rig.stand(&nl, "a"), [Some(kat.clone()), Some(kat.clone())]);

    let (rig, nl) = synced();
    rig.move_file(&nl, "a", Some(&outdated));
    rig.store(&nl, "a", Some(held("Kat")));
    rig.move_store(&nl, "a", Some(&kat));
    rig.settle();
    assert_eq!(rig.stand(&nl, "a"), [Some(kat.clone()), Some(kat)]);

    // The other side's text changed alone, or moved alone.
    let (rig, nl) = synced();
    rig.move_store(&nl, "a", Some(&outdated));
    rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
    rig.settle();
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Kat"));
    let (rig, nl) = synced();
    let approved = of("Aap", standing("approved", 7));
    rig.move_file(&nl, "a", Some(&outdated));
    rig.move_store(&nl, "a", Some(&approved));
    rig.settle();
    assert_eq!(
        rig.stand(&nl, "a"),
        [Some(approved.clone()), Some(approved)]
    );

    // Alone, it is a move like any other.
    let (rig, nl) = synced();
    rig.move_file(&nl, "a", Some(&outdated));
    rig.settle();
    assert_eq!(rig.stand(&nl, "a")[0], Some(outdated));
}

/// A PO file whose one message `Hello` is `text`, after `flags`.
fn po(flags: &str, text: &str) -> String {
    format!(
        "msgid \"\"\nmsgstr \"\"\n\"Language: nl\\n\"\n\n#: a.c:3\n{flags}msgid \"Hello\"\nmsgstr \"{text}\"\n"
    )
}

#[test]
fn a_message_its_format_refuses_is_named_with_why() {
    let (rig, nl) = synced();
    let mut plural = held("Beren");
    let other = plural.message.variants[0].clone();
    plural.message.variants[0].when = vec![When::Plural("one".to_owned())];
    plural.message.variants.push(other);
    rig.store(&nl, "b", Some(plural));
    let synced = rig.sync();
    let (key, why) = &synced.sheets[1].unwritten[0];
    assert_eq!(key.as_str(), "b");
    assert!(why.starts_with("`b` cannot be written: "), "{why}");
}

/// The path of the documents of a project, each translated into the directory
/// of its language.
const DOCS: &str = "docs/*.md\"\nlayout = \"directory";

const PO: &str = "po/nl.po";

/// A PO project whose Dutch is `text`, and is not synced yet.
fn gettext(text: &str) -> Rig {
    let english = po("", "Hello").replace("nl", "en");
    let files = [("po/en.po", english.as_str()), (PO, text)];
    Rig::new("po", "po/{locale}.po", &files)
}

#[test]
fn a_file_that_writes_states_is_given_the_stores_and_heard_on_its_own() {
    let rig = gettext(&po("#, fuzzy\n", "Hallo"));
    let nl = dutch(PO);
    rig.settle();
    // Its state is recorded as the file says, on both sides.
    let [store, file] = rig.stand(&nl, "Hello");
    assert_eq!(store, file);
    assert_eq!(store.unwrap().state.as_str(), "machine");
    // A source is written, and stands nowhere.
    assert!(!rig.files.paths().iter().any(|path| path.contains("/en/")));

    // Approved in the store, it is fuzzy no more, and nothing else moves.
    let approved = of("Hallo", standing("approved", 5));
    rig.move_store(&nl, "Hello", Some(&approved));
    rig.settle();
    assert_eq!(rig.text(PO).unwrap(), po("", "Hallo"));
    assert_eq!(rig.stand(&nl, "Hello")[1], Some(approved.clone()));

    // Made fuzzy in the file, which its record does not say: someone chooses,
    // and neither side is touched.
    rig.write(PO, &po("#, fuzzy\n", "Hallo"));
    rig.sync();
    // Found again, it is the same.
    let waiting = rig.all();
    rig.stop_after(0);
    assert_eq!(rig.sync().failed, []);
    rig.stop_after(usize::MAX);
    assert_eq!(rig.all(), waiting);
    let queued = rig.queued().remove(0);
    assert!(
        matches!(
            &queued.conflict,
            Conflict::State(Standings::Disagree { .. })
        ),
        "{queued:?}"
    );
    assert_eq!(
        rig.stand(&nl, "Hello"),
        [Some(approved.clone()), Some(approved.clone())]
    );
    assert_eq!(rig.text(PO).unwrap(), po("#, fuzzy\n", "Hallo"));
    let mismatch = rig.choose(&queued, Choice::Side(Side::File));
    assert_eq!(mismatch, Err(Unchosen::Mismatch));
    assert!(
        Unchosen::Mismatch
            .to_string()
            .contains("is settled with a standing")
    );

    // Settled as a move in the files is, it goes on from there.
    let machine = of("Hallo", standing("machine", 7));
    let change = queued.stand(machine.clone()).unwrap();
    answered(rig.sidecars().write(&nl, &[change]))
        .unwrap()
        .unwrap();
    rig.settle();
    assert_eq!(rig.queued(), []);
    assert_eq!(rig.stand(&nl, "Hello")[0], Some(machine));
}

#[test]
fn a_file_silent_on_a_text_is_told_where_the_store_moved_it() {
    let units = |state: &str| {
        format!(
            "<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\
             <file original=\"a\" source-language=\"en\" target-language=\"nl\" datatype=\"plaintext\">\
             <body><trans-unit id=\"a\"><source>Bear</source><target{state}>Beer</target></trans-unit>\
             </body></file></xliff>\n"
        )
    };
    let english = units("")
        .replace("<target>Beer</target>", "")
        .replace("target-language=\"nl\" ", "");
    let files = [
        ("l10n/en.xlf", english.as_str()),
        ("l10n/nl.xlf", &units("")),
    ];
    let rig = Rig::new("xliff", "l10n/{locale}.xlf", &files);
    let nl = dutch("l10n/nl.xlf");
    rig.settle();
    assert_eq!(rig.text("l10n/nl.xlf").unwrap(), units(""));
    rig.move_store(&nl, "a", Some(&of("Beer", standing("machine", 5))));
    rig.settle();
    let told = units(" state=\"translated\"");
    assert_eq!(rig.text("l10n/nl.xlf").unwrap(), told);
    rig.settle();
    assert_eq!(rig.text("l10n/nl.xlf").unwrap(), told);

    // One nobody moved is left as it is.
    let rig = Rig::new("xliff", "l10n/{locale}.xlf", &files);
    let machine = of("Beer", standing("machine", 5));
    rig.move_file(&nl, "a", Some(&machine));
    rig.settle();
    assert_eq!(rig.stand(&nl, "a")[0], Some(machine));
    assert_eq!(rig.text("l10n/nl.xlf").unwrap(), units(""));
}

#[test]
fn a_state_a_file_is_believed_on_is_followed() {
    let mut rig = gettext(&po("", "Hallo"));
    let believed = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n[[catalog]]\nformat = \"po\"\n\
                    path = \"po/{locale}.po\"\n\n[state.authority]\npo = \"file\"\n";
    rig.config = reef_config::read("reef.toml", believed).unwrap();
    rig.settle();
    rig.write(PO, &po("#, fuzzy\n", "Hallo"));
    rig.settle();
    let states = rig.stand(&dutch(PO), "Hello").map(|one| one.unwrap().state);
    assert_eq!(states.each_ref().map(State::as_str), ["machine"; 2]);
}

#[test]
fn a_file_written_before_its_sidecar_is_not_a_move_of_its_own() {
    let rig = gettext(&po("#, fuzzy\n", "Hallo"));
    let nl = dutch(PO);
    rig.settle();
    let approved = of("Hallo", standing("approved", 5));
    rig.move_store(&nl, "Hello", Some(&approved));
    let refused = FilesError::new(FilesErrorKind::Refused, &below("x"), "no");
    let sidecar = below(".reef/state/nl/po/nl.po.jsonl");
    rig.files.fail_writes(&sidecar, Fails::Once, refused);
    let stopped = rig.sync();
    assert_eq!(stopped.failed.len(), 1);
    assert_eq!(rig.text(PO).unwrap(), po("", "Hallo"));
    rig.settle();
    assert_eq!(rig.stand(&nl, "Hello")[1], Some(approved));
}

#[test]
fn a_text_nothing_is_recorded_of_is_not_approved_by_being_written() {
    let empty = "msgid \"\"\nmsgstr \"\"\n\"Language: nl\\n\"\n\n#. A greeting\nmsgid \"Hello\"\nmsgstr \"\"\n";
    let rig = gettext(empty);
    let nl = dutch(PO);
    rig.store(&nl, "Hello", Some(held("Hallo")));
    rig.settle();
    let states = rig.stand(&nl, "Hello").map(|one| one.unwrap().state);
    assert_eq!(states.each_ref().map(State::as_str), ["machine"; 2]);
    assert!(rig.text(PO).unwrap().contains("#, fuzzy\n"));
    let after = rig.all();
    rig.settle();
    assert_eq!(rig.all(), after);

    // Nor by the approval of the text before it.
    let approved = of("Hallo", standing("approved", 5));
    rig.move_store(&nl, "Hello", Some(&approved));
    rig.settle();
    assert!(!rig.text(PO).unwrap().contains("fuzzy"));
    rig.store(&nl, "Hello", Some(held("Hoi")));
    rig.settle();
    assert!(rig.text(PO).unwrap().contains("#, fuzzy\n"));
    let stands = rig.stand(&nl, "Hello").map(Option::unwrap);
    assert_eq!(
        stands.each_ref().map(|one| one.state.as_str()),
        ["machine"; 2]
    );
    let hoi = of("Hoi", standing("machine", 1)).text;
    assert!(
        stands
            .iter()
            .all(|one| one.text == hoi && one.fingerprint.is_some() && one.at.is_some())
    );

    // What describes it goes with it.
    let rig = gettext(empty);
    let described = Held {
        description: Some("A greeting".to_owned()),
        ..held("Hallo")
    };
    rig.store(&nl, "Hello", Some(described));
    rig.settle();
    assert!(rig.text(PO).unwrap().contains("msgstr \"Hallo\""));

    // One the file has already is as the file says.
    let rig = gettext(&po("", "Hallo"));
    rig.store(&nl, "Hello", Some(held("Hallo")));
    rig.settle();
    let states = rig.stand(&nl, "Hello").map(|one| one.unwrap().state);
    assert_eq!(states.each_ref().map(State::as_str), ["approved"; 2]);
}

#[test]
fn a_key_two_branches_moved_waits_and_so_does_the_store() {
    let (rig, nl) = synced();
    let (one, other) = (standing("machine", 1), standing("reviewed", 2));
    let lines = [&one, &other].map(|one| reef_workflow::sidecar::encode(&Key::new("a"), one));
    rig.write(SIDECAR, &format!("{}\n\n{}\n", lines[0], lines[1]));
    rig.store(&nl, "a", Some(held("Kat")));
    rig.sync();
    let queued = rig.queued().remove(0);
    assert!(
        matches!(&queued.conflict, Conflict::State(Standings::Twice { kept, .. }) if kept.len() == 2)
    );
    assert!(rig.text(NL).unwrap().contains("Aap"));

    // In the store it is no conflict git made, and nobody's to read past.
    let (rig, nl) = synced();
    let twice = format!("{}\n\n{}\n", lines[0], lines[1]);
    rig.damage(Kind::Ledger, &nl, twice.as_bytes());
    let failed = rig.sync().failed;
    assert!(
        failed[0].1.contains("holds `a` more than once"),
        "{failed:?}"
    );
}

#[test]
fn a_message_its_file_cannot_hold_is_left_and_holds_up_no_other() {
    let (rig, nl) = synced();
    // JSON has no place for a description.
    let described = Held {
        description: Some("A bear".to_owned()),
        ..held("Beer")
    };
    rig.store(&nl, "b", Some(described));
    rig.store(&nl, "a", Some(held("Kat")));
    for _ in 0..2 {
        let synced = rig.sync();
        assert!(!synced.is_settled());
        let (key, why) = &synced.sheets[1].unwritten[0];
        assert_eq!(key.as_str(), "b");
        assert_eq!(why, "its file would not read back as the store has it");
        assert_eq!(rig.text(NL).unwrap(), "{\n    \"a\": \"Kat\"\n}\n");
        assert_eq!(rig.stored(&nl, "b").as_deref(), Some("Beer"));
    }
}

#[test]
fn a_file_that_is_not_there_yet_is_made() {
    let files = [("lang/en.json", EN)];
    let rig = Rig::new("laravel-json", "lang/{locale}.json", &files);
    rig.settle();
    assert_eq!(rig.text(NL), None);
    rig.store(&dutch(NL), "a", Some(held("Aap")));
    rig.settle();
    assert!(rig.text(NL).unwrap().contains("\"a\": \"Aap\""));
}

#[test]
fn a_new_document_copies_what_is_not_translated_and_says_so() {
    let source = "# Hello\n\nThe first.\n\nThe second.\n";
    let files = [("docs/a.md", source)];
    let rig = Rig::new("markdown", DOCS, &files);
    rig.settle();
    let path = "docs/nl/a.md";
    let nl = dutch(path);
    let sheets = reef_store::Sheets::new(rig.kv.kv.as_ref(), crate::rig::space());
    let english = answered(sheets.read(&english("docs/a.md")))
        .unwrap()
        .unwrap();
    let said = |text: &str| {
        let mut found = english.messages.iter();
        let found = found.find(|(_, held)| held.message.variants[0].text == text);
        let (key, held) = found.unwrap();
        (key.as_str().to_owned(), held.clone())
    };
    let translated = |text: &str, to: &str| {
        let (key, mut held) = said(text);
        held.message.variants[0].text = to.to_owned();
        (key, held)
    };
    let (key, held) = translated("The first.", "De eerste.");
    rig.store(&nl, &key, Some(held));
    rig.settle();
    let text = rig.text(path).unwrap();
    assert_eq!(text, source.replace("The first.", "De eerste."));
    let (copied, _) = said("The second.");
    let record = rig.stand(&nl, &copied);
    let copy = Fingerprint::of(&entry(&copied, "The second."));
    assert_eq!(record, [None, Some(Standing::copied(copy))]);
    assert_eq!(rig.stored(&nl, &copied), None);

    // Translated by hand in the file, it is a translation and no copy.
    let by_hand = Rig::new("markdown", DOCS, &files);
    by_hand.settle();
    let (key, held) = translated("The first.", "De eerste.");
    by_hand.store(&nl, &key, Some(held));
    by_hand.settle();
    let text = by_hand.text(path).unwrap();
    by_hand.write(path, &text.replace("The second.", "De tweede."));
    by_hand.settle();
    assert_eq!(by_hand.stored(&nl, &copied).as_deref(), Some("De tweede."));
    assert_eq!(by_hand.stand(&nl, &copied), [None, None]);

    // Translated since, in the store, it takes the place of the copy.
    let (key, held) = translated("The second.", "De tweede.");
    rig.store(&nl, &key, Some(held));
    rig.settle();
    assert!(rig.text(path).unwrap().contains("De tweede."));
    assert_eq!(rig.stand(&nl, &copied), [None, None]);
    let after = rig.all();
    rig.settle();
    assert_eq!(rig.all(), after);
}

#[test]
fn a_new_document_that_is_stopped_leaves_no_copy_to_be_read_as_a_translation() {
    let path = "docs/nl/a.md";
    for stopped in [path, ".reef/state/nl/docs/nl/a.md.jsonl"] {
        let source = "The first.\n\nThe second.\n";
        let rig = Rig::new("markdown", DOCS, &[("docs/a.md", source)]);
        rig.settle();
        let sheets = reef_store::Sheets::new(rig.kv.kv.as_ref(), crate::rig::space());
        let english = answered(sheets.read(&english("docs/a.md")))
            .unwrap()
            .unwrap();
        let (key, held) = english.messages.iter().next().unwrap();
        let mut held = held.clone();
        held.message.variants[0].text = "De eerste.".to_owned();
        rig.store(&dutch(path), key.as_str(), Some(held));
        let refused = FilesError::new(FilesErrorKind::Refused, &below("x"), "no");
        rig.files.fail_writes(&below(stopped), Fails::Once, refused);
        assert_eq!(rig.sync().failed.len(), 1);
        assert_eq!(rig.text(path), None);
        rig.settle();
        assert_eq!(rig.text(path).unwrap(), "De eerste.\n\nThe second.\n");
        let stored = answered(sheets.read(&dutch(path))).unwrap().unwrap();
        assert_eq!(stored.messages.len(), 1);
    }
}

/// Why the Dutch of `rig` is not synced.
fn why(rig: &Rig) -> String {
    let failed = rig.sync().failed;
    assert_eq!(failed.len(), 1, "{failed:?}");
    failed[0].1.clone()
}

#[test]
fn a_sheet_that_cannot_be_read_is_said_so_and_left() {
    let (rig, nl) = synced();
    rig.files.take_away(&below(NL)).unwrap();
    assert!(why(&rig).starts_with("its file is gone, and that is not read as"));
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Aap"));

    rig.write(NL, "{");
    assert!(why(&rig).starts_with("it cannot be read: line 1"));
    let latin = lunarlight_files::Kept::SHARED;
    rig.files.hold_file(&below(NL), b"\xff", latin).unwrap();
    assert_eq!(why(&rig), "it is not UTF-8 text, which is all Reef writes");
    rig.write(NL, "{}");
    rig.write(SIDECAR, "{");
    assert!(why(&rig).contains("this is not a record"));
    rig.files.take_away(&below(SIDECAR)).unwrap();
    rig.damage(Kind::Ledger, &nl, b"{");
    assert!(why(&rig).contains("this is not a record"));
    let (rig, nl) = synced();
    for damaged in [&b"{"[..], br#"{"sheet":{"messages":[]},"standings":"{"}"#] {
        rig.damage(Kind::Base, &nl, damaged);
        assert!(why(&rig).contains("not"), "{}", why(&rig));
    }

    // Without its source, what it translates is not known.
    let (rig, _) = synced();
    rig.write("lang/en.json", "{");
    assert!(why(&rig).ends_with("; its translations are not synced either"));
    // A name that is no path here is not reached.
    let odd = Rig::new("icu-json", "*/{locale}.json", &[]);
    let paths = ["a\\b/en.json".to_owned()];
    let clock = lunarlight_testkit::FakeClock::default();
    let out = answered(odd.hybrid().sync(&paths, &clock, false)).unwrap();
    assert_eq!(out.failed.len(), 1);
}

#[test]
fn a_catalog_that_does_not_read_holds_up_no_other_and_a_store_away_does() {
    let files = [("lang/a/en.json", "{"), ("lang/b/en.json", EN)];
    let rig = Rig::new("laravel-json", "lang/*/{locale}.json", &files);
    let synced = rig.sync();
    assert_eq!(
        (synced.sheets.len(), synced.failed.len()),
        (2, 1),
        "{synced:?}"
    );
    rig.write("lang/a/en.json", EN);
    rig.kv.kv.fail_next(StoreError::unavailable("no answer"));
    let stopped = rig.sync();
    assert_eq!(
        (stopped.sheets.len(), stopped.failed.len()),
        (0, 1),
        "{stopped:?}"
    );
}

#[test]
fn what_came_of_a_sheet_is_nothing_only_where_nothing_did() {
    let (rig, _) = synced();
    let same = rig.sync().sheets.remove(1);
    assert!(same.is_unchanged());
    let a = || vec![Key::new("a")];
    let to_file = SyncedSheet {
        to_file: a(),
        ..same.clone()
    };
    let to_store = SyncedSheet {
        to_store: a(),
        ..same.clone()
    };
    let unwritten = SyncedSheet {
        unwritten: vec![(Key::new("a"), String::new())],
        ..same
    };
    for changed in [to_file, to_store, unwritten] {
        assert!(!changed.is_unchanged(), "{changed:?}");
    }
}

#[test]
fn a_store_out_of_reach_stops_the_sync() {
    let (rig, _) = synced();
    rig.kv.kv.fail_next(StoreError::unavailable("no answer"));
    let stopped = rig.sync();
    assert_eq!((stopped.sheets.len(), stopped.failed.len()), (0, 1));
    // Or later, at the store's messages or at its record of a translation.
    for writes in [0, 1] {
        let (rig, nl) = synced();
        rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
        rig.move_file(&nl, "a", Some(&of("Kat", standing("machine", 3))));
        rig.stop_after(writes);
        let stopped = rig.sync();
        assert_eq!((stopped.sheets.len(), stopped.failed.len()), (1, 1));
        assert!(
            stopped.failed[0].1.contains("it was stopped"),
            "{stopped:?}"
        );
    }
}

#[test]
fn what_changed_while_it_was_synced_is_not_written_over() {
    let (rig, nl) = synced();
    rig.store(&nl, "a", Some(held("Hond")));
    rig.files.after_read(&below(NL), |files| {
        let kept = lunarlight_files::Kept::SHARED;
        files
            .hold_file(&below(NL), b"{\"a\": \"Kat\"}\n", kept)
            .unwrap();
    });
    assert!(why(&rig).starts_with("it changed while it was synced"));
    assert_eq!(rig.text(NL).unwrap(), "{\"a\": \"Kat\"}\n");
    rig.sync();
    assert_eq!(rig.sides(), some([Some("Aap"), Some("Kat"), Some("Hond")]));

    // The store, by somebody in the editor.
    let (rig, nl) = synced();
    rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
    rig.write(SIDECAR, "");
    let kv = rig.kv.kv.clone();
    let edited = br#"{"messages":[{"key":"a","syntax":"plain","variants":[{"text":"Hond"}]}]}"#;
    rig.files.after_read(&below(SIDECAR), move |_| {
        put(&kv, Kind::Sheet, &dutch(NL), edited);
    });
    assert!(why(&rig).starts_with("`a` changed since"));
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Hond"));

    // The base, by another sync.
    let (rig, nl) = synced();
    rig.write(NL, "{\n    \"a\": \"Kat\"\n}\n");
    rig.write(SIDECAR, "");
    let kv = rig.kv.kv.clone();
    let based = br#"{"sheet":{"messages":[]}}"#;
    rig.files.after_read(&below(SIDECAR), move |_| {
        put(&kv, Kind::Base, &dutch(NL), based);
    });
    assert_eq!(why(&rig), "another sync came between; sync again");
    rig.settle();
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Kat"));
}

#[test]
fn a_language_without_a_place_is_said() {
    let mut rig = Rig::new("icu-json", "{locale}.json", &[("base/a/b/en.json", "{}")]);
    let placeless = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n[[catalog]]\n\
                     format = \"icu-json\"\npath = \"base/*/{locale}.json\"\nsource = \"base/**/en.json\"\n";
    rig.config = reef_config::read("reef.toml", placeless).unwrap();
    assert_eq!(why(&rig), "it has no place for this language beside it");
}

#[test]
fn a_catalog_is_synced_with_the_files_it_is_read_with() {
    let at = |name: &str| format!("crates/door/messages/{name}");
    let source = "[shut]\nnote = \"On the door.\"\nmessage = \"shut\"\n\n\
        [open]\nnote = \"On the door.\"\nmessage = \"open\"\n";
    let shut = "[shut]\nmessage = \"dicht\"\nstate = \"reviewed\"\nsource = \"2a1db49adbe0e828\"\n";
    let path = "crates/*/messages/{locale}.toml";
    let files = [
        (at("en.toml"), source),
        (at("nl.toml"), shut),
        (at("catalog.toml"), "prefix = \"door\"\n"),
    ];
    let files = files.each_ref().map(|(path, text)| (path.as_str(), *text));
    let rig = Rig::new("lunarlight", path, &files);
    rig.settle();
    let nl = dutch(&at("nl.toml"));
    assert_eq!(rig.stored(&nl, "door.shut").as_deref(), Some("dicht"));

    let mut open = held("open");
    open.message.syntax = reef_model::Syntax::Mf2;
    rig.store(&nl, "door.open", Some(open));
    rig.settle();
    let written = rig.text(&at("nl.toml")).unwrap();
    assert!(
        written.starts_with(shut) && written.ends_with("source = \"2348f99874421257\"\n"),
        "{written}"
    );

    // Without one of them, it is said, and nothing is written.
    let alone = Rig::new("lunarlight", path, &files[..2]);
    let before = alone.all();
    let said = format!("{:?}", alone.sync());
    assert!(
        said.contains("messages/catalog.toml`, and that is not there"),
        "{said}"
    );
    assert_eq!(alone.all(), before);

    // An import and a view say which one does not read, as a sync does.
    let settings = below(&at("catalog.toml"));
    let held = alone.files.hold_file(&settings, b"\xff", Kept::SHARED);
    held.unwrap();
    let paths = alone.files.paths();
    let from = (&alone.files, &alone.kv, &space());
    let clock = FakeClock::default();
    let imported = answered(import(&alone.config, from, &paths, &clock)).unwrap();
    let en = english(&at("en.toml"));
    alone.store(&en, "door.shut", Some(crate::held("shut")));
    let locales = [crate::locale("nl")];
    let view = answered(View::read(&alone.config, from, &paths, &locales)).unwrap();
    let view = view.unwrap();
    for said in [
        format!("{:?}", alone.sync()),
        format!("{:?}", imported.failed),
        format!("{:?}", view.unread()),
    ] {
        assert!(
            said.contains("it is read with `crates/door/messages/catalog.toml`: it is not UTF-8"),
            "{said}"
        );
    }
}
