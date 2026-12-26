//! A conflict settled, which is no way around the workflow.

use std::fmt::Write as _;

use reef_config::Config;
use reef_model::{Fingerprint, Key, Role, State};
use reef_workflow::{Actor, By, Choice, Conflict, Flow, Refusal, Standing};

use crate::{at, config, fingerprint, locale, person, text};

fn state(id: &str) -> State {
    State::new(id)
}

fn by(id: &str) -> By {
    By::Person(id.to_owned())
}

/// A record of the text there now, moved to `to` by `mover`, written by
/// `author` where that is someone else.
fn record(to: &str, mover: &str, author: Option<&str>) -> Standing {
    Standing {
        state: state(to),
        fingerprint: Some(fingerprint("Save")),
        by: Some(by(mover)),
        author: author.map(by),
        text: Some(text()),
        at: Some(at(1)),
    }
}

fn twice(kept: &[Standing]) -> Conflict {
    Conflict::Twice {
        key: Key::new("a"),
        kept: kept.to_vec(),
    }
}

fn disagree(kept: &Standing, file: &str) -> Conflict {
    Conflict::Disagree {
        key: Key::new("a"),
        kept: kept.clone(),
        file: state(file),
    }
}

/// `conflict` settled as its choice `choice` by `settler` at 9, its source
/// `Save` and its text the one `text` writes, or as `now` says.
fn settled(
    config: &Config,
    conflict: &Conflict,
    choice: usize,
    settler: &Actor,
    now: (Option<&Fingerprint>, Option<&Fingerprint>),
) -> Result<Standing, Refusal> {
    let flow = Flow::of(config, &locale("nl"));
    flow.settle(&conflict.choices()[choice], settler, now, at(9))
}

fn strict() -> Config {
    config("[workflow]\npreset = \"strict\"\n")
}

#[test]
fn a_conflict_offers_each_standing_it_was_given_or_the_state_of_its_file() {
    let (machine, reviewed) = (
        record("machine", "ana", None),
        record("reviewed", "bo", None),
    );
    let kept = [machine.clone(), reviewed.clone()];
    let conflict = twice(&kept);
    let choices = conflict.choices();
    assert_eq!(
        choices,
        [
            Choice::Given {
                kept: &kept,
                given: &machine
            },
            Choice::Given {
                kept: &kept,
                given: &reviewed
            }
        ]
    );
    assert_eq!(choices[1].state(), &state("reviewed"));
    let conflict = disagree(&reviewed, "approved");
    let choices = conflict.choices();
    assert_eq!(
        choices,
        [Choice::File {
            kept: &reviewed,
            file: &state("approved")
        }]
    );
    assert_eq!(choices[0].state(), &state("approved"));
}

#[test]
fn a_standing_of_the_text_there_is_taken_as_given_by_whom_the_workflow_lets() {
    let (source, now) = (fingerprint("Save"), text());
    let now = (Some(&source), Some(&now));
    let config = strict();
    // Ana wrote it, and Bo took the step that needs someone else.
    let second = record("reviewed-twice", "bo", Some("ana"));
    let conflict = twice(&[record("reviewed", "ana", None), second.clone()]);
    let roles = [Role::REVIEWER];
    // Bo's own step and Cy's word are both good.
    for settler in ["bo", "cy"] {
        let settled = settled(&config, &conflict, 1, &person(settler, &roles), now);
        assert_eq!(settled, Ok(second.clone()), "{settler}");
    }
    // Ana may not put her own text there, nor someone without the role.
    let settle = |who: &str, role| settled(&config, &conflict, 1, &person(who, &[role]), now);
    assert_eq!(settle("ana", Role::REVIEWER), Err(Refusal::SomeoneElse));
    let refused = settle("cy", Role::TRANSLATOR);
    assert!(matches!(refused, Err(Refusal::Role { .. })), "{refused:?}");
    // Nor where only the other record says the text is hers.
    let conflict = twice(&[
        record("reviewed", "ana", None),
        record("reviewed-twice", "bo", Some("cy")),
    ]);
    assert_eq!(
        settled(&config, &conflict, 1, &person("ana", &roles), now),
        Err(Refusal::SomeoneElse)
    );
    // A text nobody known wrote is not known to be someone else's.
    let unknown = Standing {
        author: Some(By::Unknown),
        ..second
    };
    let conflict = twice(&[record("reviewed", "bo", None), unknown]);
    assert_eq!(
        settled(&config, &conflict, 1, &person("cy", &roles), now),
        Err(Refusal::Unattributed)
    );
}

