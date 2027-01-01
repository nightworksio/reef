use lunarlight_secret::Secret;
use lunarlight_testkit::answered;

use super::*;
use crate::testing::{Hub, TOKEN};
use crate::told::repository;

/// Has `hub`'s branch have one commit that the repository's `main` lacks, and
/// the forge open pull requests.
fn ahead(hub: &Hub) {
    hub.bases(Some("main"), Some(1));
    hub.opens();
}

/// How many pull requests were opened once one is kept as `settings` say, or
/// why not.
fn asks(hub: &Hub, settings: &Publish) -> Result<usize, String> {
    let api = Some("https://git.example/api/v1");
    let token = Secret::new(TOKEN.to_owned());
    let publisher = Publisher {
        http: hub.clone(),
        repository: repository("forgejo", api, "acme/app", token).unwrap(),
        base: "translations".to_owned(),
        directory: None,
    };
    answered(publisher.pull(settings)).unwrap()?;
    Ok(hub.made().len())
}

fn of(base: Option<&str>) -> Publish {
    Publish {
        base: base.map(str::to_owned),
        title: "Translate".to_owned(),
        ..Publish::default()
    }
}

#[test]
fn one_is_opened_into_the_base_and_left_to_follow_its_branch() {
    let hub = Hub::holding(&[("lang/en.json", "{}")]);
    ahead(&hub);
    assert_eq!(asks(&hub, &of(None)), Ok(1));
    let (path, pull) = hub.made().pop().unwrap();
    assert_eq!(path, "/pulls");
    assert_eq!(pull["title"], "Translate");
    assert_eq!(
        (&pull["head"], &pull["base"]),
        (&"translations".into(), &"main".into())
    );
    assert!(
        pull["body"]
            .as_str()
            .unwrap()
            .starts_with("What was translated in Reef.")
    );
    // It is open, and brings what comes to the branch too.
    hub.pushes("lang/nl.json", Some("{}"));
    assert_eq!(asks(&hub, &of(None)), Ok(1));
    // Into another base it is another one.
    assert_eq!(asks(&hub, &of(Some("next"))), Ok(2));
    assert_eq!(hub.made()[1].1["base"], "next");
}

#[test]
fn what_was_merged_or_declined_is_not_brought_again_until_the_next_edit() {
    for settled in ["merged", "closed"] {
        let hub = Hub::holding(&[("lang/en.json", "{}")]);
        ahead(&hub);
        assert_eq!(asks(&hub, &of(None)), Ok(1));
        // Merged as one new commit, the branch still has one of its own.
        hub.stands(settled);
        assert_eq!(asks(&hub, &of(None)), Ok(1), "{settled}");
        hub.pushes("lang/nl.json", Some("{}"));
        assert_eq!(asks(&hub, &of(None)), Ok(2), "{settled}");
    }
}

#[test]
fn a_branch_that_brings_nothing_has_none() {
    let hub = Hub::holding(&[("lang/en.json", "{}")]);
    ahead(&hub);
    hub.bases(Some("main"), Some(0));
    assert_eq!(asks(&hub, &of(None)), Ok(0));
    // Nor has one that is edited where it is merged.
    hub.bases(Some("translations"), Some(1));
    assert_eq!(asks(&hub, &of(None)), Ok(0));
    assert_eq!(asks(&hub, &of(Some("translations"))), Ok(0));
}

#[test]
fn why_none_is_opened_is_said_with_what_to_do() {
    let hub = Hub::holding(&[("lang/en.json", "{}")]);
    hub.bases(Some("main"), Some(1));
    let why = asks(&hub, &of(None)).unwrap_err();
    assert!(
        why.ends_with(
            "; let REEF_FORGE_TOKEN write pull requests, or set `into = \"commit\"` in \
             `[publish]` and open them yourself"
        ),
        "{why}"
    );
    hub.bases(None, Some(1));
    assert_eq!(
        asks(&hub, &of(None)).unwrap_err(),
        "the repository names no default branch; set `[publish] base`"
    );
    hub.bases(Some("main"), None);
    assert_eq!(
        asks(&hub, &of(None)).unwrap_err(),
        "there is no branch `main`; set `[publish] base`"
    );
    hub.bases(Some("main"), Some(1));
    hub.closes();
    let why = asks(&hub, &of(None)).unwrap_err();
    assert!(!why.contains("REEF_FORGE_TOKEN"), "{why}");
    hub.falls();
    let why = asks(&hub, &of(None)).unwrap_err();
    assert!(
        why.contains("503") && !why.contains("REEF_FORGE_TOKEN"),
        "{why}"
    );
}
