use http::{Method, Request, StatusCode};
use lunarlight_egress::NoResolver;
use lunarlight_moth::TestHost;
use lunarlight_store::{Kv as _, SqlKv};
use lunarlight_store_sqlite::Sqlite;

use super::*;
use crate::testing::{Heard, Hub, ISSUER, TOKEN};

const PROJECT: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\nlayer = \"serverless\"\n\
    [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\
    [[engine]]\nid = \"unset\"\nkind = \"deepl\"\nsecret = \"DEEPL_KEY\"\n\
    [publish]\ntitle = \"Translate\"\n";

/// 32 characters, the fewest a key of links has.
const LONG: &str = "0123456789abcdef0123456789abcdef";

const VARS: [(&str, &str); 8] = [
    ("REEF_TOML", PROJECT),
    ("REEF_URL", "https://translate.example"),
    ("REEF_KEY", LONG),
    ("REEF_FORGE", "forgejo"),
    ("REEF_FORGE_API", "https://git.example/api/v1"),
    ("REEF_REPOSITORY", "acme/app"),
    ("REEF_BRANCH", "translations"),
    ("REEF_FORGE_TOKEN", TOKEN),
];

/// The Worker told `VARS`, with `more` in place of what they say, asking `hub`
/// for all it asks: one with no client where there is none.
fn served(
    more: &[(&str, &str)],
    hub: Option<&Hub>,
    sql: &CurrentSql,
    heard: &Heard,
) -> Result<Served, String> {
    let told = Told::read(&|name| {
        let mut all = more.iter().chain(&VARS);
        all.find(|one| one.0 == name).map(|one| one.1.to_owned())
    })?;
    let network = |policy| {
        let hub = hub.cloned().ok_or("no client here")?;
        Ok::<_, &str>(Egress::new(hub, NoResolver, outward(policy)))
    };
    waited(told.served(sql.clone(), network, heard.log()))
}

/// What `future` comes to, on a runtime of this thread's, which the database's
/// own thread is waited for on.
fn waited<F: Future>(future: F) -> F::Output {
    let runtime = tokio::runtime::Builder::new_current_thread().build();
    runtime.unwrap().block_on(future)
}

fn get(host: &TestHost<Server>, uri: &str) -> (StatusCode, String) {
    let request = Request::builder().method(Method::GET).uri(uri);
    let request = request.body(Vec::new()).unwrap();
    let response = waited(host.answer(request));
    let status = response.status();
    (status, String::from_utf8(response.into_body()).unwrap())
}

#[test]
fn a_worker_answers_its_pages_to_anybody_and_the_project_to_nobody_unknown() {
    let (hub, heard) = (Hub::holding(&[("lang/en.json", "{}")]), Heard::default());
    let sql = CurrentSql::new(Sqlite::in_memory().unwrap());
    let Served { app, jobs } = served(&[], Some(&hub), &sql, &heard).unwrap();
    let host = waited(TestHost::start(app)).unwrap();
    assert_eq!(get(&host, "/health"), (StatusCode::OK, "ok".to_owned()));
    assert_eq!(get(&host, "/sign-in").0, StatusCode::OK);
    for route in [
        "/api/project",
        "/api/queue?locale=nl",
        "/api/conflicts?locale=nl",
    ] {
        assert_eq!(get(&host, route).0, StatusCode::UNAUTHORIZED, "{route}");
    }
    // None of it reached the forge.
    assert_eq!(hub.asked(), 0);
    // An engine without its key is named, and served without.
    let said = heard.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("the engine `unset` cannot be asked: its key: "));
    // One with its key is not.
    let heard = Heard::default();
    assert!(served(&[("DEEPL_KEY", "of-the-engine")], Some(&hub), &sql, &heard).is_ok());
    assert_eq!(heard.said(), Vec::<String>::new());
    // What the application keeps is there once it started.
    assert_eq!(waited(jobs.lay_out()).unwrap(), 0);
    let kv = SqlKv::new(sql, STORE);
    assert_eq!(waited(kv.lay_out()).unwrap(), 0);
    assert!(waited(kv.get(&["none".to_owned()])).unwrap().is_none());
}

