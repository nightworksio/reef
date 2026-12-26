//! The state sidecar: read and written to the byte.

use std::collections::BTreeMap;

use lunarlight_testkit::mutate::{Mutator, round_trips};
use lunarlight_testkit::round_trip;
use reef_model::{Key, State};
use reef_workflow::sidecar::{encode, gitattributes};
use reef_workflow::{By, Change, GITATTRIBUTES, Kept, Sidecar, SidecarError, Standing};

use crate::{at, fingerprint};

/// A standing in `state`, made by `by` at `second`, of the source `Hello`.
pub(crate) fn standing(state: &str, by: Option<By>, second: i64) -> Standing {
    Standing {
        state: State::new(state),
        fingerprint: Some(fingerprint("Hello")),
        by,
        at: Some(at(second)),
        author: None,
        text: None,
    }
}

fn ana() -> By {
    By::Person("ana".to_owned())
}

pub(crate) fn line(key: &str, standing: &Standing) -> String {
    encode(&Key::new(key), standing)
}

/// The text of a sidecar with these records, as Reef writes it.
pub(crate) fn written(records: &[(&str, &Standing)]) -> String {
    let lines: Vec<String> = records
        .iter()
        .map(|(key, standing)| line(key, standing) + "\n")
        .collect();
    lines.join("\n")
}

fn put(key: &str, was: Option<&Standing>, now: Option<&Standing>) -> Change {
    Change {
        key: Key::new(key),
        was: was.into_iter().cloned().collect(),
        now: now.cloned(),
    }
}

fn write(text: &str, changes: &[Change]) -> String {
    Sidecar::parse(text).unwrap().write(changes)
}

fn refused(text: &str) -> SidecarError {
    Sidecar::parse(text).unwrap_err()
}

#[test]
fn a_record_is_one_line_with_its_fields_in_order() {
    let reviewed = standing("reviewed", Some(ana()), 60);
    assert_eq!(
        line("auth.failed", &reviewed),
        "{\"key\":\"auth.failed\",\"state\":\"reviewed\",\
         \"fingerprint\":\"87f093923b17e8e746d700bd09ec1f68\",\
         \"by\":\"person:ana\",\"at\":\"1970-01-01T00:01:00Z\"}"
    );
    let bare = Standing {
        state: State::new("machine"),
        fingerprint: None,
        by: None,
        author: None,
        text: None,
        at: None,
    };
    assert_eq!(
        line("ctx\u{4}a \"b\"\nc", &bare),
        "{\"key\":\"ctx\\u0004a \\\"b\\\"\\nc\",\"state\":\"machine\"}"
    );
    let engine = Standing {
        by: Some(By::Engine("deepl".to_owned())),
        ..bare.clone()
    };
    let reef = Standing {
        by: Some(By::Reef),
        ..bare
    };
    assert!(line("a", &engine).ends_with(",\"by\":\"engine:deepl\"}"));
    assert!(line("a", &reef).ends_with(",\"by\":\"reef\"}"));
    // Who wrote it, where that is not who moved it last, is after who did.
    let moved = Standing {
        by: Some(By::Person("bo".to_owned())),
        author: Some(ana()),
        ..reviewed
    };
    assert_eq!(
        line("auth.failed", &moved),
        "{\"key\":\"auth.failed\",\"state\":\"reviewed\",\
         \"fingerprint\":\"87f093923b17e8e746d700bd09ec1f68\",\
         \"by\":\"person:bo\",\"author\":\"person:ana\",\"at\":\"1970-01-01T00:01:00Z\"}"
    ); // What it keeps of the text comes after who wrote it.
    let texted = Standing {
        text: Some(fingerprint("Hallo")),
        ..moved
    };
    assert_eq!(
        line("auth.failed", &texted),
        "{\"key\":\"auth.failed\",\"state\":\"reviewed\",\
         \"fingerprint\":\"87f093923b17e8e746d700bd09ec1f68\",\
         \"by\":\"person:bo\",\"author\":\"person:ana\",\
         \"text\":\"f74219c95d87c786e16967b6ce2a4514\",\"at\":\"1970-01-01T00:01:00Z\"}"
    );
}

