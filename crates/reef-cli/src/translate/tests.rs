use std::path::PathBuf;

use lunarlight_http::{Headers, Method, Response};
use lunarlight_secret::Secrets as _;
use lunarlight_testkit::ScriptedHttp;
use reef_engines::project::CACHE;

use super::*;

/// An empty directory of one test, holding `files`.
fn project(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("reef-translate-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    for (path, text) in files {
        let path = directory.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn environment(vars: &[(&str, &str)]) -> Environment {
    let vars = vars
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    Environment {
        vars: vars.collect(),
    }
}

fn read(directory: &Path, path: &str) -> String {
    fs::read_to_string(directory.join(path)).unwrap()
}

#[test]
fn its_options_are_read() {
    let all = options(&[
        "--locale",
        "de,NL",
        "--locale=fr",
        "--engine=libre",
        "--level",
        "2",
        "--outdated",
        "--dry-run",
        "--into",
        "pull",
        "--branch=reef/x",
        "--base",
        "next",
    ])
    .unwrap();
    assert_eq!(
        all.asked.locales,
        ["de", "nl", "fr"].map(|tag| tag.parse::<Locale>().unwrap())
    );
    assert_eq!(all.asked.engine.as_deref(), Some("libre"));
    assert_eq!(all.asked.level, Some(ContextLevel::Code));
    assert!(all.asked.outdated && all.dry_run);
    assert_eq!(all.into, Into::Pull);
    assert_eq!(all.branch.as_deref(), Some("reef/x"));
    assert_eq!(all.base.as_deref(), Some("next"));
    assert_eq!(options(&[]), Ok(Options::default()));
    assert_eq!(options(&["--into", "branch"]).unwrap().into, Into::Branch);
    assert_eq!(options(&["--into", "files"]).unwrap().into, Into::Files);
    // As the GitHub Action asks.
    let action = options(&[
        "--config=app/reef.toml",
        "--locale=de",
        "--locale=nl",
        "--engine=libre",
        "--level=1",
        "--pull-request",
        "--branch=reef/translate",
    ])
    .unwrap();
    assert_eq!(action.config.as_deref(), Some("app/reef.toml"));
    assert_eq!(action.asked.locales.len(), 2);
    assert_eq!(action.into, Into::Pull);
    assert_eq!(action.branch.as_deref(), Some("reef/translate"));
    assert!(options(&["--pull-request=yes"]).is_err());
    for (arguments, error) in [
        (&["--locale"][..], "`--locale` needs a value"),
        (&["--locale", "e n"], "`e n` is no language tag: "),
        (
            &["--level", "high"],
            "`high` is no context level; write 0, 1, 2 or 3",
        ),
        (&["--level", "9"], ""),
        (&["--into", "disk"], "`disk` is not where a run writes"),
        (&["--outdated=yes"], "`--outdated` takes no value"),
        (&["--dry-run=1"], "`--dry-run` takes no value"),
        (&["--fast"], "`--fast` is not an option of reef translate"),
        // Only an option is split at its `=`.
        (&["de=x"], "`de=x` is not an option of reef translate"),
    ] {
        let refused = options(arguments).unwrap_err();
        assert!(refused.starts_with(error), "{arguments:?}: {refused}");
    }
}

#[test]
fn an_unset_variable_is_not_there() {
    let environment = environment(&[("A", "1"), ("B", "")]);
    assert_eq!(environment.get("A"), Some("1"));
    assert_eq!(environment.get("B"), None);
    assert_eq!(environment.get("C"), None);
}

const REEF: &str = r#"[project]
source = "en"
locales = ["de", "nl"]

[[catalog]]
format = "laravel-php"
path = "lang/{locale}/*.php"

[context]
level = 1

[[engine]]
id = "libre"
kind = "libretranslate"
url = "http://127.0.0.1:9"
secret = "LIBRE_KEY"

[[engine]]
id = "deepl"
kind = "deepl"
secret = "DEEPL_KEY"

[route]
default = ["tm-exact", "deepl", "libre"]
nl = "human"
"#;

const ENGLISH: &str =
    "<?php\n\nreturn [\n    'save' => 'Save',\n    'paid' => 'Paid on :date',\n];\n";

const MEMORY: &str = r#"{"source":"Save","target":"Speichern","key":"app.save","origin":"human","state":"approved","at":"2026-12-01T00:00:00Z"}
"#;

fn laravel(test: &str) -> PathBuf {
    project(
        test,
        &[
            ("reef.toml", REEF),
            ("lang/en/app.php", ENGLISH),
            (".reef/memory/en-de.jsonl", MEMORY),
            ("node_modules/x/lang/en/app.php", ENGLISH),
        ],
    )
}

#[test]
fn a_run_writes_what_passed_and_says_what_did_not() {
    let directory = laravel("run");
    let vars = environment(&[("LIBRE_KEY", "libre-key-of-the-test")]);
    let (code, said) = translate(&directory, &[], &vars);
    assert_eq!(code, 1, "{said}");
    assert_eq!(
        read(&directory, "lang/de/app.php"),
        "<?php\n\nreturn [\n    'save' => 'Speichern',\n];\n"
    );
    assert!(read(&directory, ".reef/state/de/lang/de/app.php.jsonl").contains("\"app.save\""));
    assert!(!directory.join("lang/nl/app.php").exists());
    assert!(!directory.join("node_modules/x/lang/de").exists());
    for line in [
        "the engine `deepl`",
        "1 translated into de",
        "`app.paid` into de is not written",
        "libre: ",
        "2 into nl wait for a person: app.save, app.paid",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    assert!(!said.contains("::"), "{said}");
    assert!(!said.contains("libre-key-of-the-test"), "{said}");

    // Run again, what is translated is not asked for again, and in the
    // Action it is said as annotations too.
    let vars = environment(&[("GITHUB_ACTIONS", "true")]);
    let (code, said) = translate(
        &directory,
        &["--locale", "de", "--engine", "tm-exact"],
        &vars,
    );
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("::error"), "{said}");
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn a_dry_run_says_what_it_would_ask_and_writes_nothing() {
    let directory = laravel("dry");
    let (code, said) = translate(
        &directory,
        &["--dry-run", "--level", "2"],
        &environment(&[]),
    );
    assert_eq!(
        (code, said.as_str()),
        (
            0,
            "4 messages would be asked for; nothing is asked or written.\n\n\
             lang/de/app.php (de), 2:\n  app.save\n  app.paid\n\n\
             lang/nl/app.php (nl), 2:\n  app.save\n  app.paid"
        )
    );
    assert!(!directory.join("lang/de").exists());
    fs::write(directory.join("lang/en/bad.php"), [0xff]).unwrap();
    let (_, said) = translate(&directory, &["--dry-run"], &environment(&[]));
    assert!(
        said.ends_with(
            "\npassed over: lang/en/bad.php: it is not UTF-8 text, which is all Reef writes"
        ),
        "{said}"
    );
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn what_stops_a_run_is_said() {
    let none = project("none", &[]);
    let (code, said) = translate(&none, &[], &environment(&[]));
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef translate: reef.toml cannot be read: "),
        "{said}"
    );
    assert!(said.ends_with("; `reef init` writes one"), "{said}");
    let (code, said) = translate(&none, &["--into"], &environment(&[]));
    assert_eq!(
        (code, said),
        (
            2,
            format!("reef translate: `--into` needs a value\n{USAGE}")
        )
    );
    let _ = fs::remove_dir_all(none);

    let broken = project("broken", &[("reef.toml", "[project]\n")]);
    let (code, said) = translate(&broken, &[], &environment(&[]));
    assert_eq!(code, 2);
    assert!(said.starts_with("reef translate: reef.toml:"), "{said}");
    let _ = fs::remove_dir_all(broken);

    let directory = laravel("stops");
    let (code, said) = translate(&directory, &["--locale", "fr"], &environment(&[]));
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef translate: `fr` is not a language"),
        "{said}"
    );
    let (code, said) = translate(&directory, &["--into", "pull"], &environment(&[]));
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef translate: GITHUB_REPOSITORY is not set"),
        "{said}"
    );
    fs::create_dir_all(directory.join(".reef/style")).unwrap();
    fs::write(directory.join(".reef/style/de.md"), [0xff]).unwrap();
    let (code, said) = translate(&directory, &[], &environment(&[]));
    assert_eq!(
        (code, said.as_str()),
        (2, "reef translate: .reef/style/de.md: it is not UTF-8 text")
    );
    fs::remove_file(directory.join(".reef/style/de.md")).unwrap();
    fs::create_dir_all(directory.join(".reef/cache")).unwrap();
    fs::write(directory.join(CACHE), "not a line of the cache\n").unwrap();
    let (code, said) = translate(&directory, &[], &environment(&[]));
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef translate: .reef/cache/engines.jsonl: "),
        "{said}"
    );
    fs::remove_file(directory.join(CACHE)).unwrap();
    fs::create_dir_all(directory.join(CACHE)).unwrap();
    let (code, said) = translate(&directory, &[], &environment(&[]));
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef translate: .reef/cache/engines.jsonl: "),
        "{said}"
    );
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn a_pull_request_that_cannot_be_made_is_said() {
    let directory = laravel("pull");
    let vars = environment(&[
        ("GITHUB_REPOSITORY", "acme/app"),
        ("GITHUB_SHA", "0123456789abcdef0123456789abcdef01234567"),
        ("GITHUB_REF_NAME", "main"),
        ("GITHUB_TOKEN", "ghs_job_token_of_the_test"),
        // No forge is reached from a test: the policy refuses a private
        // address.
        ("GITHUB_API_URL", "https://127.0.0.1:9"),
    ]);
    let (code, said) = translate(
        &directory,
        &["--into", "pull", "--engine", "tm-exact"],
        &vars,
    );
    // Known before anything is translated, or paid for.
    assert_eq!(code, 2, "{said}");
    assert!(
        said.contains("reef translate: the branch `reef/translate-0123456789ab`: "),
        "{said}"
    );
    assert!(!said.contains("ghs_job_token_of_the_test"), "{said}");
    // Nothing was written in place.
    assert!(!directory.join("lang/de").exists());
    let _ = fs::remove_dir_all(directory);
}

