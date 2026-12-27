//! Who may move a translation where.

use reef_model::{Role, State};
use reef_workflow::{By, Flow, Refusal, Standing};

use crate::{at, config, engine, fingerprint, locale, person, text};

fn state(id: &str) -> State {
    State::new(id)
}

#[test]
fn an_engines_translation_waits_and_a_reviewer_takes_it_on() {
    let config = config("");
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let machine = flow
        .propose(&Standing::missing(), "deepl", (&source, &text()), at(1))
        .unwrap();
    assert_eq!(
        machine,
        Standing {
            state: state("machine"),
            fingerprint: Some(source.clone()),
            by: Some(By::Engine("deepl".to_owned())),
            author: None,
            text: Some(text()),
            at: Some(at(1)),
        }
    );
    assert_eq!(flow.moves(&machine, &engine("deepl")), Vec::<&State>::new());
    let ana = person("ana", &[Role::REVIEWER]);
    assert_eq!(flow.moves(&machine, &ana), [&state("reviewed")]);
    let reviewed = flow
        .advance(&machine, &state("reviewed"), &ana, &source, at(2))
        .unwrap();
    assert_eq!(reviewed.by, Some(By::Person("ana".to_owned())));
    // The standard preset asks for no second person.
    let approved = flow.advance(&reviewed, &state("approved"), &ana, &source, at(3));
    assert_eq!(
        approved.map(|standing| standing.state),
        Ok(state("approved"))
    );
}

#[test]
fn a_move_is_refused_with_its_reason() {
    let config = config("");
    let flow = Flow::new(config.workflow.get(&locale("de")));
    assert_eq!(flow.workflow(), &config.workflow.default);
    let source = fingerprint("Save");
    let machine = flow
        .propose(&Standing::missing(), "deepl", (&source, &text()), at(1))
        .unwrap();
    let approved = state("approved");
    assert_eq!(
        flow.may(&machine, &approved, &person("ana", &[Role::ADMIN])),
        Err(Refusal::NoWay {
            from: state("machine"),
            to: approved,
        })
    );
    let needed = Err(Refusal::Role {
        needed: Role::new(Role::REVIEWER),
    });
    let reviewed = state("reviewed");
    assert_eq!(
        flow.may(&machine, &reviewed, &person("bo", &[Role::TRANSLATOR])),
        needed
    );
    assert_eq!(flow.may(&machine, &reviewed, &engine("deepl")), needed);
    let way = flow.may(&machine, &reviewed, &person("cy", &[Role::ADMIN]));
    assert_eq!(way.map(|way| &way.to), Ok(&reviewed));
}

#[test]
fn the_strict_preset_needs_two_people() {
    let config = config("[workflow]\npreset = \"strict\"\n");
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let (ana, bo) = (
        person("ana", &[Role::REVIEWER]),
        person("bo", &[Role::REVIEWER]),
    );
    let reviewed = flow
        .write(
            &Standing::missing(),
            Some(&state("reviewed")),
            &ana,
            (&source, &text()),
            at(1),
        )
        .unwrap();
    let twice = state("reviewed-twice");
    assert_eq!(
        flow.advance(&reviewed, &twice, &ana, &source, at(2)),
        Err(Refusal::SomeoneElse)
    );
    let twice = flow
        .advance(&reviewed, &twice, &bo, &source, at(2))
        .unwrap();
    assert_eq!(twice.by, Some(By::Person("bo".to_owned())));
    assert_eq!(twice.author, Some(By::Person("ana".to_owned())));
    // Neither who moved it last nor who wrote it approves it.
    assert_eq!(flow.moves(&twice, &bo), Vec::<&State>::new());
    assert_eq!(flow.moves(&twice, &ana), Vec::<&State>::new());
    let cy = person("cy", &[Role::REVIEWER]);
    assert_eq!(flow.moves(&twice, &cy), [&state("approved")]);
    let approved = flow.advance(&twice, &state("approved"), &cy, &source, at(3));
    assert_eq!(
        approved.map(|approved| approved.author),
        Ok(Some(By::Person("ana".to_owned())))
    );
}

