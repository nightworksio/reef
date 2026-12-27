use lunarlight_files::{Below, Files, Kept};
use lunarlight_testkit::{FakeFiles, answered};

use super::{Answers, CACHE, MOST};
use crate::cache::Cache;
use crate::proposal::{Proposal, Said};

const LINE: &str = "{\"key\":\"a\",\"engine\":\"e\",\"texts\":[]}\n";

fn files(cache: Option<&str>) -> FakeFiles {
    let files = FakeFiles::new();
    if let Some(cache) = cache {
        let path = Below::new(CACHE).unwrap();
        let written = files.write(&path, cache.as_bytes().to_vec(), Kept::SHARED);
        answered(written).unwrap().unwrap();
    }
    files
}

fn read(files: &FakeFiles) -> Result<Answers, String> {
    answered(Answers::read(files)).unwrap()
}

fn proposal() -> Proposal {
    Proposal {
        engine: "e".to_owned(),
        texts: vec![Said::new("", "x")],
        confidence: None,
        note: None,
    }
}

#[test]
fn a_run_adds_its_new_answers_after_those_there_and_nothing_else() {
    // Read whole, up to a quarter of a gibibyte.
    assert_eq!(MOST, 256 * 1024 * 1024);
    for before in [None, Some(LINE)] {
        let answers = read(&files(before)).unwrap();
        let known = answered(answers.cache().get("a")).unwrap();
        assert_eq!(known.is_some(), before.is_some());
        answered(answers.cache().put("b", &proposal())).unwrap();
        let fresh = answers.cache().fresh();
        let added = answers.added().unwrap();
        assert_eq!(added.path, ".reef/cache/engines.jsonl");
        assert_eq!(added.before.as_deref(), before.map(str::as_bytes));
        let after = format!("{}{fresh}", before.unwrap_or_default());
        assert_eq!(String::from_utf8(added.after).unwrap(), after);
        assert!(fresh.contains("\"key\":\"b\""), "{fresh}");
    }
    assert_eq!(read(&files(Some(LINE))).unwrap().added(), None);
}

#[test]
fn a_cache_that_does_not_read_says_which_line() {
    let why = read(&files(Some("no line\n"))).unwrap_err();
    assert!(
        why.starts_with(".reef/cache/engines.jsonl: line 1: "),
        "{why}"
    );
}
