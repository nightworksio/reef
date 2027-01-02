use std::collections::BTreeMap;

use super::*;
use crate::api::{Language, May};
use crate::draft::tests::{message, text};

fn found(severity: &str) -> Found {
    Found {
        severity: severity.to_owned(),
        when: String::new(),
        what: String::new(),
    }
}

#[test]
fn a_state_is_said_in_words_and_looks_as_far_as_it_is() {
    assert_eq!(state("source_changed"), "source changed");
    assert_eq!(state("signed-off"), "signed off");
    let states = ["missing", "machine", "approved"].map(str::to_owned);
    let tones = ["conflict", "missing", "machine", "approved"].map(|one| tone(one, &states));
    assert_eq!(tones, ["apart", "todo", "way", "done"]);
}

#[test]
fn a_condition_is_said_in_words() {
    for (when, said) in [
        ("one", "One"),
        ("ordinal:few", "Order: few"),
        ("=0", "Exactly 0"),
        ("2..4", "2 to 4"),
        ("5..*", "5 and more"),
        ("*..3", "Up to 3"),
        ("device=mac&other", "device: mac, Other"),
        ("", "Translation"),
    ] {
        assert_eq!(label(when), said, "{when}");
    }
    assert_eq!(condition(""), "");
}

#[test]
fn what_the_checks_found_is_summed_up() {
    let (error, warn) = (found("error"), found("warn"));
    let there = Some(vec![text("", "Hallo")]);
    let written = Draft::of(&message("1", &[""], there));
    for (problems, said) in [
        (vec![], "The checks find nothing wrong."),
        (vec![error.clone()], "1 problem to put right."),
        (vec![warn.clone(), warn.clone()], "2 warnings."),
        (
            vec![error.clone(), warn, error],
            "2 problems to put right, 1 warning.",
        ),
    ] {
        assert_eq!(summed(&problems, &written), said);
    }
    // A text nobody came to yet is no mistake.
    let begun = Draft::of(&message("1", &["", "few", "many"], None));
    let of = |when: &str| Found {
        when: when.to_owned(),
        ..found("error")
    };
    let mut typed = begun.clone();
    typed.write("", "Hoi".to_owned());
    let problems = [of(""), of("few"), of("many")];
    assert_eq!(
        summed(&problems, &typed),
        "1 problem to put right, 2 texts still to write."
    );
    assert_eq!(summed(&problems[1..2], &typed), "1 text still to write.");
}

#[test]
fn the_roles_of_somebody_are_said_where_they_hold_them() {
    let mut eve = Somebody {
        id: "invite-0123456789".to_owned(),
        name: None,
        roles: Vec::new(),
        locales: BTreeMap::new(),
        until: None,
        invites: None,
        keys: None,
        passkeys: false,
    };
    assert_eq!(roles(&eve), ["no role in any language"]);
    eve.roles = vec!["reviewer".to_owned()];
    let own = vec!["translator".to_owned(), "admin".to_owned()];
    eve.locales.insert("nl".to_owned(), own);
    let said = ["reviewer in every language", "translator, admin in nl"];
    assert_eq!(roles(&eve), said);
    let dutch = held(&[], &eve.locales, |locale| format!("{locale}!"));
    assert_eq!(dutch, ["translator, admin in nl!"]);
    // An invite that is gone leaves them without a name.
    assert_eq!(called(&eve), "somebody who was invited (0123)");
    eve.name = Some("Eve".to_owned());
    assert_eq!(called(&eve), "Eve");
}

#[test]
fn an_invite_is_said_for_what_it_is() {
    let of = |stands, revoked: Option<&str>| Invite {
        id: "invite-1".to_owned(),
        name: "Eve".to_owned(),
        roles: Vec::new(),
        locales: BTreeMap::new(),
        by: "host".to_owned(),
        host: false,
        at: String::new(),
        until: String::new(),
        revoked: revoked.map(str::to_owned),
        stands,
    };
    let now = [of(true, None), of(false, Some("t")), of(false, None)];
    let said = now.each_ref().map(super::stands);
    assert_eq!(said, ["Stands", "Revoked", "Stands no more"]);
    let ended = now.each_ref().map(|invite| ended(invite).is_some());
    assert_eq!(ended, [false, false, true]);
    let [theirs, ..] = now;
    assert_eq!(maker(&theirs), "host");
    let host = Invite {
        host: true,
        ..theirs
    };
    assert_eq!(maker(&host), "whoever runs Reef here");
    assert!(made("Eve").contains("Eve is made"));
    assert!(revoked("Eve").contains("Eve is revoked"));
}

#[test]
fn why_there_is_no_page_of_invites_is_said_with_what_to_do() {
    let said = [Barred::Here, Barred::Unoffered, Barred::Theirs].map(barred);
    let [here, unoffered, theirs] = said.map(|[why, todo]| format!("{why} {todo}"));
    assert!(here.contains("nobody signs in") && here.contains("reef serve"));
    assert!(unoffered.contains("add `invite` to `auth`"));
    assert!(theirs.contains("You may not invite") && theirs.contains("Ask one"));
}