#[test]
fn a_changed_source_outdates_a_translation_once() {
    let config = config("");
    let flow = Flow::of(&config, &locale("nl"));
    let (before, after) = (fingerprint("Save"), fingerprint("Save all"));
    let ana = person("ana", &[Role::REVIEWER]);
    let reviewed = flow
        .advance(
            &Standing::missing(),
            &state("reviewed"),
            &ana,
            &before,
            at(1),
        )
        .unwrap();
    assert_eq!(flow.refresh(&reviewed, &before, at(2)), None);
    assert_eq!(flow.refresh(&Standing::missing(), &after, at(2)), None);
    let outdated = flow.refresh(&reviewed, &after, at(2)).unwrap();
    assert_eq!(
        outdated,
        Standing {
            state: state("outdated"),
            fingerprint: Some(before.clone()),
            by: Some(By::Reef),
            author: Some(By::Person("ana".to_owned())),
            text: None,
            at: Some(at(2)),
        }
    );
    assert_eq!(flow.refresh(&outdated, &after, at(3)), None);
    assert_eq!(
        flow.advance(&reviewed, &state("approved"), &ana, &after, at(3)),
        Err(Refusal::Behind {
            changed: state("outdated")
        })
    );
    // From where a changed source left it, it is translated again.
    let machine = flow
        .propose(&outdated, "deepl", (&after, &text()), at(4))
        .unwrap();
    assert_eq!(
        (machine.state, machine.fingerprint),
        (state("machine"), Some(after))
    );
}

#[test]
fn an_engine_proposes_only_into_the_state_that_waits_for_it() {
    let config = config("");
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let machine = flow
        .propose(&Standing::missing(), "deepl", (&source, &text()), at(1))
        .unwrap();
    let again = flow
        .propose(&machine, "claude", (&source, &text()), at(2))
        .unwrap();
    assert_eq!(again.by, Some(By::Engine("claude".to_owned())));
    assert_eq!(again.state, state("machine"));
    let reviewed = flow
        .advance(
            &machine,
            &state("reviewed"),
            &person("ana", &[Role::REVIEWER]),
            &source,
            at(3),
        )
        .unwrap();
    assert_eq!(
        flow.propose(&reviewed, "deepl", (&source, &text()), at(4)),
        Err(Refusal::NoWay {
            from: state("reviewed"),
            to: state("machine"),
        })
    );
    let own = "[[workflow.state]]\nid = \"done\"\n\
               [[workflow.transition]]\nfrom = \"missing\"\nto = \"done\"\n\
               [[workflow.transition]]\nfrom = \"outdated\"\nto = \"done\"\n";
    let config = crate::config(own);
    let flow = Flow::of(&config, &locale("nl"));
    assert_eq!(
        flow.propose(&Standing::missing(), "deepl", (&source, &text()), at(1)),
        Err(Refusal::NoMachine)
    );
}

#[test]
fn a_refusal_says_what_to_do() {
    let refusals = [
        (
            Refusal::NoWay {
                from: state("machine"),
                to: state("approved"),
            },
            "no transition leads from `machine` to `approved`; \
             add a `[[workflow.transition]]`, or move it where one leads",
        ),
        (
            Refusal::Role {
                needed: Role::new(Role::REVIEWER),
            },
            "the move needs the role `reviewer`; ask someone who holds it in this locale",
        ),
        (
            Refusal::SomeoneElse,
            "the move needs someone other than who made the one before; ask someone else",
        ),
        (
            Refusal::NoMachine,
            "the workflow keeps no engine's translation; set `machine` in `[workflow]`",
        ),
        (
            Refusal::Behind {
                changed: state("outdated"),
            },
            "its source changed since it was translated; move it to `outdated` first",
        ),
    ];
    for (refusal, said) in refusals {
        assert_eq!(refusal.to_string(), said);
        let error: &dyn std::error::Error = &refusal;
        assert!(error.source().is_none());
    }
}

