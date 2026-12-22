use proptest::prelude::*;
use reef_model::Syntax;

use super::*;

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn score(query: &str, source: &str) -> Score {
    let (query, source) = (
        Abstracted::of(query, Syntax::Plain),
        Abstracted::of(source, Syntax::Plain),
    );
    Score::of(&[(&query, &source)])
}

#[test]
fn the_distance_counts_insertions_removals_and_replacements() {
    assert_eq!(distance(&chars("kitten"), &chars("sitting")), 3);
    assert_eq!(distance(&chars(""), &chars("abc")), 3);
    assert_eq!(distance(&chars("abc"), &chars("")), 3);
    assert_eq!(distance(&chars("flaw"), &chars("lawn")), 2);
    assert_eq!(distance(&chars("same"), &chars("same")), 0);
}

#[test]
fn the_same_text_is_100_and_nothing_else_is() {
    assert_eq!(
        score("Hello :name", "Hello :name"),
        Score {
            percent: 100,
            edits: 0,
            length: 7,
            penalties: vec![],
        }
    );
    assert_eq!(score("", "").percent, 100);
}

#[test]
fn what_the_skeleton_hides_costs_a_point_each() {
    let renamed = score("Hello :name", "Hello :user");
    assert_eq!(
        (renamed.percent, renamed.penalties.as_slice()),
        (99, &[Penalty::Placeholders][..])
    );
    let everything = score(
        "Copy <b>3</b> files to :dir",
        "copy  <i>5</i> files to {dir}",
    );
    assert_eq!(
        everything.penalties,
        [
            Penalty::Placeholders,
            Penalty::Markup,
            Penalty::Numbers,
            Penalty::Written
        ]
    );
    assert_eq!(everything.percent, 96);
    assert_eq!(
        everything.to_string(),
        "96%: 0 edits in 19 characters, placeholders differ (-1), markup differs (-1), numbers differ (-1), case or spacing differs (-1)"
    );
    assert_eq!(score("Save", "save").penalties, [Penalty::Written]);
}

#[test]
fn a_score_says_why_it_is_what_it_is() {
    assert_eq!(
        score("Open the file", "Open a file").to_string(),
        "76%: 3 edits in 13 characters"
    );
    assert_eq!(
        score("Hello :name", "hello :user").to_string(),
        "98%: 0 edits in 7 characters, placeholders differ (-1), case or spacing differs (-1)"
    );
    assert_eq!(score("a", "b").to_string(), "0%: 1 edit in 1 character");
}

#[test]
fn texts_of_several_variants_are_scored_together() {
    let texts = ["one file", "other files", "one folder", "other files"]
        .map(|text| Abstracted::of(text, Syntax::Plain));
    let [one, other, one_again, other_again] = &texts;
    let both = Score::of(&[(one, one_again), (other, other_again)]);
    assert_eq!((both.edits, both.length), (3, 21));
    assert_eq!(both.percent, 85);
}

proptest! {
    #[test]
    fn a_score_is_never_above_100_nor_100_for_another_text(left in "\\PC{0,12}", right in "\\PC{0,12}") {
        let score = score(&left, &right);
        prop_assert!(score.percent <= 100);
        prop_assert_eq!(score.percent == 100, left == right);
    }

    #[test]
    fn the_distance_is_symmetric_and_bounded(left in "[a-c]{0,8}", right in "[a-c]{0,8}") {
        let (a, b) = (chars(&left), chars(&right));
        prop_assert_eq!(distance(&a, &b), distance(&b, &a));
        prop_assert!(distance(&a, &b) <= a.len().max(b.len()));
    }
}
