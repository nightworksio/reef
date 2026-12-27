use super::*;
use crate::draft::tests::{message, text};

fn place(key: &str) -> Place {
    Place {
        locale: "nl".to_owned(),
        path: "lang/nl.json".to_owned(),
        key: key.to_owned(),
    }
}

/// The message at `version`, translated as `there`.
fn at(version: &str, there: &str) -> Message {
    message(version, &[""], Some(vec![text("", there)]))
}

/// `there` at version 1, with `typed` in its place.
fn typed(there: &str, typed: &str) -> Draft {
    Draft::over(&at("1", there), &[text("", typed)])
}

const NAME: &str = "reef/draft/1/ada/nl/lang%2Fnl.json/a%2Fb%20c";

#[test]
fn a_draft_is_named_by_who_typed_it_and_its_message() {
    assert_eq!(name("ada", &place("a/b c")), NAME);
}

#[test]
fn a_draft_is_kept_while_it_says_what_is_not_saved_and_holds_nothing_else() {
    let mut shelf = Shelf::default();
    shelf.put(NAME, &typed("Hallo", "Hoi"));
    let stored = shelf.stored(NAME).unwrap();
    assert_eq!(stored, r#"{"seen":"1","texts":[{"when":"","text":"Hoi"}]}"#);
    assert_eq!(shelf.names(), BTreeSet::from([NAME]));
    assert_eq!(shelf.typed(), [NAME]);
    // Typed back to what is there, it is no draft any more.
    shelf.put(NAME, &typed("Hallo", "Hallo"));
    assert_eq!(shelf.stored(NAME), None);
    assert_eq!(shelf, Shelf::default());
}

#[test]
fn what_was_typed_in_this_page_stands_where_it_was_typed() {
    let mut shelf = Shelf::default();
    shelf.put(NAME, &typed("Hallo", "Hoi"));
    let stands = |version: &str, there: &str| shelf.opened(NAME, None, &at(version, there));
    assert_eq!(
        stands("1", "Hallo"),
        Opened::Typed {
            draft: typed("Hallo", "Hoi"),
            moved: false
        }
    );
    let moved = stands("2", "Dag");
    let Opened::Typed { draft, moved: true } = moved else {
        panic!("{moved:?}");
    };
    assert_eq!(
        (draft.seen.as_str(), draft.texts()),
        ("2", vec![text("", "Hoi")])
    );
    assert_eq!(stands("2", "Hoi"), Opened::Spent);
}

#[test]
fn what_was_typed_in_a_page_that_is_closed_is_offered_back() {
    let stored = r#"{"seen":"1","texts":[{"when":"","text":"Hoi"}]}"#;
    let shelf = Shelf::of("ada", [NAME.to_owned()]);
    let opened = |stored, message: &Message| shelf.opened(NAME, stored, message);
    assert_eq!(
        opened(Some(stored), &at("1", "Hallo")),
        Opened::Offered {
            draft: typed("Hallo", "Hoi"),
            moved: false
        }
    );
    let since = opened(Some(stored), &at("2", "Dag"));
    assert!(matches!(since, Opened::Offered { moved: true, .. }));
    // What is there by now is offered to nobody, and neither is what does
    // not read.
    assert_eq!(opened(Some(stored), &at("2", "Hoi")), Opened::Spent);
    assert_eq!(opened(Some("{"), &at("1", "Hallo")), Opened::Spent);
    assert_eq!(opened(None, &at("1", "Hallo")), Opened::Fresh);
    let mut held = at("1", "Hallo");
    held.writable = false;
    assert_eq!(opened(Some(stored), &held), Opened::Fresh);
}

#[test]
fn a_draft_goes_as_it_is_saved_or_discarded_and_not_before() {
    let mut shelf = Shelf::of("ada", [NAME.to_owned()]);
    let sent = typed("Hallo", "Hoi");
    shelf.put(NAME, &sent);
    // Something else was typed while the save was under way.
    shelf.put(NAME, &typed("Hallo", "Hoi!"));
    assert!(!shelf.landed(NAME, &sent));
    assert_eq!(shelf.names(), BTreeSet::from([NAME]));
    shelf.put(NAME, &sent);
    assert!(shelf.landed(NAME, &sent));
    assert_eq!(shelf, Shelf::default());
    // A save of the text as it is there leaves nothing either.
    assert!(shelf.landed(NAME, &typed("Hallo", "Hallo")));
    shelf.put(NAME, &sent);
    shelf.stored(NAME);
    shelf.discard(NAME);
    assert_eq!(shelf, Shelf::default());
}

#[test]
fn the_drafts_of_a_person_are_theirs_alone() {
    let other = name("ada-2", &place("a"));
    let names = [NAME.to_owned(), other.clone(), "theme".to_owned()];
    let shelf = Shelf::of("ada", names.clone());
    assert_eq!(shelf.names(), BTreeSet::from([NAME]));
    assert_eq!(shelf.typed(), Vec::<String>::new());
    assert_eq!(
        Shelf::of("ada-2", names).names(),
        BTreeSet::from([other.as_str()])
    );
}

#[test]
fn a_comment_that_was_begun_stands_until_it_is_sent() {
    let mut shelf = Shelf::default();
    assert_eq!(shelf.begun(NAME), "");
    shelf.begin(NAME, "Is this".to_owned());
    shelf.begin("other", "Hm".to_owned());
    assert_eq!((shelf.begun(NAME), shelf.unsent()), ("Is this", 2));
    // It is no draft of a translation, and the storage gets none of it.
    assert_eq!(shelf.names(), BTreeSet::new());
    assert_eq!(shelf.stored(NAME), None);
    // Something else was typed while it was sent.
    shelf.sent(NAME, "Is");
    assert_eq!(shelf.begun(NAME), "Is this");
    shelf.sent(NAME, "Is this");
    assert_eq!((shelf.begun(NAME), shelf.unsent()), ("", 1));
    shelf.begin("other", "  ".to_owned());
    assert_eq!(shelf.unsent(), 0);
}