#[test]
fn a_worker_asks_an_openid_provider_how_it_is_signed_in_at_before_it_answers() {
    let more = format!(
        "[editor]\nauth = [\"oidc\"]\n[editor.oidc]\nclient_id = \"reef-1\"\n\
         issuer = \"{ISSUER}\"\n"
    );
    let project = format!("{PROJECT}{more}");
    let told = [
        ("REEF_TOML", project.as_str()),
        ("REEF_OIDC_SECRET", "s3cr3t-of-oidc"),
    ];
    let (hub, heard) = (Hub::default(), Heard::default());
    let sql = CurrentSql::new(Sqlite::in_memory().unwrap());
    // One that does not say it stops the Worker, with no secret quoted.
    let why = served(&told, Some(&hub), &sql, &heard).map(|_| ());
    let why = why.unwrap_err();
    assert!(
        why.contains(&format!("`{ISSUER}` does not say how: ")),
        "{why}"
    );
    assert!(!why.contains("s3cr3t"), "{why}");
    // Once it does, whoever signs in is sent there.
    hub.issues(serde_json::json!({
        "issuer": ISSUER,
        "authorization_endpoint": format!("{ISSUER}/authorize"),
        "token_endpoint": format!("{ISSUER}/token"),
        "jwks_uri": format!("{ISSUER}/keys"),
        "response_types_supported": ["code"],
    }));
    let Served { app, .. } = served(&told, Some(&hub), &sql, &heard).unwrap();
    assert_eq!(hub.asked(), 2);
    let host = waited(TestHost::start(app)).unwrap();
    let (status, ways) = get(&host, "/auth/ways");
    assert_eq!(status, StatusCode::OK);
    assert!(ways.contains("oidc"), "{ways}");
}

#[test]
fn a_worker_that_is_told_wrong_is_not_built_and_says_what() {
    let (hub, heard) = (Hub::default(), Heard::default());
    let sql = CurrentSql::new(Sqlite::in_memory().unwrap());
    let why = |more: &[(&str, &str)]| {
        served(more, Some(&hub), &sql, &heard)
            .map(|_| ())
            .unwrap_err()
    };
    assert!(why(&[("REEF_URL", "ftp://x")]).starts_with("the sign-in cannot be set up: "));
    assert!(why(&[("REEF_KEY", "short")]).starts_with("REEF_KEY is shorter than 32 characters"));
    assert!(why(&[("REEF_BRANCH", "..")]).contains("branch"));
    let taken = why(&[("DEEPL_KEY", TOKEN)]);
    assert!(
        taken.contains("the engine `unset` is given the forge's token"),
        "{taken}"
    );
    let alone = served(&[], None, &sql, &heard).map(|_| ());
    assert_eq!(alone.unwrap_err(), "no client here");
}

#[test]
fn a_commit_is_called_what_a_project_publishes_by_and_is_made_below_its_directory() {
    let hub = Hub::holding(&[("apps/web/lang/en.json", "{}")]);
    let told = |directory: Option<&str>| {
        let api = lunarlight_forge::Api::at(
            lunarlight_forge::Forge::Forgejo,
            "https://git.example/api/v1",
        );
        At {
            repository: api.unwrap().repository("acme/app").unwrap(),
            branch: "translations".to_owned(),
            directory: directory.map(|path| lunarlight_files::Below::new(path).unwrap()),
        }
    };
    let files = |directory| {
        format!(
            "{:?}",
            branch(told(directory), "Translate", hub.clone()).unwrap()
        )
    };
    assert!(files(Some("apps/web")).contains("root: \"apps/web\""));
    assert!(files(None).contains("root: \"\""));
    // A store is published into the same branch, below the same directory.
    let config = reef_config::read("reef.toml", PROJECT).unwrap();
    for directory in [Some("apps/web"), None] {
        let into = publisher(&config, &told(directory), hub.clone()).unwrap();
        assert_eq!(into.base, "translations");
        assert_eq!(into.directory.as_deref(), directory);
    }
    let blank = branch(told(None), " ", hub.clone());
    assert!(blank.unwrap_err().contains("blank"));
}

#[test]
fn a_policy_is_kept_as_far_as_a_worker_can() {
    let kept = |of: Outward| outward(Policy::STANDARD.outward(of)).outward;
    assert_eq!(kept(Outward::Only), Outward::NamesUnchecked);
    assert_eq!(kept(Outward::NamesUnchecked), Outward::NamesUnchecked);
    assert_eq!(kept(Outward::InternalAllowed), Outward::InternalAllowed);
}