#[test]
fn what_is_read_is_what_was_written() {
    let reviewed = standing("reviewed", Some(ana()), 60);
    let outdated = Standing {
        by: Some(By::Reef),
        author: Some(ana()),
        ..standing("outdated", None, 120)
    };
    let machine = Standing {
        state: State::new("machine"),
        fingerprint: None,
        by: Some(By::Engine("deepl".to_owned())),
        author: None,
        text: Some(fingerprint("Hallo")),
        at: None,
    };
    // An author nobody can name is kept as such.
    let rewritten = Standing {
        author: Some(By::Unknown),
        ..standing("reviewed", None, 180)
    };
    let text = written(&[
        ("a", &reviewed),
        ("b\u{4}c", &outdated),
        ("d", &machine),
        ("e", &rewritten),
    ]);
    assert!(text.contains("\"author\":\"unknown\""), "{text}");
    let kept = Sidecar::parse(&text).unwrap().kept();
    assert_eq!(kept.twice, BTreeMap::new());
    let read: Vec<(&str, &Standing)> = kept
        .standings
        .iter()
        .map(|(key, standing)| (key.as_str(), standing))
        .collect();
    assert_eq!(
        read,
        [
            ("a", &reviewed),
            ("b\u{4}c", &outdated),
            ("d", &machine),
            ("e", &rewritten)
        ]
    );
    // Written again from what was read, it is the same bytes.
    assert_eq!(written(&read), text);
}

#[test]
fn an_unchanged_sidecar_is_written_as_it_was_read() {
    let reviewed = line("a", &standing("reviewed", Some(ana()), 60));
    let machine = line("b", &standing("machine", None, 1));
    for text in [
        String::new(),
        "\n".to_owned(),
        format!("{reviewed}\n\n{machine}\n"),
        format!("{reviewed}\r\n\r\n{machine}\r\n"),
        format!("{machine}\n{reviewed}"),
        format!("\n\n{reviewed}\n  \n\n{machine}\n\n"),
    ] {
        assert_eq!(write(&text, &[]), text);
        // A change that leaves a key where it stands is no change.
        let same = Sidecar::parse(&text).unwrap().kept().standings;
        let same: Vec<Change> = same
            .iter()
            .map(|(key, standing)| put(key.as_str(), Some(standing), Some(standing)))
            .collect();
        assert_eq!(write(&text, &same), text);
    }
}

#[test]
fn a_change_rewrites_its_own_line_and_no_other() {
    let (a, b, c) = (
        standing("machine", None, 1),
        standing("reviewed", Some(ana()), 2),
        standing("approved", Some(ana()), 3),
    );
    // Written by hand: an extra blank line, and Windows line endings.
    let text = format!(
        "{}\r\n\r\n\r\n{}\r\n\r\n{}",
        line("a", &a),
        line("b", &b),
        line("c", &c)
    );
    let approved = standing("approved", Some(ana()), 9);
    assert_eq!(
        write(&text, &[put("b", Some(&b), Some(&approved))]),
        format!(
            "{}\r\n\r\n\r\n{}\r\n\r\n{}",
            line("a", &a),
            line("b", &approved),
            line("c", &c)
        )
    );
    assert_eq!(
        write(&text, &[put("c", Some(&c), Some(&approved))]),
        format!(
            "{}\r\n\r\n\r\n{}\r\n\r\n{}",
            line("a", &a),
            line("b", &b),
            line("c", &approved)
        )
    );
}

#[test]
fn a_new_key_goes_where_its_order_puts_it_with_a_blank_line_after_it() {
    let (b, d) = (
        standing("machine", None, 1),
        standing("reviewed", Some(ana()), 2),
    );
    let text = written(&[("b", &b), ("d", &d)]);
    let new = standing("approved", None, 3);
    let add = |key: &str| write(&text, &[put(key, None, Some(&new))]);
    assert_eq!(add("a"), written(&[("a", &new), ("b", &b), ("d", &d)]));
    assert_eq!(add("c"), written(&[("b", &b), ("c", &new), ("d", &d)]));
    assert_eq!(add("e"), written(&[("b", &b), ("d", &d), ("e", &new)]));
    assert_eq!(
        write(
            &text,
            &[put("e", None, Some(&new)), put("a", None, Some(&new))]
        ),
        written(&[("a", &new), ("b", &b), ("d", &d), ("e", &new)])
    );
    assert_eq!(
        write("", &[put("a", None, Some(&new))]),
        written(&[("a", &new)])
    );
    // After a last line without its ending, and after a blank one.
    let bare = line("b", &b);
    assert_eq!(
        write(&bare, &[put("c", None, Some(&new))]),
        written(&[("b", &b), ("c", &new)])
    );
    assert_eq!(
        write(&format!("{bare}\n\n"), &[put("c", None, Some(&new))]),
        written(&[("b", &b), ("c", &new)])
    );
    // A file written on Windows gets its new lines so.
    let windows = format!("{bare}\r\n");
    assert_eq!(
        write(&windows, &[put("c", None, Some(&new))]),
        format!("{bare}\r\n\r\n{}\r\n", line("c", &new))
    );
}