/// A timer no run of these tests waits on.
struct Unasked;

impl Timer for Unasked {
    async fn sleep(&self, _: std::time::Duration) {
        panic!("nothing is waited for");
    }
}

#[test]
fn what_somebody_changed_on_the_branch_is_not_translated_again() {
    const API: &str = "https://api.github.com/repos/acme/app";
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    let directory = laravel("goes-on");
    let vars = environment(&[
        ("GITHUB_REPOSITORY", "acme/app"),
        ("GITHUB_SHA", SHA),
        ("GITHUB_REF_NAME", "main"),
        ("GITHUB_TOKEN", "ghs_job_token_of_the_test"),
    ]);
    let asked = |more: &[&str]| {
        let given = [
            "--into", "pull", "--engine", "tm-exact", "--locale", "de", "--branch", "reef/x",
        ];
        options(&[&given, more].concat()).unwrap()
    };
    // The memory has `Speichern` for it, and the branch what somebody made of
    // it: `<?php return ['save' => 'Sichern'];`.
    let file = r#"{"type":"file","sha":"r1","size":44,"content":"PD9waHAKCnJldHVybiBbCiAgICAnc2F2ZScgPT4gJ1NpY2hlcm4nLApdOwo=","encoding":"base64"}"#;
    let pull = format!(
        r#"[{{"number":7,"title":"x","body":"<!-- reef-translate -->","html_url":"https://github.com/acme/app/pull/7","state":"open","created_at":"2026-12-22T10:00:00Z","base":{{"ref":"main"}},"head":{{"ref":"reef/x","sha":"{SHA}"}}}}]"#
    );
    let answers = [
        (
            "branches/reef%2Fx",
            format!(r#"{{"name":"reef/x","commit":{{"sha":"{SHA}"}}}}"#),
        ),
        (
            "pulls?state=all&head=acme:reef%2Fx&sort=updated&direction=desc&per_page=100",
            pull,
        ),
        (
            "compare/main...reef%2Fx?per_page=1",
            r#"{"status":"ahead","ahead_by":1,"behind_by":0}"#.to_owned(),
        ),
        (
            "pulls/7/files?per_page=100",
            r#"[{"filename":"lang/de/app.php","status":"added"}]"#.to_owned(),
        ),
        ("contents/lang/de/app.php?ref=reef%2Fx", file.to_owned()),
    ];
    let http = answers
        .iter()
        .fold(ScriptedHttp::default(), |http, (path, body)| {
            let answer = Response::new(200, Headers::new(), body.as_str());
            http.answering(Method::Get, format!("{API}/{path}"), answer)
        });
    let text = read(&directory, "reef.toml");
    let run = |options: Options, http: &ScriptedHttp| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime
            .block_on(ran(&directory, &options, &text, &vars, (http, &Unasked)))
            .unwrap()
    };
    let (code, said) = run(asked(&[]), &http);
    // Everything asked of the forge only read from it.
    http.finish().unwrap();
    assert!(said.contains("nothing was to be written"), "{code}: {said}");
    assert!(!said.contains("translated into de"), "{said}");

    // A dry run asks the forge nothing.
    let none = ScriptedHttp::default();
    let (code, said) = run(asked(&["--dry-run"]), &none);
    none.finish().unwrap();
    assert_eq!(code, 0, "{said}");

    // One into the files asks it nothing either, and knows of no branch.
    let given = ["--engine", "tm-exact", "--locale", "de"];
    let none = ScriptedHttp::default();
    run(options(&given).unwrap(), &none);
    none.finish().unwrap();
    assert!(read(&directory, "lang/de/app.php").contains("Speichern"));
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn only_a_pull_request_is_opened_where_one_is_asked_for() {
    assert!(Into::Pull.pulls());
    assert!(!Into::Branch.pulls());
    assert!(!Into::Files.pulls());
}

#[test]
fn an_error_is_said_after_what_it_is_of() {
    assert_eq!(
        prefixed("no runtime")("it is full"),
        "no runtime: it is full"
    );
}

#[test]
fn the_walk_passes_over_hidden_and_built_directories_and_links() {
    let directory = project(
        "walk",
        &[
            ("src/a.json", "{}"),
            (".git/b.json", "{}"),
            ("node_modules/c.json", "{}"),
            ("target/d.json", "{}"),
            ("lang/.e.json", "{}"),
        ],
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(directory.join("src"), directory.join("linked")).unwrap();
    let config = reef_config::read("reef.toml", REEF).unwrap();
    assert_eq!(
        walk::files(&directory, &config),
        ["lang/.e.json", "src/a.json"]
    );
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn the_code_is_scanned_where_a_language_is_given_its_usages() {
    let directory = project(
        "scan",
        &[
            (
                "app/Http/Pay.php",
                "<?php echo __('app.paid', ['date' => $d]);\n",
            ),
            ("app/Http/Empty.php", "<?php\n"),
            ("lib/Other.php", "<?php echo __('app.save');\n"),
            ("README.md", "app.paid\n"),
        ],
    );
    let mut config = reef_config::read(
        "reef.toml",
        "[project]\nsource = \"en\"\nlocales = [\"de\", \"nl\"]\n[scan]\nroots = [\"./app/\"]\n\
         [context]\nlevel = 1\n  [context.locale.nl]\n  level = 2\n",
    )
    .unwrap();
    let paths = walk::files(&directory, &config);
    let scanned = scan(&directory, &config, &paths);
    assert_eq!(
        scanned.files.keys().collect::<Vec<_>>(),
        ["app/Http/Pay.php"]
    );
    assert_eq!(scanned.usages.len(), 1);
    config.project.roots = vec![".".to_owned()];
    let scanned = scan(&directory, &config, &paths);
    assert_eq!(scanned.usages.len(), 2);
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn an_engine_is_never_given_the_forges_token() {
    let directory = laravel("token");
    let token = "ghs_job_token_of_the_test";
    let vars = environment(&[("LIBRE_KEY", token), ("GITHUB_TOKEN", token)]);
    let (code, said) = translate(&directory, &[], &vars);
    assert_eq!(
        (code, said.as_str()),
        (
            2,
            "reef translate: the engine `libre` is given the forge's token or the server's own \
             secret, in `LIBRE_KEY`, which no engine is sent; give it a key of its own"
        )
    );
    assert!(!directory.join("lang/de").exists());
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn the_engines_see_only_the_variables_they_name() {
    let config = reef_config::read("reef.toml", REEF).unwrap();
    let vars = environment(&[
        ("LIBRE_KEY", "libre-key-of-the-test"),
        ("GITHUB_TOKEN", "ghs_job_token_of_the_test"),
        ("AWS_SECRET_ACCESS_KEY", "another"),
    ]);
    let tokens = ["ghs_job_token_of_the_test".to_owned()];
    let secrets = engine_secrets(&config, &vars, &tokens).unwrap();
    let got = |name: &str| now(secrets.get(name)).map(|secret| secret.expose().clone());
    assert_eq!(got("LIBRE_KEY").unwrap(), "libre-key-of-the-test");
    assert!(got("GITHUB_TOKEN").is_err());
    assert!(got("AWS_SECRET_ACCESS_KEY").is_err());
    assert!(got("DEEPL_KEY").is_err());
}

#[test]
fn a_dry_run_writes_no_line_a_key_could_start() {
    let directory = project(
        "inject",
        &[
            (
                "reef.toml",
                "[project]\nsource = \"en\"\nlocales = [\"de\"]\n\n\
                 [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n",
            ),
            ("lang/en.json", "{\"a\\n::error::pwned\": \"A\"}\n"),
        ],
    );
    let (code, said) = translate(&directory, &["--dry-run"], &environment(&[]));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("  a\\n::error::pwned"), "{said}");
    assert!(said.lines().all(|line| !line.starts_with("::")), "{said}");
    let _ = fs::remove_dir_all(directory);
}

fn now<F: Future>(future: F) -> F::Output {
    let waker = std::task::Waker::noop();
    let mut context = std::task::Context::from_waker(waker);
    match std::pin::pin!(future).poll(&mut context) {
        std::task::Poll::Ready(answer) => answer,
        std::task::Poll::Pending => panic!("a future of these tests answers at once"),
    }
}

#[test]
fn a_token_under_any_name_a_forge_gives_it_is_never_an_engines_key() {
    let directory = laravel("tokens");
    for name in ["GITHUB_TOKEN", "GH_TOKEN"] {
        let token = "gho_token_of_the_test";
        let vars = environment(&[("LIBRE_KEY", token), (name, token), ("OTHER", "x")]);
        let (code, said) = translate(&directory, &[], &vars);
        assert_eq!(code, 2, "{name}: {said}");
        assert!(
            said.contains("is given the forge's token or the server's own secret, in `LIBRE_KEY`"),
            "{said}"
        );
    }
    assert!(!directory.join("lang/de").exists());
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn what_stops_a_run_is_one_line_whatever_a_project_holds() {
    let mut config = reef_config::read("reef.toml", REEF).unwrap();
    let libre = config.engines.remove("libre").unwrap();
    config.engines.insert("a\n::error::x".to_owned(), libre);
    let vars = environment(&[("LIBRE_KEY", "t"), ("GH_TOKEN", "t")]);
    let refused = engine_secrets(&config, &vars, &tokens(None, &vars)).unwrap_err();
    let (_, said) = stopped(refused);
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(
        said.contains("the engine `a\\n::error::x` is given"),
        "{said}"
    );

    let broken = project(
        "mistaken",
        &[(
            "reef.toml",
            "[project]\nsource = \"en\"\n\"x\\n::error::y\" = 1\n",
        )],
    );
    let (code, said) = translate(&broken, &[], &environment(&[]));
    assert_eq!(code, 2);
    assert!(said.lines().all(|line| !line.starts_with("::")), "{said}");
    assert!(said.contains("x\\n::error::y"), "{said}");
    let (_, said) = translate(&broken, &["--engine\n::error::z"], &environment(&[]));
    assert!(said.lines().all(|line| !line.starts_with("::")), "{said}");
    let _ = fs::remove_dir_all(broken);
}

#[test]
fn the_config_is_read_where_it_is_named() {
    let directory = project(
        "named",
        &[("app/reef.toml", REEF), ("lang/en/app.php", ENGLISH)],
    );
    let (code, said) = translate(
        &directory,
        &["--config=app/reef.toml", "--dry-run"],
        &environment(&[]),
    );
    assert_eq!(code, 0, "{said}");
    let (code, said) = translate(&directory, &["--config=gone.toml"], &environment(&[]));
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef translate: gone.toml cannot be read: "),
        "{said}"
    );
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn no_engine_names_a_variable_the_runner_keeps() {
    let mut config = reef_config::read("reef.toml", REEF).unwrap();
    let mut libre = config.engines.remove("libre").unwrap();
    libre.variable = Some("ACTIONS_RUNTIME_URL".to_owned());
    config.engines.insert("libre".to_owned(), libre);
    let vars = environment(&[("ACTIONS_RUNTIME_URL", "https://runner.example")]);
    let refused = engine_secrets(&config, &vars, &[]).unwrap_err();
    assert_eq!(
        refused,
        "the engine `libre` names `ACTIONS_RUNTIME_URL` as its key, which the CI runner, \
         GitHub or `reef serve` keeps for itself; give it a key of its own"
    );
}

#[test]
fn every_token_a_runner_holds_is_compared_and_withheld() {
    let config = reef_config::read("reef.toml", REEF).unwrap();
    for name in [
        "GITHUB_TOKEN",
        "GH_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
        "ACTIONS_ID_TOKEN_REQUEST_TOKEN",
        "ACTIONS_RUNTIME_TOKEN",
    ] {
        let token = format!("token-of-{name}");
        let vars = environment(&[(name, &token), ("LIBRE_KEY", &token)]);
        let tokens = tokens(None, &vars);
        assert_eq!(tokens, std::slice::from_ref(&token), "{name}");
        let refused = engine_secrets(&config, &vars, &tokens).unwrap_err();
        assert!(
            refused.contains("is given the forge's token"),
            "{name}: {refused}"
        );
        let secrets = EnvSecrets::from_vars(Vec::new());
        let redactor = now(reef_engines::redactor(&config, &secrets, tokens)).unwrap();
        let said = format!("the token is {token}");
        assert!(!redactor.text(&said).contains(&token), "{name}");
    }
}