#[test]
fn a_state_no_move_leads_to_is_not_taken_and_a_start_is() {
    let (source, now) = (fingerprint("Save"), text());
    let now = (Some(&source), Some(&now));
    let (foreign, outdated) = (
        record("signed-off", "bo", None),
        record("outdated", "bo", None),
    );
    let conflict = twice(&[foreign, outdated.clone()]);
    let settle = |choice| settled(&strict(), &conflict, choice, &person("cy", &[]), now);
    assert_eq!(
        settle(0),
        Err(Refusal::NoWay {
            from: state("missing"),
            to: state("signed-off")
        })
    );
    assert_eq!(settle(1), Ok(outdated));
}

#[test]
fn a_standing_of_another_text_leaves_the_one_there_unreviewed() {
    let source = fingerprint("Save");
    let another = |standing: Standing| Standing {
        text: Some(fingerprint("Opslaan")),
        fingerprint: Some(fingerprint("Store")),
        ..standing
    };
    let approved = another(record("approved", "bo", Some("ana")));
    let older = Standing {
        text: None,
        ..approved.clone()
    };
    let admin = person("cy", &[Role::ADMIN]);
    let now = text();
    let now = (Some(&source), Some(&now));
    let anew = |author: Option<By>, translates: &str| Standing {
        state: state("machine"),
        fingerprint: Some(fingerprint(translates)),
        by: Some(by("cy")),
        author,
        text: Some(text()),
        at: Some(at(9)),
    };
    for (other, author, translates) in [
        // The record of the text there says who wrote it, and of what.
        (
            record("reviewed", "bo", Some("ana")),
            Some(by("ana")),
            "Save",
        ),
        // The settler, where that is who.
        (record("reviewed", "cy", None), None, "Save"),
        // Neither is of the text there: nobody known wrote it.
        (
            another(record("reviewed", "bo", None)),
            Some(By::Unknown),
            "Store",
        ),
    ] {
        for chosen in [&approved, &older] {
            let conflict = twice(&[chosen.clone(), other.clone()]);
            assert_eq!(
                settled(&strict(), &conflict, 0, &admin, now),
                Ok(anew(author.clone(), translates)),
                "{other:?}"
            );
        }
    }
    // Two records of the text there that name two writers name none.
    let conflict = twice(&[
        approved.clone(),
        record("reviewed", "ana", None),
        record("reviewed", "bo", None),
    ]);
    assert_eq!(
        settled(&strict(), &conflict, 0, &admin, now),
        Ok(anew(Some(By::Unknown), "Save"))
    );
    // Without a text there is nothing to stand anywhere.
    assert_eq!(
        settled(&strict(), &conflict, 0, &admin, (Some(&source), None)),
        Ok(Standing::missing())
    );
    // Where no engine's translation is kept, it is where a new one starts.
    let own = "[[workflow.state]]\nid = \"draft\"\n[[workflow.state]]\nid = \"done\"\n\
               [[workflow.transition]]\nfrom = \"missing\"\nto = \"draft\"\n\
               [[workflow.transition]]\nfrom = \"outdated\"\nto = \"draft\"\n\
               [[workflow.transition]]\nfrom = \"draft\"\nto = \"done\"\n";
    let conflict = twice(&[another(record("done", "bo", None)), approved]);
    let settled = settled(&config(own), &conflict, 0, &admin, now);
    assert_eq!(settled.map(|now| now.state), Ok(state("draft")));
}