#[test]
fn a_translation_read_without_a_fingerprint_is_not_behind() {
    let standing = Standing {
        state: state("approved"),
        ..Standing::missing()
    };
    assert!(!standing.is_behind(&fingerprint("Save")));
    assert_eq!(person("ana", &[]).by(), By::Person("ana".to_owned()));
}

#[test]
fn a_text_written_anew_is_its_writers_and_lands_where_theirs_start() {
    let config = config("[workflow]\npreset = \"strict\"\n");
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let (ana, bo) = (
        person("ana", &[Role::REVIEWER]),
        person("bo", &[Role::REVIEWER]),
    );
    let ana_by = Some(By::Person("ana".to_owned()));
    // Moved on by bo, after ana wrote it.
    let twice = Standing {
        state: state("reviewed-twice"),
        fingerprint: Some(source.clone()),
        by: Some(By::Person("bo".to_owned())),
        author: ana_by.clone(),
        text: None,
        at: Some(at(1)),
    };
    let written = flow
        .write(&twice, None, &bo, (&source, &text()), at(2))
        .unwrap();
    assert_eq!(
        written,
        Standing {
            state: state("reviewed"),
            fingerprint: Some(source.clone()),
            by: Some(By::Person("bo".to_owned())),
            author: None,
            text: Some(text()),
            at: Some(at(2)),
        }
    );
    // Where it stands, by a transition that needs someone else, and on, by
    // one from where it stands.
    let into =
        |to: &str, actor| flow.write(&twice, Some(&state(to)), actor, (&source, &text()), at(2));
    assert_eq!(into("reviewed-twice", &bo), Err(Refusal::SomeoneElse));
    assert_eq!(into("approved", &ana), Err(Refusal::SomeoneElse));
    assert_eq!(into("approved", &bo), Err(Refusal::SomeoneElse));
    assert_eq!(
        into("missing", &bo),
        Err(Refusal::NoWay {
            from: state("missing"),
            to: state("missing"),
        })
    );
    assert_eq!(
        into("reviewed", &person("cy", &[])),
        Err(Refusal::Role {
            needed: Role::new(Role::TRANSLATOR),
        })
    );
    // An outdated translation starts again where it is.
    let outdated = Standing {
        state: state("outdated"),
        ..twice.clone()
    };
    let written = flow
        .write(&outdated, None, &ana, (&source, &text()), at(3))
        .unwrap();
    assert_eq!((written.state, written.by), (state("reviewed"), ana_by));
}

#[test]
fn a_text_with_nowhere_to_land_says_why() {
    let config = config("[workflow]\nopen_to = \"anyone\"\n");
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let nobody = person("cy", &[]);
    // A person's translation lands in `machine` where that is all they may.
    let written = flow.write(
        &Standing::missing(),
        None,
        &nobody,
        (&source, &text()),
        at(1),
    );
    assert_eq!(written.map(|written| written.state), Ok(state("machine")));
    let mut closed = config.workflow.default.clone();
    closed
        .transitions
        .retain(|way| way.role.is_some() && way.from.as_str() == State::MISSING);
    let flow = Flow::new(&closed);
    assert_eq!(
        flow.write(
            &Standing::missing(),
            None,
            &nobody,
            (&source, &text()),
            at(1)
        ),
        Err(Refusal::Role {
            needed: Role::new(Role::TRANSLATOR),
        })
    );
    closed.transitions.clear();
    let flow = Flow::new(&closed);
    assert_eq!(
        flow.write(
            &Standing::missing(),
            None,
            &nobody,
            (&source, &text()),
            at(1)
        ),
        Err(Refusal::NoWay {
            from: state("missing"),
            to: state("missing"),
        })
    );
}

