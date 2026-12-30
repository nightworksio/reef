use lunarlight_testkit::{ScriptedHttp, answered};

use super::*;
use crate::testing::Heard;

const PROJECT_OF: &str = "[project]\nsource = \"en\"\nlayer = \"serverless\"\n";
const LONG: &str = "0123456789abcdef0123456789abcdef";

const ALL: [(&str, &str); 6] = [
    (URL, "https://translate.example"),
    (reef_auth::KEY, LONG),
    (FORGE, "forgejo"),
    (REPOSITORY, "acme/app"),
    (BRANCH, "translations"),
    (TOKEN, "token-of-the-forge"),
];

fn read(project: &str, of: &[(&str, &str)]) -> Result<Told, String> {
    let config = [(CONFIG, project)];
    Told::read(&|name| {
        let mut all = of.iter().chain(&config);
        all.find(|one| one.0 == name).map(|one| one.1.to_owned())
    })
}

/// What the Worker is told with `of`, and what it asks of a mail's service.
fn settings(project: &str, of: &[(&str, &str)]) -> Result<Settings, String> {
    let told = read(project, of)?;
    let service = Arc::new(ScriptedHttp::default());
    let ways = Ways::api(Arc::clone(&service));
    let settings = answered(told.settings(ways, &Heard::default().log())).unwrap();
    service.finish().unwrap();
    settings
}

fn why<T>(read: Result<T, String>) -> String {
    read.map(|_| ()).unwrap_err()
}

#[test]
fn a_worker_without_its_project_is_none() {
    let none = Told::read(&|_| None);
    assert_eq!(
        why(none),
        "REEF_TOML is not set: deploy the Worker with the project's reef.toml"
    );
    assert!(why(read("[project", &[])).contains("reef.toml"));
}

#[test]
fn what_a_worker_cannot_serve_is_refused_as_the_doctor_says_it() {
    assert_eq!(
        why(read(
            "[project]\nsource = \"en\"\nlayer = \"container\"\n",
            &[]
        )),
        "`layer` in `[project]` is `container`, and a Worker is `serverless`: set it, and `reef \
         doctor` says what that layer does not serve"
    );
    for (more, said) in [
        (
            "truth = \"store\"\n",
            "`store` truth is not served on Workers yet",
        ),
        (
            "truth = \"hybrid\"\n",
            "`hybrid` truth is not served on Workers yet",
        ),
        (
            "[store]\nbackend = \"workers-kv\"\n",
            "Workers KV cannot keep Reef's state",
        ),
        (
            "[store]\nbackend = \"sqlite\"\n",
            "cannot keep its state in SQLite",
        ),
        ("[context]\nlevel = 3\n", ""),
        (
            "[editor]\nauth = [\"oidc\"]\n[editor.oidc]\nclient_id = \"c\"\n\
             issuer = \"https://id.example\"\n",
            "signing in at an OpenID provider, which the serverless layer cannot serve",
        ),
    ] {
        let read = read(&format!("{PROJECT_OF}locales = [\"nl\"]\n{more}"), &[]);
        let why = why(read);
        assert!(why.contains(said), "{more}: {why}");
        assert!(why.contains("; "), "{why}");
    }
}

#[test]
fn its_state_is_in_d1_unless_a_durable_object_is_named() {
    let kept = |more: &str| read(&format!("{PROJECT_OF}{more}"), &[]).unwrap().kept();
    assert_eq!(kept(""), Kept::Database);
    assert_eq!(kept("[store]\nbackend = \"d1\"\n"), Kept::Database);
    assert_eq!(
        kept("[store]\nbackend = \"durable-object\"\n"),
        Kept::Object
    );
}

#[test]
fn a_project_is_named_or_the_one_of_its_store() {
    let named = |of: &[(&str, &str)]| read(PROJECT_OF, of).unwrap().space().project().to_owned();
    assert_eq!(named(&[]), "default");
    assert_eq!(named(&[(PROJECT, "")]), "default");
    assert_eq!(named(&[(PROJECT, "app")]), "app");
}

#[test]
fn an_engine_s_key_is_read_and_every_secret_of_the_worker_s_own_is_told_apart() {
    let project =
        format!("{PROJECT_OF}[[engine]]\nid = \"a\"\nkind = \"deepl\"\nsecret = \"DEEPL_KEY\"\n");
    let given = [
        ("DEEPL_KEY", "of-the-engine"),
        ("UNNAMED", "of-nobody"),
        (URL, "https://translate.example"),
        (TOKEN, "own-1"),
        (reef_auth::KEY, "own-2"),
        ("POSTMARK_TOKEN", "own-3"),
        ("RESEND_API_KEY", "own-4"),
        ("MAILGUN_API_KEY", "own-5"),
        ("REEF_GITHUB_SECRET", "own-6"),
        ("REEF_GITLAB_SECRET", "own-7"),
        ("REEF_FORGEJO_SECRET", "own-8"),
        ("REEF_OIDC_SECRET", "own-9"),
        (reef_auth::OLD_KEYS, " own-10 ,, own-11"),
    ];
    let told = read(&project, &given).unwrap();
    assert_eq!(told.get("DEEPL_KEY"), Some("of-the-engine"));
    assert_eq!(told.get("UNNAMED"), None);
    let mut own = told.own();
    own.sort_by_key(|own| own.trim_start_matches("own-").parse::<u8>().unwrap());
    let each: Vec<String> = (1..=11).map(|at| format!("own-{at}")).collect();
    assert_eq!(own, each);
    assert_eq!(format!("{told:?}"), "Told { .. }");
}