#[test]
fn a_state_its_file_says_is_a_move_whoever_settles_makes() {
    let (source, words) = (fingerprint("Save"), text());
    let now = (Some(&source), Some(&words));
    let config = strict();
    let roles = [Role::REVIEWER];
    let kept = record("reviewed", "ana", None);
    let moved = |to: &str| Standing {
        state: state(to),
        fingerprint: Some(source.clone()),
        by: Some(by("bo")),
        author: Some(by("ana")),
        text: Some(text()),
        at: Some(at(9)),
    };
    let settle = |kept: &Standing, file: &str, who: &str, now| {
        settled(&config, &disagree(kept, file), 0, &person(who, &roles), now)
    };
    assert_eq!(
        settle(&kept, "reviewed-twice", "bo", now),
        Ok(moved("reviewed-twice"))
    );
    assert_eq!(
        settle(&kept, "reviewed-twice", "ana", now),
        Err(Refusal::SomeoneElse)
    );
    let refused = settled(
        &config,
        &disagree(&kept, "reviewed-twice"),
        0,
        &person("bo", &[Role::TRANSLATOR]),
        now,
    );
    assert!(matches!(refused, Err(Refusal::Role { .. })), "{refused:?}");
    // No step is skipped forward, and none is needed back.
    assert_eq!(
        settle(&kept, "approved", "bo", now),
        Err(Refusal::NoWay {
            from: state("reviewed"),
            to: state("approved")
        })
    );
    for back in ["machine", "outdated", "missing"] {
        assert_eq!(settle(&kept, back, "bo", now), Ok(moved(back)), "{back}");
    }
    // Back to a step that needs someone else is no way to take it alone.
    let approved = record("approved", "cy", Some("ana"));
    assert_eq!(
        settle(&approved, "reviewed-twice", "bo", now),
        Ok(moved("reviewed-twice"))
    );
    assert_eq!(
        settle(&approved, "reviewed-twice", "ana", now),
        Err(Refusal::SomeoneElse)
    );
    let rewritten = Standing {
        text: Some(fingerprint("Opslaan")),
        ..approved
    };
    assert_eq!(
        settle(&rewritten, "reviewed-twice", "bo", now),
        Err(Refusal::Unattributed)
    );
    // A record in a state the workflow has not leads nowhere, and its text
    // may only be looked at again.
    let foreign = record("signed-off", "ana", None);
    for ahead in ["reviewed", "reviewed-twice", "approved"] {
        assert_eq!(
            settle(&foreign, ahead, "bo", now),
            Err(Refusal::NoWay {
                from: state("signed-off"),
                to: state(ahead)
            })
        );
    }
    assert_eq!(settle(&foreign, "machine", "bo", now), Ok(moved("machine")));
    // A text the record does not know is nobody known's.
    for text in [None, Some(fingerprint("Opslaan"))] {
        let rewritten = Standing {
            text,
            ..kept.clone()
        };
        assert_eq!(
            settle(&rewritten, "reviewed-twice", "bo", now),
            Err(Refusal::Unattributed)
        );
        assert_eq!(
            settle(&rewritten, "machine", "bo", now).map(|now| (now.author, now.text)),
            Ok((Some(By::Unknown), Some(words.clone())))
        );
    }
    // No text is nobody's.
    assert_eq!(
        settle(&kept, "missing", "bo", (Some(&source), None)).map(|now| (now.author, now.text)),
        Ok((None, None))
    );
}

#[test]
fn a_move_its_file_says_may_be_older_than_its_new_source() {
    let (old, new, words) = (fingerprint("Save"), fingerprint("Save all"), text());
    let now = (Some(&new), Some(&words));
    let settle = |from: &str| {
        let conflict = disagree(&record(from, "ana", None), "machine");
        let bo = person("bo", &[Role::REVIEWER]);
        settled(&strict(), &conflict, 0, &bo, now).map(|now| now.fingerprint)
    };
    // Nobody was told its source changed: it keeps the one it translates.
    assert_eq!(settle("reviewed"), Ok(Some(old)));
    // Said to be outdated, whoever moved it on had the new one before them.
    assert_eq!(settle("outdated"), Ok(Some(new.clone())));
}

