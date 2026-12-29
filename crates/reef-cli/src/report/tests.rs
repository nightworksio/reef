use lunarlight_secret::Secret;
use reef_engines::Problem;
use reef_engines::project::{Came, Note, Reported, Translated};
use reef_model::{Key, State};

use super::*;

fn reported(key: &str, came: Came) -> Reported {
    Reported {
        path: "lang/de.json".to_owned(),
        locale: "de".parse().unwrap(),
        key: Key::new(key),
        came,
        errors: Vec::new(),
    }
}

const TOKEN: &str = "ghs_job_token_of_the_test";

fn redactor() -> Redactor {
    let known = vec![Secret::new(TOKEN.to_owned())];
    Redactor::builder().known(known).build().unwrap()
}

fn said(spent: u64) -> Said {
    Said {
        notes: Vec::new(),
        unbuilt: Vec::new(),
        spent,
        redactor: redactor(),
    }
}

#[test]
fn each_thing_that_came_of_a_run_is_said() {
    let warning = Problem {
        check: reef_config::Check::Length,
        severity: reef_config::Severity::Warn,
        when: String::new(),
        what: "it is longer than 10".to_owned(),
    };
    let translated = Translated {
        files: Vec::new(),
        messages: vec![
            reported(
                "a",
                Came::Written {
                    engine: "libre".to_owned(),
                    state: State::new("machine"),
                    warnings: vec![warning],
                },
            ),
            reported("b", Came::Failed(Vec::new())),
            reported(
                "g",
                Came::Failed(vec![Problem {
                    check: reef_config::Check::Placeholders,
                    severity: reef_config::Severity::Error,
                    when: String::new(),
                    what: "`:when` is missing".to_owned(),
                }]),
            ),
            reported("c", Came::Refused("its file cannot take it".to_owned())),
            reported("d", Came::Queued),
            reported("e", Came::Stopped),
            reported("f", Came::Stopped),
        ],
    };
    let (code, text) = said(120).finish(&translated, &Delivered::Nothing, false);
    assert_eq!(code, 1);
    for line in [
        "`a` into de: it is longer than 10",
        "`b` into de is not written: no engine proposed one",
        "`g` into de is not written: `:when` is missing",
        "`c` into de is not written: its file cannot take it",
        "1 translated into de",
        "1 into de wait for a person: d",
        "2 into de were not asked for: e, f",
        "the engines were asked for about 120 tokens",
        "nothing was to be written",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    let markdown = said(0).markdown(&translated);
    assert!(markdown.contains("no engine proposed one"), "{markdown}");
    assert!(!markdown.contains("tokens"), "{markdown}");
}

#[test]
fn a_pull_request_says_what_was_translated_and_no_secret() {
    let refused = format!("its file holds {TOKEN}");
    let translated = Translated {
        files: Vec::new(),
        messages: vec![reported("c", Came::Refused(refused))],
    };
    let text = crate::forge::Upstream::text(&translated, &redactor(), &said(0));
    assert!(text.contains("into de is not written"), "{text}");
    assert!(!text.contains(TOKEN), "{text}");
}

#[test]
fn where_the_files_went_is_said() {
    let translated = Translated::default();
    let cases = [
        (
            Delivered::Files(vec![(
                "a.json".to_owned(),
                "it cannot be written".to_owned(),
            )]),
            "not written: it cannot be written",
            1,
        ),
        (Delivered::Files(Vec::new()), "", 0),
        (
            Delivered::Branch {
                branch: "reef/x".to_owned(),
                pull: None,
            },
            "committed to `reef/x`",
            0,
        ),
        (
            Delivered::Branch {
                branch: "reef/x".to_owned(),
                pull: Some("https://forge.example/pull/7".to_owned()),
            },
            "committed to `reef/x`, in the pull request https://forge.example/pull/7",
            0,
        ),
        (
            Delivered::Undelivered("refused".to_owned()),
            "nothing was committed: refused",
            1,
        ),
    ];
    for (delivered, line, exit) in cases {
        let (code, text) = said(0).finish(&translated, &delivered, true);
        assert_eq!(code, exit, "{text}");
        assert!(text.contains(line), "{line}: {text}");
    }
}

#[test]
fn no_secret_is_said_however_the_report_is_rendered() {
    let translated = Translated {
        files: Vec::new(),
        messages: vec![
            reported(
                &format!("a_{TOKEN}"),
                Came::Refused(format!("the forge said *{TOKEN}*")),
            ),
            reported(&format!("b_{TOKEN}"), Came::Queued),
        ],
    };
    let said = Said {
        notes: vec![Note {
            path: format!("lang/{TOKEN}.json"),
            what: format!("it held _{TOKEN}_"),
        }],
        ..said(0)
    };
    let refused = Delivered::Undelivered(format!("the forge said {TOKEN}"));
    let (_, text) = said.finish(&translated, &refused, true);
    let markdown = said.markdown(&translated);
    for rendered in [&text, &markdown] {
        // Neither as it is, nor as Markdown or an annotation escapes it.
        for part in [
            "job_token",
            "job\\_token",
            "token_of",
            "of\\_the",
            "job%5Ftoken",
        ] {
            assert!(!rendered.contains(part), "{part}: {rendered}");
        }
    }
}