#[test]
fn a_removed_key_takes_a_blank_line_with_it() {
    let (a, b, c) = (
        standing("machine", None, 1),
        standing("reviewed", Some(ana()), 2),
        standing("approved", Some(ana()), 3),
    );
    let text = written(&[("a", &a), ("b", &b), ("c", &c)]);
    let remove = |keys: &[(&str, &Standing)]| {
        let changes: Vec<Change> = keys
            .iter()
            .map(|(key, was)| put(key, Some(was), None))
            .collect();
        write(&text, &changes)
    };
    assert_eq!(remove(&[("a", &a)]), written(&[("b", &b), ("c", &c)]));
    assert_eq!(remove(&[("b", &b)]), written(&[("a", &a), ("c", &c)]));
    assert_eq!(remove(&[("c", &c)]), written(&[("a", &a), ("b", &b)]));
    assert_eq!(remove(&[("a", &a), ("b", &b)]), written(&[("c", &c)]));
    assert_eq!(remove(&[("a", &a), ("b", &b), ("c", &c)]), "");
    // Removing a key that is not there changes nothing.
    assert_eq!(write(&text, &[put("z", None, None)]), text);
}

#[test]
fn a_key_two_branches_moved_is_a_conflict_until_it_is_written_once() {
    let (a, b, b2, c) = (
        standing("machine", None, 1),
        standing("reviewed", Some(ana()), 2),
        standing("approved", Some(ana()), 3),
        standing("approved", None, 4),
    );
    // What `merge=union` leaves: both branches' lines of `b`, and one of `c`
    // that both wrote alike.
    let text = format!(
        "{}\n\n{}\n{}\n\n{}\n{}\n",
        line("a", &a),
        line("b", &b),
        line("b", &b2),
        line("c", &c),
        line("c", &c)
    );
    let kept = Sidecar::parse(&text).unwrap().kept();
    assert_eq!(
        kept.twice.into_iter().collect::<Vec<_>>(),
        [(Key::new("b"), vec![b.clone(), b2.clone()])]
    );
    assert_eq!(
        kept.standings.keys().map(Key::as_str).collect::<Vec<_>>(),
        ["a", "c"]
    );
    // Someone chooses; the key is written once, where it first was.
    let settle = |now: Option<&Standing>| Change {
        was: vec![b.clone(), b2.clone()],
        ..put("b", None, now)
    };
    assert_eq!(
        write(&text, &[settle(Some(&b2))]),
        format!(
            "{}\n\n{}\n\n{}\n{}\n",
            line("a", &a),
            line("b", &b2),
            line("c", &c),
            line("c", &c)
        )
    );
    assert_eq!(
        write(&text, &[settle(None)]),
        format!(
            "{}\n\n{}\n{}\n",
            line("a", &a),
            line("c", &c),
            line("c", &c)
        )
    );
}