#[test]
fn nothing_is_back_from_where_a_translation_starts_again() {
    // `stale` is declared last, after every state it leads to.
    let own = "[workflow]\nsource_changed = \"stale\"\n\
               [[workflow.state]]\nid = \"draft\"\n[[workflow.state]]\nid = \"done\"\n\
               [[workflow.state]]\nid = \"stale\"\n\
               [[workflow.transition]]\nfrom = \"missing\"\nto = \"draft\"\n\
               [[workflow.transition]]\nfrom = \"outdated\"\nto = \"draft\"\n\
               [[workflow.transition]]\nfrom = \"stale\"\nto = \"draft\"\n\
               [[workflow.transition]]\nfrom = \"draft\"\nto = \"done\"\n";
    let (source, words) = (fingerprint("Save"), text());
    let settle = |file: &str| {
        let conflict = disagree(&record("stale", "ana", None), file);
        let bo = person("bo", &[Role::ADMIN]);
        settled(
            &config(own),
            &conflict,
            0,
            &bo,
            (Some(&source), Some(&words)),
        )
        .map(|now| now.state)
    };
    assert_eq!(
        settle("done"),
        Err(Refusal::NoWay {
            from: state("stale"),
            to: state("done")
        })
    );
    assert_eq!(settle("draft"), Ok(state("draft")));
}

#[test]
fn a_state_on_another_way_to_the_record_s_is_not_back() {
    // `approved` is come to by `edited` or by `legal`.
    let ways = [
        ("missing", "edited"),
        ("outdated", "edited"),
        ("missing", "legal"),
        ("edited", "checked"),
        ("checked", "approved"),
        ("legal", "approved"),
    ];
    let mut own = "[workflow]\n".to_owned();
    for state in ["edited", "checked", "legal", "approved"] {
        write!(own, "[[workflow.state]]\nid = \"{state}\"\n").unwrap();
    }
    for (from, to) in ways {
        write!(
            own,
            "[[workflow.transition]]\nfrom = \"{from}\"\nto = \"{to}\"\n"
        )
        .unwrap();
    }
    let (source, words) = (fingerprint("Save"), text());
    let settle = |from: &str, file: &str| {
        let conflict = disagree(&record(from, "ana", None), file);
        let bo = person("bo", &[Role::ADMIN]);
        let now = (Some(&source), Some(&words));
        settled(&config(&own), &conflict, 0, &bo, now).map(|now| now.state)
    };
    let refused = |from: &str, to: &str| {
        Err(Refusal::NoWay {
            from: state(from),
            to: state(to),
        })
    };
    assert_eq!(settle("approved", "legal"), refused("approved", "legal"));
    assert_eq!(
        settle("approved", "checked"),
        refused("approved", "checked")
    );
    // Where a new text stands approves nothing.
    assert_eq!(settle("approved", "edited"), Ok(state("edited")));
}

#[test]
fn a_state_the_record_s_leads_round_to_is_ahead_and_not_back() {
    let ways = [
        ("missing", "draft", ""),
        ("outdated", "draft", ""),
        ("draft", "approved", "role = \"reviewer\"\n"),
        ("approved", "rejected", "role = \"reviewer\"\n"),
        ("rejected", "draft", ""),
    ];
    let mut own = "[workflow]\n".to_owned();
    for state in ["draft", "approved", "rejected"] {
        write!(own, "[[workflow.state]]\nid = \"{state}\"\n").unwrap();
    }
    for (from, to, role) in ways {
        write!(
            own,
            "[[workflow.transition]]\nfrom = \"{from}\"\nto = \"{to}\"\n{role}"
        )
        .unwrap();
    }
    let (source, words) = (fingerprint("Save"), text());
    let settle = |from: &str, file: &str, config: &Config| {
        let conflict = disagree(&record(from, "ana", None), file);
        let bo = person("bo", &[Role::REVIEWER]);
        let now = (Some(&source), Some(&words));
        settled(config, &conflict, 0, &bo, now).map(|now| now.state)
    };
    let config = config(&own);
    // Every way to `rejected` goes through `approved`, which it leads to.
    assert_eq!(
        settle("rejected", "approved", &config),
        Err(Refusal::NoWay {
            from: state("rejected"),
            to: state("approved")
        })
    );
    assert_eq!(settle("approved", "draft", &config), Ok(state("draft")));
    // Where a new text stands is only theirs to go to by a move from a start.
    let held = own.replacen("to = \"draft\"\n", "to = \"draft\"\nrole = \"admin\"\n", 2);
    let refused = settle("approved", "draft", &self::config(&held));
    assert!(matches!(refused, Err(Refusal::Role { .. })), "{refused:?}");
}
