use super::*;

pub(crate) fn text(when: &str, text: &str) -> Text {
    Text {
        when: when.to_owned(),
        text: text.to_owned(),
    }
}

/// A message at `version` whose language needs a text for each of `asked`,
/// translated as `there`.
pub(crate) fn message(version: &str, asked: &[&str], there: Option<Vec<Text>>) -> Message {
    Message {
        path: "lang/nl.json".to_owned(),
        key: "cart".to_owned(),
        source: vec![text("one", "One item"), text("other", ":n items")],
        translation: there,
        asked: asked.iter().map(|when| (*when).to_owned()).collect(),
        state: "machine".to_owned(),
        moves: Vec::new(),
        writable: true,
        version: version.to_owned(),
        problems: Vec::new(),
    }
}

fn found(when: &str) -> Found {
    Found {
        severity: "error".to_owned(),
        when: when.to_owned(),
        what: "no".to_owned(),
    }
}

#[test]
fn a_draft_has_each_text_the_language_needs_and_each_there_is() {
    let there = vec![text("other", "dingen"), text("many", "veel")];
    let mut draft = Draft::of(&message("1", &["one", "other"], Some(there)));
    let shown: Vec<_> = draft
        .fields
        .iter()
        .map(|field| (field.when.as_str(), field.text.as_str(), field.asked))
        .collect();
    let expected = [
        ("one", "", true),
        ("other", "dingen", true),
        ("many", "veel", false),
    ];
    assert_eq!(shown, expected);
    assert!(!draft.changed());
    let waits = ["one", "other", "none"].map(|when| draft.waits(when));
    assert_eq!(waits, [true, false, false]);
    // A text nobody wrote is left out, and what is there is sent as it is.
    assert_eq!(
        draft.texts(),
        [text("other", "dingen"), text("many", "veel")]
    );
    draft.write("one", "ding".to_owned());
    draft.write("many", String::new());
    draft.write("none", "nowhere".to_owned());
    assert!(draft.changed());
    assert!(!draft.waits("one") && !draft.waits("many"));
    assert_eq!(
        draft.texts(),
        [text("one", "ding"), text("other", "dingen")]
    );
    // A text the language needs is sent empty, which the checks refuse, and
    // never taken out unsaid.
    draft.write("other", String::new());
    assert_eq!(draft.texts(), [text("one", "ding"), text("other", "")]);
}

#[test]
fn what_was_typed_stands_over_a_message_that_moved() {
    let typed = [
        text("one", "ding"),
        text("few", "wat"),
        text("two", ""),
        text("other", "dingen"),
    ];
    let now = message("2", &["one", "other"], Some(vec![text("other", "zaken")]));
    let mut draft = Draft::over(&now, &typed);
    assert_eq!(draft.seen, "2");
    assert!(draft.changed());
    let kept = [
        text("one", "ding"),
        text("other", "dingen"),
        text("few", "wat"),
    ];
    assert_eq!(draft.texts(), kept);
    // One that is new to the message is emptied to take it out.
    draft.write("few", String::new());
    assert_eq!(draft.texts(), kept[..2]);
    // A text typed empty is empty over the one there.
    let emptied = Draft::over(&now, &[text("one", "ding")]);
    assert_eq!(emptied.texts(), [text("one", "ding"), text("other", "")]);
}

#[test]
fn each_text_is_beside_what_is_said_of_it() {
    let now = message("1", &["one", "few", "other"], None);
    let problems = [found("one"), found("two"), found("one")];
    assert_eq!(about(&problems, "one").len(), 2);
    assert_eq!(besides(&problems, &Draft::of(&now)), [found("two")]);
}

#[test]
fn a_text_from_beside_is_put_into_the_field_of_its_condition() {
    let there = Some(vec![text("other", "dingen")]);
    let mut draft = Draft::of(&message("1", &["one", "few", "other"], there));
    draft.write("few", "wat".to_owned());
    let before = draft.typed();
    assert_eq!(
        before,
        [text("one", ""), text("few", "wat"), text("other", "dingen")]
    );
    let found = [text("one", "ding"), text("many", "veel")];
    assert!(draft.takes(&found));
    assert!(!draft.takes(&found[1..]));
    assert!(!draft.takes(&[]));
    draft.put(&found);
    assert_eq!(
        draft.typed(),
        [
            text("one", "ding"),
            text("few", "wat"),
            text("other", "dingen")
        ]
    );
    // What was there is put back whole, what was empty too.
    draft.put(&before);
    assert_eq!(draft.typed(), before);
}