#[test]
fn who_holds_no_role_replaces_no_translation_that_is_there() {
    let config = config(
        "[workflow]\npreset = \"standard\"\nopen_to = \"anyone\"\n[[workflow.role]]\nid = \"legal\"\n[[workflow.state]]\nid = \"signed\"\n\
         [[workflow.transition]]\nfrom = \"approved\"\nto = \"signed\"\nrole = \"legal\"\n",
    );
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let standing = |at: &str| Standing {
        state: state(at),
        fingerprint: Some(source.clone()),
        by: Some(By::Person("ana".to_owned())),
        author: None,
        text: None,
        at: Some(self::at(1)),
    };
    let translator = Err(Refusal::Role {
        needed: Role::new(Role::TRANSLATOR),
    });
    let machine = state("machine");
    for nobody in [person("cy", &[]), engine("deepl")] {
        for at in ["reviewed", "approved", "signed"] {
            for to in [None, Some(&machine)] {
                let written =
                    flow.write(&standing(at), to, &nobody, (&source, &text()), self::at(2));
                assert_eq!(written, translator, "{at} {to:?}");
            }
        }
    }
    // A role of a move into where it stands is one that replaces it, and a
    // new translation of theirs starts where one of anyone's does.
    let legal = person("di", &["legal"]);
    let written = flow.write(
        &standing("signed"),
        None,
        &legal,
        (&source, &text()),
        self::at(2),
    );
    assert_eq!(written.map(|written| written.state), Ok(machine.clone()));
    let written = flow.write(
        &standing("approved"),
        None,
        &legal,
        (&source, &text()),
        self::at(2),
    );
    assert_eq!(written, translator);
}

#[test]
fn a_text_written_anew_is_judged_from_where_new_ones_start() {
    // The last step needs no one else, and the one before it does.
    let config = config(
        "[[workflow.state]]\nid = \"draft\"\n[[workflow.state]]\nid = \"checked\"\n\
         [[workflow.state]]\nid = \"approved\"\n\
         [[workflow.transition]]\nfrom = \"missing\"\nto = \"draft\"\nrole = \"translator\"\n\
         [[workflow.transition]]\nfrom = \"outdated\"\nto = \"draft\"\nrole = \"translator\"\n\
         [[workflow.transition]]\nfrom = \"draft\"\nto = \"checked\"\nrole = \"reviewer\"\n\
         someone_else = true\n\
         [[workflow.transition]]\nfrom = \"checked\"\nto = \"approved\"\nrole = \"reviewer\"\n",
    );
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let (ana, bo) = (
        person("ana", &[Role::REVIEWER]),
        person("bo", &[Role::REVIEWER]),
    );
    let draft = flow
        .write(&Standing::missing(), None, &ana, (&source, &text()), at(1))
        .unwrap();
    let checked = flow
        .advance(&draft, &state("checked"), &bo, &source, at(2))
        .unwrap();
    // From where it stands, `approved` is one step that needs no one else;
    // a text of ana's own gets there only through bo's check.
    let into =
        |to: &str, actor| flow.write(&checked, Some(&state(to)), actor, (&source, &text()), at(3));
    assert_eq!(into("approved", &ana), Err(Refusal::SomeoneElse));
    assert_eq!(into("checked", &ana), Err(Refusal::SomeoneElse));
    assert_eq!(into("approved", &bo), Err(Refusal::SomeoneElse));
    assert_eq!(
        into("draft", &ana).map(|written| written.state),
        Ok(state("draft"))
    );
    // A move of the text as it is, by someone other than its writer, may.
    let approved = flow.advance(&checked, &state("approved"), &bo, &source, at(3));
    assert_eq!(
        approved.map(|approved| approved.state),
        Ok(state("approved"))
    );
    assert_eq!(
        flow.advance(&checked, &state("approved"), &ana, &source, at(3))
            .map(|approved| approved.state),
        Ok(state("approved"))
    );
}

#[test]
fn an_engine_proposes_nothing_for_a_translation_behind_its_source() {
    let config = config("");
    let flow = Flow::of(&config, &locale("nl"));
    let reviewed = Standing {
        state: state("reviewed"),
        fingerprint: Some(fingerprint("Save")),
        by: Some(By::Person("ana".to_owned())),
        author: None,
        text: None,
        at: Some(at(1)),
    };
    assert_eq!(
        flow.propose(
            &reviewed,
            "deepl",
            (&fingerprint("Save all"), &text()),
            at(2)
        ),
        Err(Refusal::Behind {
            changed: state("outdated"),
        })
    );
}