#[test]
fn what_a_key_may_do_is_said_to_whoever_makes_it() {
    let texts = |of: &[&str]| of.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
    assert_eq!(uses(&texts(&["read"])), "May find and check texts.");
    assert_eq!(
        uses(&texts(&["read", "add", "translate", "sing"])),
        "May find and check texts, add new ones, have them translated, and sing."
    );
    assert!(lets("add").contains("not there yet"));
    assert!(lets("translate").contains("cost money"));
    assert_eq!(lets("sing"), "sing");
    assert_eq!(keyed("Laptop"), "The key Laptop is made.");
    assert!(unkeyed("Laptop").starts_with("The key Laptop is revoked."));
}

#[test]
fn a_key_that_works_no_more_says_why() {
    let mut key = Key {
        id: "1f".to_owned(),
        name: "Laptop".to_owned(),
        uses: Vec::new(),
        created: 1,
        expires: 2,
        used: None,
        stands: true,
    };
    assert_eq!((opens(&key), lapsed(&key)), ("Works", None));
    key.stands = false;
    assert_eq!(opens(&key), "Works no more");
    assert!(lapsed(&key).unwrap().contains("Its time is up"));
}

#[test]
fn why_there_is_no_page_of_keys_is_said_with_what_to_do() {
    let said = [Keyless::Here, Keyless::Unserved].map(keyless);
    let [here, unserved] = said.map(|[why, todo]| format!("{why} {todo}"));
    assert!(here.contains("nobody signs in") && here.contains("`reef mcp`"));
    assert!(unserved.contains("`http = true` under `[mcp]`"));
}

#[test]
fn a_day_a_direction_and_a_language_are_said_as_a_page_writes_them() {
    assert_eq!(day("2026-12-26T10:00:00Z"), "2026-12-26");
    assert_eq!(day("soon"), "soon");
    let project = Project {
        source: "en".to_owned(),
        direction: "ltr".to_owned(),
        locales: vec![Language {
            again: Vec::new(),
            locale: "ar".to_owned(),
            direction: "rtl".to_owned(),
            states: Vec::new(),
            may: May::default(),
        }],
    };
    assert_eq!(direction(Some(&project), "ar"), "rtl");
    assert_eq!(direction(Some(&project), "nl"), "ltr");
    assert_eq!(direction(None, "ar"), "ltr");
    assert_eq!(tag("pt_BR"), "pt-BR");
}

#[test]
fn what_was_done_is_said_of_whoever_did_it() {
    let event = |by: &str, wrote| Event {
        by: by.to_owned(),
        name: None,
        at: String::new(),
        state: "source_changed".to_owned(),
        wrote,
    };
    for (by, wrote, said) in [
        (
            "person:ada",
            true,
            "ada wrote it, and it was source changed",
        ),
        ("person:ada", false, "ada moved it to source changed"),
        (
            "engine:deepl",
            true,
            "the engine deepl wrote it, and it was source changed",
        ),
        ("reef", false, "Reef moved it to source changed"),
        ("robot:x", false, "robot:x moved it to source changed"),
    ] {
        assert_eq!(did(&event(by, wrote)), said);
    }
    let eve = Event {
        name: Some("Eve".to_owned()),
        ..event("person:invite-0123456789", true)
    };
    assert_eq!(did(&eve), "Eve wrote it, and it was source changed");
    let gone = Event { name: None, ..eve };
    assert_eq!(
        did(&gone),
        "somebody who was invited (0123) wrote it, and it was source changed"
    );
    assert_eq!(alike(100), "The same text");
    assert_eq!(alike(99), "99% alike");
}

#[test]
fn a_choice_is_said_for_what_it_is() {
    let of = |by: Option<&str>, file, current| Choice {
        id: "1".to_owned(),
        state: "approved".to_owned(),
        by: by.map(str::to_owned),
        name: None,
        at: None,
        file,
        current,
    };
    let ada = of(Some("person:ada"), false, true);
    assert_eq!(choice(&ada), "approved, by ada");
    assert_eq!(choice_means(&ada), None);
    let eve = Choice {
        name: Some("Eve".to_owned()),
        ..of(Some("person:invite-1"), false, true)
    };
    assert_eq!(choice(&eve), "approved, by Eve");
    assert_eq!(choice(&of(None, true, true)), "approved, as its file says");
    let other = of(None, false, false);
    assert_eq!(choice(&other), "approved, and nobody is named for it");
    assert!(choice_means(&other).unwrap().contains("another text"));
}

