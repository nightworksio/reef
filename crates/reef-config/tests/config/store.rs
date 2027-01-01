//! `[store]`: how often a Worker brings it and the files together.

use crate::config;

#[test]
fn a_worker_syncs_as_often_as_it_is_told_within_a_day() {
    let every = |more: &str| {
        let text = format!("[project]\nsource = \"en\"\n[store]\n{more}\n");
        config(&text).store.syncs_every()
    };
    assert_eq!(every(""), 15);
    assert_eq!(every("sync_minutes = 1"), 1);
    assert_eq!(every("sync_minutes = 1440"), 1440);
    for wrong in [0, 1441] {
        let text = format!("[project]\nsource = \"en\"\n[store]\nsync_minutes = {wrong}\n");
        let errors = reef_config::read("reef.toml", &text).unwrap_err();
        let said = errors.to_string();
        for part in [
            "reef.toml:4:",
            "the files and the store cannot be brought together that often",
            "write a number of minutes from 1 to 1440, which is a day",
        ] {
            assert!(said.contains(part), "{said}");
        }
    }
}

#[test]
fn a_worker_has_something_to_keep_unless_it_only_commits_to_its_branch() {
    for (truth, into, kept) in [
        ("files", "pull", true),
        ("files", "commit", false),
        ("store", "commit", true),
        ("hybrid", "commit", true),
        ("store", "pull", true),
    ] {
        let text = format!(
            "[project]\nsource = \"en\"\ntruth = \"{truth}\"\n[publish]\ninto = \"{into}\"\n"
        );
        assert_eq!(config(&text).is_kept(), kept, "{truth} {into}");
    }
}