#[test]
fn a_budget_of_a_run_is_served_and_asks_no_engine() {
    let (hub, heard) = (Hub::default(), Heard::default());
    let sql = CurrentSql::new(Sqlite::in_memory().unwrap());
    let budgeted =
        |per: &str| format!("{PROJECT}[context.budget]\ntokens = 1000\nper = \"{per}\"\n");
    let run = budgeted("run");
    let told = [("REEF_TOML", run.as_str()), ("DEEPL_KEY", "of-the-engine")];
    let Served { app, .. } = served(&told, Some(&hub), &sql, &heard).unwrap();
    assert!(app.context().engines.is_empty());
    assert_eq!(
        heard.said(),
        [
            "the engine `unset` cannot be asked: a Worker has no run to hold it to \
             `[context.budget]` by; set `per = \"month\"` or `per = \"day\"` there"
        ]
    );
    // One of a month is counted in the store, so the engine is asked.
    let month = budgeted("month");
    let told = [
        ("REEF_TOML", month.as_str()),
        ("DEEPL_KEY", "of-the-engine"),
    ];
    let Served { app, .. } = served(&told, Some(&hub), &sql, &heard).unwrap();
    assert!(app.context().engines.contains_key("unset"));
    // Without one, the same engine is asked.
    let told = [("DEEPL_KEY", "of-the-engine")];
    let Served { app, .. } = served(&told, Some(&hub), &sql, &heard).unwrap();
    assert!(app.context().engines.contains_key("unset"));
}

#[test]
fn a_project_whose_truth_is_in_its_store_is_filled_as_the_trigger_fires() {
    let files = [
        ("lang/en.json", "{\"Hi\": \"Hi\"}"),
        ("lang/nl.json", "{\"Hi\": \"Hoi\"}"),
    ];
    let jobs = |project: &str| {
        let (hub, heard) = (Hub::holding(&files), Heard::default());
        let sql = CurrentSql::new(Sqlite::in_memory().unwrap());
        let told = [
            ("REEF_TOML", project),
            ("REEF_FORGE_API", "https://git.acme.dev/api/v1"),
        ];
        let Served { app, .. } = served(&told, Some(&hub), &sql, &heard).unwrap();
        let jobs: Vec<String> = app.jobs().map(|(name, _)| name.to_owned()).collect();
        let host = waited(TestHost::start(app)).unwrap();
        for job in &jobs {
            let due = std::time::SystemTime::UNIX_EPOCH;
            waited(host.app().fire(job, due)).unwrap();
        }
        let kv = SqlKv::new(sql, STORE);
        let space = reef_store::Space::new("default");
        let sheet = reef_workflow::Sheet {
            path: "lang/nl.json".to_owned(),
            locale: "nl".parse().unwrap(),
        };
        let stored = waited(reef_store::Sheets::new(&kv, space).read(&sheet)).unwrap();
        (jobs.len(), stored.messages.len())
    };
    // The sign-ins are swept by one job, and the other keeps a pull request.
    assert_eq!(jobs(PROJECT), (2, 0));
    assert_eq!(jobs(&format!("{PROJECT}into = \"commit\"\n")), (1, 0));
    for truth in ["store", "hybrid"] {
        let truth = format!("layer = \"serverless\"\ntruth = \"{truth}\"\n");
        let project = PROJECT.replace("layer = \"serverless\"\n", &truth);
        assert_eq!(jobs(&project), (2, 1), "{truth}");
    }
}

#[test]
fn a_pull_request_of_a_branch_into_itself_is_refused_as_the_worker_starts() {
    let (hub, heard) = (Hub::default(), Heard::default());
    let sql = CurrentSql::new(Sqlite::in_memory().unwrap());
    let started = |truth: &str, publish: &str| {
        let truth = format!("layer = \"serverless\"\ntruth = \"{truth}\"\n");
        let project = PROJECT.replace("layer = \"serverless\"\n", &truth);
        let project = format!("{project}{publish}");
        let told = [("REEF_TOML", project.as_str())];
        served(&told, Some(&hub), &sql, &heard).map(|_| ())
    };
    let same = "branch = \"translations\"\n";
    assert_eq!(
        started("store", same).unwrap_err(),
        "REEF_BRANCH and `[publish] branch` are both `translations`: in `store` truth REEF_BRANCH \
         is the branch a pull request goes into, such as `main`, and `[publish] branch` the one it \
         is made from"
    );
    assert_eq!(started("store", ""), Ok(()));
    // Nothing else is made from one.
    assert_eq!(started("hybrid", same), Ok(()));
    let commit = format!("{same}into = \"commit\"\n");
    assert_eq!(started("store", &commit), Ok(()));
}