#[test]
fn a_line_that_is_not_a_record_is_refused_where_it_is() {
    let good = line("a", &standing("machine", None, 1));
    let error = refused(&format!("{good}\n\n<<<<<<< HEAD\n"));
    assert_eq!(error.line, 3);
    assert_eq!(error.what, "git left a conflict here");
    assert_eq!(
        error.to_string(),
        "line 3: git left a conflict here; keep the line of each key that is right, or set \
         `merge=union` for the sidecars in `.gitattributes` and merge again, so Reef shows the \
         conflicts"
    );
    let fix = "write the record as Reef does, or remove the line and run Reef again";
    for (text, what) in [
        ("{", "this is not a record: EOF while parsing an object"),
        (
            "{\"key\":\"a\",\"state\":\"b\",\"note\":\"c\"}",
            "this is not a record: unknown field `note`, expected one of `key`, `state`, \
             `fingerprint`, `by`, `author`, `text`, `at`",
        ),
        ("{\"key\":\"a\",\"state\":\"\"}", "the record has no state"),
        (
            "{\"key\":\"a\",\"state\":\"b\",\"fingerprint\":\"x\"}",
            "a fingerprint is 32 digits of lowercase hexadecimal",
        ),
        (
            "{\"key\":\"a\",\"state\":\"b\",\"by\":\"ana\"}",
            "`by` is `ana`, and not `reef`, `person:<id>` or `engine:<id>`",
        ),
        (
            "{\"key\":\"a\",\"state\":\"b\",\"by\":\"robot:x\"}",
            "`by` is `robot:x`, and not `reef`, `person:<id>` or `engine:<id>`",
        ),
        (
            "{\"key\":\"a\",\"state\":\"b\",\"author\":\"ana\"}",
            "`author` is `ana`, and not `reef`, `person:<id>` or `engine:<id>`",
        ),
        (
            "{\"key\":\"a\",\"state\":\"b\",\"by\":\"unknown\"}",
            "`by` is `unknown`, and not `reef`, `person:<id>` or `engine:<id>`",
        ),
        (
            "{\"key\":\"a\",\"state\":\"b\",\"text\":\"Hallo\"}",
            "`text` is not a fingerprint: a fingerprint is 32 digits of lowercase hexadecimal",
        ),
    ] {
        assert_eq!(
            refused(text),
            SidecarError {
                line: 1,
                what: what.to_owned(),
                fix: fix.to_owned(),
            },
            "{text}"
        );
    }
    let late = refused("{\"key\":\"a\",\"state\":\"b\",\"at\":\"noon\"}");
    assert!(
        late.what.starts_with("`at` is not a time: "),
        "{}",
        late.what
    );
}

#[test]
fn git_is_told_to_keep_both_branches_lines() {
    assert_eq!(gitattributes(".reef/state/"), GITATTRIBUTES);
    for (dir, pattern) in [
        ("i18n/state", "i18n/state/**"),
        ("./i18n//state/", "i18n/state/**"),
        (".", "**"),
        // What git reads as something else, it is told to take as it is.
        ("a*?[b", "a\\*\\?\\[b/**"),
        ("#state", "\\#state/**"),
        ("!state", "\\!state/**"),
        ("my state", "\"my state/**\""),
        ("a\tb", "\"a\tb/**\""),
        ("a\"b*", "\"a\\\"b\\\\*/**\""),
    ] {
        let line = format!("\n{pattern} merge=union\n");
        assert!(
            gitattributes(dir).ends_with(&line),
            "{}",
            gitattributes(dir)
        );
    }
}

#[test]
fn what_is_kept_is_changed_in_turn() {
    let (a, b) = (
        standing("machine", None, 1),
        standing("reviewed", Some(ana()), 2),
    );
    let mut kept = Kept::default();
    kept.twice.insert(Key::new("t"), vec![a.clone(), b.clone()]);
    kept.apply(&[
        put("a", None, Some(&a)),
        put("b", None, Some(&b)),
        put("a", Some(&a), None),
        put("t", None, Some(&b)),
    ]);
    let keys: Vec<&str> = kept.standings.keys().map(Key::as_str).collect();
    assert_eq!(keys, ["b", "t"]);
    assert!(kept.twice.is_empty());
}

#[test]
fn what_a_record_is_refused_for_is_shown_and_not_acted_on() {
    let error = refused("{\"key\":\"a\",\"state\":\"b\",\"by\":\"\\u001b[2J\\nok\"}");
    assert!(
        error
            .to_string()
            .starts_with("line 1: `by` is `\\u{1b}[2J\\nok`, and not"),
        "{error}"
    );
}

#[test]
fn a_damaged_sidecar_is_refused_or_written_as_it_was_read() {
    let text = written(&[
        ("a", &standing("machine", None, 1)),
        ("b\u{4}c", &standing("reviewed", Some(ana()), 2)),
        ("d", &standing("outdated", Some(By::Reef), 3)),
    ]);
    let sidecar = round_trip(
        |bytes: &[u8]| {
            let text = String::from_utf8(bytes.to_vec()).map_err(|error| error.to_string())?;
            Sidecar::parse(&text).map_err(|error| error.to_string())?;
            Ok::<String, String>(text)
        },
        |text: &String| Ok(write(text, &[]).into_bytes()),
    );
    let tried = Mutator::new(0x5eed)
        .text()
        .rounds(512)
        .check([("sidecar", text.as_bytes())], round_trips(&sidecar));
    assert!(tried.is_ok(), "{}", tried.unwrap_err());
}
