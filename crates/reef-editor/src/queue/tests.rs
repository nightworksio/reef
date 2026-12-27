use super::*;

fn listed(key: &str, translation: Option<&str>, state: &str) -> Listed {
    Listed {
        path: "lang/nl.json".to_owned(),
        key: key.to_owned(),
        source: format!("The {key}"),
        translation: translation.map(str::to_owned),
        state: state.to_owned(),
        version: "1".to_owned(),
    }
}

fn queue() -> Queue {
    Queue {
        messages: vec![
            listed("save", Some("Opslaan"), "reviewed"),
            listed("cart", None, "missing"),
            listed("bye", Some("Doei"), "machine"),
            listed("paid", None, "missing"),
        ],
        ..Queue::default()
    }
}

fn narrowed(state: Option<&str>, find: &str) -> Narrowed {
    Narrowed {
        state: state.map(str::to_owned),
        find: find.to_owned(),
    }
}

fn place(key: &str) -> Place {
    listed(key, None, "").at("nl")
}

#[test]
fn a_queue_is_narrowed_to_a_state_and_to_the_words_looked_for() {
    let keys = |state, find| {
        let found = queue().narrowed(&narrowed(state, find));
        let keys: Vec<String> = found.into_iter().map(|listed| listed.key).collect();
        keys.join(" ")
    };
    assert_eq!(keys(None, ""), "save cart bye paid");
    assert_eq!(keys(Some("missing"), ""), "cart paid");
    // In its translation, its source, its key and its catalog's path.
    assert_eq!(keys(None, "OPSLAAN"), "save");
    assert_eq!(keys(None, "the ca"), "cart");
    assert_eq!(keys(None, "paid nl.json"), "paid");
    assert_eq!(keys(Some("missing"), "opslaan"), "");
}

#[test]
fn the_messages_of_each_state_are_counted_conflicts_first() {
    let states = ["missing", "machine", "reviewed"].map(str::to_owned);
    let counts = |queue: &Queue, find| {
        let counted = queue.counts(&states, &narrowed(Some("machine"), find));
        let said = counted
            .iter()
            .map(|count| format!("{}:{}", count.state.as_deref().unwrap_or("*"), count.count));
        said.collect::<Vec<_>>().join(" ")
    };
    let mut queue = queue();
    assert_eq!(counts(&queue, ""), "*:4 missing:2 machine:1 reviewed:1");
    assert_eq!(counts(&queue, "bye"), "*:1 missing:0 machine:1 reviewed:0");
    queue.messages.push(listed("torn", Some("Los"), CONFLICT));
    assert_eq!(
        counts(&queue, ""),
        "*:5 conflict:1 missing:2 machine:1 reviewed:1"
    );
}

#[test]
fn the_ones_around_a_message_are_those_looked_for() {
    let queue = queue();
    let around = queue.around(&place("cart"), &narrowed(None, ""));
    assert_eq!(around.previous, Some(place("save")));
    assert_eq!(around.next, Some(place("bye")));
    // One that is looked for no more still has them.
    let around = queue.around(&place("bye"), &narrowed(Some("missing"), ""));
    assert_eq!(around.previous, Some(place("cart")));
    assert_eq!(around.next, Some(place("paid")));
    let around = queue.around(&place("paid"), &narrowed(Some("missing"), ""));
    assert_eq!(around.next, None);
    let around = queue.around(&place("none"), &narrowed(None, ""));
    assert_eq!(around, Around::default());
}

#[test]
fn a_message_that_was_saved_stands_where_the_save_left_it() {
    let mut queue = queue();
    queue.moved(&place("cart"), "reviewed", Some("Mandje"));
    assert_eq!(
        queue.messages[1],
        listed("cart", Some("Mandje"), "reviewed")
    );
    let before = queue.clone();
    queue.moved(&place("none"), "reviewed", None);
    assert_eq!(queue, before);
}

#[test]
fn somebody_who_comes_back_goes_on_where_they_were() {
    let back = |key, state| queue().back("lang/nl.json", key, &narrowed(state, ""));
    assert_eq!(back("bye", None), Some(2));
    assert_eq!(back("paid", Some("missing")), Some(1));
    // Translated since, it is looked for no more: the next is where it was.
    assert_eq!(back("bye", Some("missing")), Some(1));
    assert_eq!(back("save", Some("missing")), Some(0));
    // After the last, the last.
    assert_eq!(back("paid", Some("machine")), Some(0));
    assert_eq!(back("paid", Some("approved")), None);
    assert_eq!(back("none", None), None);
    assert_eq!(
        queue().back("lang/de.json", "bye", &narrowed(None, "")),
        None
    );
}
