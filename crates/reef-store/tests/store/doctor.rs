//! What `reef doctor` says of the truth, the layer and the store together.

use lunarlight_doctor::Report;
use reef_store::{ID, check};

/// Each finding for `truth` on `layer`, with `[store]` saying `store`, as its
/// status and its sentences.
fn found(truth: &str, layer: &str, store: &str) -> Vec<String> {
    let text = format!(
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"{truth}\"\nlayer = \"{layer}\"\n\
         [store]\n{store}\n"
    );
    let config = reef_config::read("reef.toml", &text).unwrap();
    let mut report = Report::new("reef doctor");
    check("reef.toml", &config, &mut report);
    report
        .checks()
        .iter()
        .map(|checked| {
            assert_eq!(checked.id(), ID);
            let finding = checked.finding();
            let said = [Some(finding.what()), finding.means(), finding.todo()];
            let said: Vec<&str> = said.into_iter().flatten().collect();
            format!("{} {}", finding.status(), said.join(" | "))
        })
        .collect()
}

#[test]
fn each_layer_keeps_its_truth_in_its_own_store() {
    assert_eq!(
        found("files", "actions", ""),
        ["ok `files` truth is kept in the files alone on `actions`"]
    );
    assert_eq!(
        found("files", "container", ""),
        ["ok `files` truth is kept in SQLite on `container`"]
    );
    assert_eq!(
        found("store", "container", "backend = \"postgres\""),
        ["ok `store` truth is kept in Postgres on `container`"]
    );
}

#[test]
fn a_worker_serves_no_truth_until_it_has_a_branch_s_files() {
    for backend in ["", "backend = \"durable-object\""] {
        assert_eq!(
            found("store", "serverless", backend),
            [
                "fail `store` truth on Workers waits for Reef's Worker to keep a branch's files through \
             the forge | A Worker has no checkout, and which catalogs there are and how each is \
             written is in its files. | run Reef as `container`"
            ]
        );
    }
}

#[test]
fn hybrid_is_served_where_there_are_files_and_a_store() {
    assert_eq!(
        found("hybrid", "container", ""),
        ["ok `hybrid` truth is kept in SQLite on `container`"]
    );
    assert_eq!(
        found("hybrid", "container", "backend = \"postgres\""),
        ["ok `hybrid` truth is kept in Postgres on `container`"]
    );
    assert_eq!(
        found("hybrid", "actions", ""),
        [
            "fail `hybrid` truth needs a store, which the `actions` layer has none of | Nothing \
             would hold what the files are kept in step with. | run Reef as `container`, or set \
             `truth` to `files`"
        ]
    );
    assert_eq!(
        found("hybrid", "serverless", ""),
        [
            "fail `hybrid` truth on Workers waits for Reef's Worker to keep a branch's files through \
             the forge | A Worker has no checkout, and which catalogs there are and how each is \
             written is in its files. | run Reef as `container`"
        ]
    );
}

#[test]
fn workers_kv_never_holds_the_state() {
    assert_eq!(
        found("store", "serverless", "backend = \"workers-kv\""),
        [
            "fail Workers KV cannot keep Reef's state | It cannot compare and set, so two \
             people's moves would overwrite each other unseen. | set `[store] backend` to `d1` or \
             `durable-object`",
            "fail `store` truth on Workers waits for Reef's Worker to keep a branch's files through \
             the forge | A Worker has no checkout, and which catalogs there are and how each is \
             written is in its files. | run Reef as `container`"
        ]
    );
}

#[test]
fn a_backend_runs_on_its_own_layer() {
    let means = "Drafts, reviews and the conflict queue are kept in the layer's own store.";
    assert_eq!(
        found("files", "serverless", "backend = \"sqlite\""),
        [
            format!(
                "fail the `serverless` layer cannot keep its state in SQLite | {means} | set \
                 `[store] backend` to `d1` or `durable-object`, or run Reef as `container`"
            ),
            "fail `files` truth on Workers waits for Reef's Worker to keep a branch's files through \
             the forge | A Worker has no checkout, and which catalogs there are and how each is \
             written is in its files. | run Reef as `container`"
                .to_owned(),
        ]
    );
    assert_eq!(
        found("files", "container", "backend = \"files\""),
        [format!(
            "fail the `container` layer needs a store | {means} | set `[store] backend` to \
             `sqlite` or `postgres`, or run Reef as `actions`"
        )]
    );
    assert_eq!(
        found("files", "container", "backend = \"durable-object\""),
        [format!(
            "fail the `container` layer cannot keep its state in a Durable Object | {means} | set \
             `[store] backend` to `sqlite` or `postgres`, or run Reef as `serverless`"
        )]
    );
    assert_eq!(
        found("store", "actions", "backend = \"d1\""),
        [
            format!(
                "fail the `actions` layer cannot keep its state in D1 | {means} | set `[store] \
                 backend` to `files`, or run Reef as `serverless`"
            ),
            "fail `store` truth needs a store, which the `actions` layer has none of | Nothing \
             would hold the messages the files are exported from. | run Reef as `container`, or set \
             `truth` to `files`"
                .to_owned(),
        ]
    );
}