#[test]
fn each_setting_is_read_and_a_forge_is_at_its_public_api_unless_said() {
    let at = |more: &[(&str, &str)]| {
        let of: Vec<(&str, &str)> = more.iter().chain(&ALL).copied().collect();
        settings(PROJECT_OF, &of).unwrap()
    };
    let told = at(&[]);
    assert_eq!(told.url, "https://translate.example");
    assert_eq!(told.key.expose(), LONG);
    assert_eq!(told.at.branch, "translations");
    assert_eq!(
        told.at.repository.url(),
        "https://codeberg.org/api/v1/repos/acme/app"
    );
    // A whole tree of a large repository is read, in one answer or in pages.
    let read = told.at.repository.api().read_within();
    let read = (read.most_items(), read.most_pages(), read.most_answer());
    assert_eq!(read, (100_000, 2_000, 33_554_432));
    assert!(told.at.directory.is_none());
    assert!(told.outbox.is_none());
    assert!(told.providers.is_empty());
    let own = at(&[(API, "https://git.example/api/v1"), (DIRECTORY, "apps/web")]);
    assert_eq!(
        own.at.repository.url(),
        "https://git.example/api/v1/repos/acme/app"
    );
    assert_eq!(own.at.directory.unwrap().as_str(), "apps/web");
    let hub = at(&[(FORGE, "github")]).at;
    assert_eq!(
        hub.repository.url(),
        "https://api.github.com/repos/acme/app"
    );
}

#[test]
fn what_is_missing_is_named_at_once_and_only_where_it_is_asked_for() {
    assert_eq!(
        why(settings(PROJECT_OF, &[])),
        format!(
            "6 settings cannot be used: REEF_URL is missing; REEF_KEY is missing; REEF_FORGE is \
             missing; REEF_REPOSITORY is missing; REEF_BRANCH is missing; REEF_FORGE_TOKEN is \
             missing. What each is: {SETTINGS}"
        )
    );
    let offers = format!(
        "{PROJECT_OF}[editor]\nauth = [\"magic-link\", \"github\"]\n[editor.github]\n\
         client_id = \"a\"\n"
    );
    assert_eq!(
        why(settings(&offers, &ALL)),
        format!(
            "3 settings cannot be used: MAIL_THROUGH is missing; MAIL_FROM is missing; \
             REEF_GITHUB_SECRET is missing. What each is: {SETTINGS}"
        )
    );
    let mailed = [
        ("MAIL_THROUGH", "postmark"),
        ("MAIL_FROM", "reef@example.test"),
        ("POSTMARK_TOKEN", "k"),
        ("REEF_GITHUB_SECRET", "s3cr3t"),
    ];
    let all: Vec<(&str, &str)> = mailed.iter().chain(&ALL).copied().collect();
    let told = settings(&offers, &all).unwrap();
    assert!(told.outbox.is_some());
    assert_eq!(told.providers[&SignIn::Github].expose(), "s3cr3t");
    // No mail server is reached from here, and one is refused by its name.
    let smtp: Vec<(&str, &str)> = [("MAIL_THROUGH", "smtp")]
        .iter()
        .chain(&all)
        .copied()
        .collect();
    let refused = why(settings(&offers, &smtp));
    assert!(
        refused.starts_with("1 setting cannot be used: MAIL_THROUGH is not postmark"),
        "{refused}"
    );
}

#[test]
fn a_setting_that_names_nothing_is_said_without_its_value() {
    for (name, value) in [
        (FORGE, "s3cr3t"),
        (API, "http://s3cr3t.example"),
        (TOKEN, "s3cr3t s3cr3t\n"),
        (REPOSITORY, "s3cr3t"),
        (DIRECTORY, "../s3cr3t"),
    ] {
        let of: Vec<(&str, &str)> = [(name, value)].iter().chain(&ALL).copied().collect();
        let refused = why(settings(PROJECT_OF, &of));
        assert!(refused.starts_with(name), "{refused}");
        assert!(!refused.contains("s3cr3t"), "{refused}");
    }
}

#[test]
fn the_template_s_own_project_is_one_a_worker_serves() {
    let template = include_str!("../../../../deploy/worker/reef.toml");
    assert_eq!(read(template, &[]).unwrap().kept(), Kept::Database);
}