#[test]
fn a_side_is_said_for_what_it_holds_and_what_taking_it_does() {
    let of = |side, texts: bool, state: Option<&str>, by: Option<&str>| Side {
        side,
        id: None,
        texts: texts.then(Vec::new),
        state: state.map(str::to_owned),
        by: by.map(str::to_owned),
        name: None,
        at: None,
    };
    let sides = [Which::Base, Which::File, Which::Store];
    assert_eq!(
        sides.map(side),
        [
            "Before either changed it",
            "In the project's files",
            "In this editor"
        ]
    );
    assert_eq!(
        sides.map(|side| take(&of(side, true, None, None))),
        [
            "Go back to this",
            "Keep the files' version",
            "Keep the editor's version"
        ]
    );
    let file = of(Which::File, false, None, None);
    assert_eq!(take(&file), "Take the translation out");
    assert!(gone(&file).contains("out of the other side too"));
    let base = of(Which::Base, false, None, None);
    assert_eq!(gone(&base), "It had no translation yet.");

    assert_eq!(stood(&file), "Nobody is known to have looked at it");
    let cy = of(Which::Store, true, Some("approved"), Some("person:cy"));
    assert_eq!(stood(&cy), "approved, by cy");
    let named = Side {
        name: Some("Cy B".to_owned()),
        ..cy
    };
    assert_eq!(stood(&named), "approved, by Cy B");
    let nobody = of(Which::Store, true, Some("machine"), None);
    assert_eq!(stood(&nobody), "machine, and nobody is named for it");

    let marks = [Mark::Same, Mark::Changed, Mark::Added, Mark::Gone].map(mark);
    assert_eq!(marks, ["as before", "changed", "new", "taken out"]);
    // Whichever is taken, the other side has it with the next sync.
    let [base, file, store] = sides.map(|side| settled(side, false));
    assert!(base.contains("as it was before") && store.contains("the editor's version"));
    assert!(file.contains("is here now"));
    let waits = settled(Which::File, true);
    assert!(waits.contains("still shows its own until the next"));
    assert_eq!(settled(Which::Base, true), base);
    for said in [base, file, store, waits] {
        assert!(said.contains("`reef sync`"), "{said}");
    }
}

#[test]
fn what_is_translated_again_is_counted_and_said_to_be_queued() {
    assert_eq!(again(1), "Translate 1 message again?");
    assert_eq!(again(3), "Translate 3 messages again?");
    assert_eq!(unasked(0), None);
    let kept = [1, 2].map(|kept| unasked(kept).unwrap());
    let place = "not asked for: an engine's translation may not take";
    assert_eq!(
        kept,
        [
            format!("1 message of those selected is {place} its place."),
            format!("2 messages of those selected are {place} their place."),
        ]
    );
    assert_eq!(
        queued(1),
        "1 message is queued to be translated again. It changes once an engine answered and the \
         checks passed. Read the list again to see."
    );
    let many = queued(2);
    assert!(many.starts_with("2 messages are queued to be translated again. Each changes once"));
}

#[test]
fn what_came_of_many_and_what_is_selected_are_counted() {
    let of = |act, done, left| came(act, Sum { done, left });
    assert_eq!(of(Act::Approve, 3, 0), "3 approved.");
    assert_eq!(
        of(Act::Outdated, 1, 1),
        "1 marked outdated. 1 was not, and is still selected: why is beside each."
    );
    assert_eq!(
        of(Act::Approve, 0, 2),
        "0 approved. 2 were not, and are still selected: why is beside each."
    );
    assert_eq!(picked(2, 0), "2 selected");
    assert_eq!(picked(3, 1), "3 selected, 1 of them not in this list");
    for (drafts, comments, said) in [
        (1, 0, "1 translation"),
        (2, 1, "2 translations and 1 comment"),
        (0, 2, "2 comments"),
    ] {
        let said = format!("You typed {said} and did not save it.");
        assert_eq!(unsaved(drafts, comments), said);
    }
}

#[test]
fn whoever_a_provider_turned_away_is_told_what_to_do() {
    let words = ["nobody", "denied", "again", "often", "provider", "here"].map(turned);
    for (at, told) in words.iter().enumerate() {
        assert!(words[..at].iter().all(|other| other != told), "{told:?}");
    }
    assert_eq!(turned("anything else"), turned("here"));
}

#[test]
fn a_passkey_is_said_by_its_name_and_where_it_is() {
    let passkey = |synced| Passkey {
        id: "a".to_owned(),
        name: "Key".to_owned(),
        added: 0,
        used: None,
        synced,
    };
    assert!(synced(&passkey(true)).contains("other devices"));
    assert!(synced(&passkey(false)).contains("one device"));
    assert!(passkeyed("Key").starts_with("The passkey Key is added."));
    assert!(unpasskeyed("Key").starts_with("The passkey Key is removed."));
    assert!(passkeyless(Without::Here)[0].contains("nobody signs in"));
    assert!(passkeyless(Without::Unoffered)[1].contains("`auth`"));
}