#[test]
fn a_text_nobody_known_wrote_takes_a_step_that_needs_someone_else_as_the_workflow_says() {
    let source = fingerprint("Save");
    // Changed in its catalog outside Reef: who wrote it is not known.
    let unknown = Standing {
        state: state("reviewed"),
        fingerprint: Some(source.clone()),
        by: None,
        author: None,
        text: Some(fingerprint("Bewaar")),
        at: Some(at(1)),
    };
    let bo = person("bo", &[Role::REVIEWER]);
    let twice = state("reviewed-twice");
    // The strict preset takes such an author to be anyone, the mover too.
    let strict = config("[workflow]\npreset = \"strict\"\n");
    let flow = Flow::of(&strict, &locale("nl"));
    let refused = flow.advance(&unknown, &twice, &bo, &source, at(2));
    assert_eq!(refused, Err(Refusal::Unattributed));
    assert_eq!(
        Refusal::Unattributed.to_string(),
        "the move needs someone other than who wrote the text, and who wrote it is not known; \
         have the text saved in Reef, then ask someone else"
    );
    assert_eq!(flow.moves(&unknown, &bo), Vec::<&State>::new());
    // Once someone Reef knows wrote it, someone else takes the step.
    let known = Standing {
        by: Some(By::Person("ana".to_owned())),
        ..unknown.clone()
    };
    let moved = flow.advance(&known, &twice, &bo, &source, at(2)).unwrap();
    assert_eq!(moved.author, Some(By::Person("ana".to_owned())));
    assert_eq!(moved.text, Some(fingerprint("Bewaar")));
    // A project that says such an author is nobody lets the step be taken.
    let trusting = config("[workflow]\npreset = \"strict\"\nunknown_author = \"nobody\"\n");
    let flow = Flow::of(&trusting, &locale("nl"));
    let moved = flow.advance(&unknown, &twice, &bo, &source, at(2)).unwrap();
    assert_eq!(
        (moved.by, moved.author),
        (Some(By::Person("bo".to_owned())), Some(By::Unknown))
    );
}

#[test]
fn a_move_that_needs_nobody_else_never_makes_an_unknown_author_known() {
    let source = fingerprint("Save");
    // Found in its catalog, as an engine's: nobody saved it in Reef.
    let machine = Standing {
        state: state("machine"),
        fingerprint: Some(source.clone()),
        text: Some(text()),
        ..Standing::missing()
    };
    let (ana, bo) = (
        person("ana", &[Role::REVIEWER]),
        person("bo", &[Role::REVIEWER]),
    );
    let twice = state("reviewed-twice");
    for (setting, after) in [
        ("", Err(Refusal::Unattributed)),
        ("unknown_author = \"nobody\"\n", Ok(())),
    ] {
        let config = config(&format!("[workflow]\npreset = \"strict\"\n{setting}"));
        let flow = Flow::of(&config, &locale("nl"));
        // Ana reviews it, which needs nobody else, and it keeps its author.
        let reviewed = flow
            .advance(&machine, &state("reviewed"), &ana, &source, at(2))
            .unwrap();
        assert_eq!(reviewed.author, Some(By::Unknown));
        let moved = flow.advance(&reviewed, &twice, &bo, &source, at(3));
        assert_eq!(moved.map(|_| ()), after, "{setting}");
    }
    // A record that keeps no text, as an older Reef wrote, is no one's
    // known text either.
    let config = config("[workflow]\npreset = \"strict\"\n");
    let flow = Flow::of(&config, &locale("nl"));
    let older = Standing {
        state: state("reviewed"),
        fingerprint: Some(source.clone()),
        by: Some(By::Person("ana".to_owned())),
        ..Standing::missing()
    };
    assert_eq!(
        flow.advance(&older, &twice, &bo, &source, at(3)),
        Err(Refusal::Unattributed)
    );
    // Written in Reef, it is.
    let written = flow
        .write(
            &older,
            Some(&state("reviewed")),
            &ana,
            (&source, &text()),
            at(4),
        )
        .unwrap();
    assert!(flow.advance(&written, &twice, &bo, &source, at(5)).is_ok());
}

