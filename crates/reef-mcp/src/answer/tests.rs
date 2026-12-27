use lunarlight_redact::Redactor;
use lunarlight_secret::Secret;
use reef_config::{Check, Severity};

use super::*;

#[test]
fn what_is_counted_is_said_as_one_or_many() {
    let said = |count| Words::count(count, "key.", "keys.").0;
    assert_eq!(
        [said(0), said(1), said(2)],
        ["0 keys.", "1 key.", "2 keys."]
    );
    assert_eq!(Words::new("One.").and("Two.").0, "One. Two.");
}

#[test]
fn a_secret_is_in_no_answer_wherever_it_is() {
    let mut data = json!({
        "a": ["x hunter2-of-the-tests", 1, null, true],
        "b": { "c": "hunter2-of-the-tests" },
    });
    let known = vec![Secret::new("hunter2-of-the-tests".to_owned())];
    let redactor = Redactor::builder().known(known).build().unwrap();
    withhold(&mut data, &redactor);
    assert_eq!(
        data,
        json!({ "a": ["x [REDACTED]", 1, null, true], "b": { "c": "[REDACTED]" } })
    );
    let answer = |text: &str| Answer::new(Words::new("Here."), json!({ "a": text }));
    let (held, withheld) = (answer("hunter2-of-the-tests"), answer("[REDACTED]"));
    assert_eq!(held.outcome(&redactor), withheld.outcome(&redactor));
}

#[test]
fn an_answer_is_no_larger_than_one_may_be() {
    // `{"a":""}` is eight bytes.
    let of = |length: usize| Answer::new(Words::new("Here."), json!({ "a": "x".repeat(length) }));
    let refused = |answer: Answer| {
        let known = Redactor::builder().build().unwrap();
        answer.outcome(&known)
            == Answer::refused(
                "too_large",
                "The answer is larger than one may be. Ask for less: name fewer keys or \
                 languages, or a smaller `most`.",
                json!({}),
            )
            .outcome(&known)
    };
    assert_eq!(MOST, 65_536);
    assert!(!refused(of(MOST - 8)));
    assert!(refused(of(MOST - 7)));
}

#[test]
fn a_long_text_is_cut_and_says_how_much_is_left_out() {
    let long = "é".repeat(LONGEST + 3);
    let cut = Wording::of(Said::new("one", &long));
    assert_eq!(cut.text.chars().count(), 2_000);
    assert_eq!(cut.left_out, Some(3));
    let whole = Wording::of(Said::new("", &"é".repeat(LONGEST)));
    assert_eq!(json!(whole), json!({ "text": "é".repeat(2_000) }));
    assert_eq!(short(&long), format!("{}…", "é".repeat(2_000)));
    assert_eq!(short("a"), "a");
}

#[test]
fn a_problem_says_its_check_and_whether_it_fails() {
    let problem = |severity, when: &str| Problem {
        check: Check::Placeholders,
        severity,
        when: when.to_owned(),
        what: "`:name` is missing".to_owned(),
    };
    let found = found(&[problem(Severity::Error, ""), problem(Severity::Warn, "one")]);
    assert_eq!(
        json!(found),
        json!([
            { "code": "placeholders", "fails": true, "what": "`:name` is missing" },
            { "code": "placeholders", "fails": false, "when": "one", "what": "`:name` is missing" },
        ])
    );
}

#[test]
fn no_more_than_ten_files_are_spoken_of() {
    let every = std::iter::repeat_n(("a.json", "why"), 11);
    let said = notes(every);
    assert_eq!(said.len(), 10);
    assert_eq!(said[0], json!({ "path": "a.json", "what": "why" }));
}