#[test]
fn a_way_to_a_state_starts_where_a_new_text_does_and_goes_on_from_there() {
    let config = config(
        "[[workflow.state]]\nid = \"draft\"\n[[workflow.state]]\nid = \"done\"\n\
         [[workflow.transition]]\nfrom = \"missing\"\nto = \"draft\"\nrole = \"translator\"\n\
         [[workflow.transition]]\nfrom = \"outdated\"\nto = \"draft\"\nrole = \"reviewer\"\n\
         [[workflow.transition]]\nfrom = \"draft\"\nto = \"done\"\nrole = \"reviewer\"\n",
    );
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let write = |id: &str, roles: &[&str]| {
        let (missing, done) = (Standing::missing(), state("done"));
        let texts = (&source, &text());
        flow.write(&missing, Some(&done), &person(id, roles), texts, at(1))
    };
    // Both steps are a reviewer's to make, one after the other.
    let written = write("ana", &[Role::REVIEWER]);
    assert_eq!(written.map(|written| written.state), Ok(state("done")));
    // The first step someone may not make says why, not the one after it.
    let needs = |role: &str| {
        Err(Refusal::Role {
            needed: Role::new(role),
        })
    };
    assert_eq!(write("cy", &[]), needs(Role::TRANSLATOR));
    assert_eq!(write("bo", &[Role::TRANSLATOR]), needs(Role::REVIEWER));
}

#[test]
fn a_move_of_one_s_own_text_names_no_author_beside_who_moved_it() {
    let config = config("");
    let flow = Flow::of(&config, &locale("nl"));
    let source = fingerprint("Save");
    let ana = person("ana", &[Role::REVIEWER]);
    let missing = Standing::missing();
    let written = flow.write(&missing, None, &ana, (&source, &text()), at(1));
    let approved = flow
        .advance(&written.unwrap(), &state("approved"), &ana, &source, at(2))
        .unwrap();
    assert_eq!(
        (approved.by, approved.author),
        (Some(By::Person("ana".to_owned())), None)
    );
}

#[test]
fn a_move_without_a_role_is_an_engine_s_and_a_translator_s_unless_it_is_anyone_s() {
    let source = fingerprint("Save");
    let machine = state("machine");
    let outdated = Standing {
        state: state("outdated"),
        fingerprint: Some(source.clone()),
        by: Some(By::Reef),
        author: None,
        text: None,
        at: Some(at(1)),
    };
    let needed = || Refusal::Role {
        needed: Role::new(Role::TRANSLATOR),
    };
    let of = |more: &str| config(&format!("[workflow]\npreset = \"standard\"\n{more}"));
    let (closed, open) = (of(""), of("open_to = \"anyone\"\n"));
    let (closed, open) = (
        Flow::of(&closed, &locale("nl")),
        Flow::of(&open, &locale("nl")),
    );
    let nobody = person("cy", &[]);
    for standing in [&Standing::missing(), &outdated] {
        assert_eq!(closed.may(standing, &machine, &nobody), Err(needed()));
        assert_eq!(closed.moves(standing, &nobody), Vec::<&State>::new());
        assert!(open.may(standing, &machine, &nobody).is_ok());
        for role in ["translator", "reviewer", "admin"] {
            let theirs = person("ana", &[role]);
            assert!(closed.may(standing, &machine, &theirs).is_ok(), "{role}");
        }
        assert!(closed.may(standing, &machine, &engine("deepl")).is_ok());
    }
    let written = |flow: &Flow<'_>| {
        let texts = (&source, &text());
        let written = flow.write(&Standing::missing(), None, &nobody, texts, at(2));
        written.map(|written| written.state)
    };
    assert_eq!(written(&closed), Err(needed()));
    assert_eq!(written(&open), Ok(machine));
}
