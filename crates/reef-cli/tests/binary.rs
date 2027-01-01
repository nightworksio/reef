//! The binary as it is started.

#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// An empty directory of one test.
fn directory(test: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
}

/// The exit code, and what was written to each stream.
fn reef(directory: &Path, arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_reef"))
        .args(arguments)
        .current_dir(directory)
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        output.status.code(),
        text(output.stdout),
        text(output.stderr),
    )
}

/// How `reef` is used, as it says it.
const USAGE: &str = "usage: reef init\n       reef doctor [--config <file>] \
                     [--layer actions|serverless|container] \
                     [--format text|json|github|markdown|sarif]\n       \
                     reef check [--config <file>] [--locale <tag>[,<tag>…]] \
                     [--format text|json|github|markdown|sarif]\n       \
                     reef translate [--config <file>] [--locale <tag>[,<tag>…]] \
                     [--engine <id>] [--level <0-3>] [--outdated] [--dry-run] \
                     [--into files|branch|pull] [--pull-request] [--branch <name>] \
                     [--base <branch>]\n       \
                     reef typed [--lang ts|php|rust] [--check]\n       \
                     reef pseudo [--config <file>] [--dry-run] [--remove]\n       \
                     reef screenshots [--config <file>] [--binary <browser>] [--mark]\n       \
                     reef import [--config <file>]\n       \
                     reef sync [--config <file>] [--dry-run]\n       \
                     reef publish [--config <file>] [--account <login>]\n       \
                     reef edit [--config <file>] [--port <number>]\n       \
                     reef serve [--config <file>]\n       \
                     reef invite [--config <file>] (--name <name> [--role <role>]… \
                     [--locale <tag>=<role>]… [--days <number>] | --list | --revoke <id>)\n       \
                     reef mcp [--config <file>] [--engine-host <host:port>]... [--engine-key <variable>]...\n";

#[test]
fn without_a_command_it_says_how_it_is_used() {
    let directory = directory("usage");
    let usage = (Some(2), String::new(), USAGE.to_owned());
    assert_eq!(reef(&directory, &[]), usage);
    assert_eq!(reef(&directory, &["init", "now"]), usage);
    assert_eq!(reef(&directory, &["doctor", "--layer", "edge"]), usage);
}

#[test]
fn it_says_its_version() {
    let version = format!("reef {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(
        reef(&directory("version"), &["--version"]),
        (Some(0), version, String::new())
    );
}

#[test]
fn translate_says_what_it_would_ask_for() {
    let directory = directory("translate");
    let catalog = directory.join("lang/en.json");
    fs::create_dir_all(catalog.parent().unwrap()).unwrap();
    fs::write(&catalog, "{\"Save\": \"Save\"}\n").unwrap();
    fs::write(
        directory.join("reef.toml"),
        "[project]\nsource = \"en\"\nlocales = [\"de\"]\n\n\
         [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n",
    )
    .unwrap();
    let said = "1 messages would be asked for; nothing is asked or written.\n\n\
                lang/de.json (de), 1:\n  Save\n";
    assert_eq!(
        reef(&directory, &["translate", "--dry-run"]),
        (Some(0), said.to_owned(), String::new())
    );
    // What stops a run goes to the standard error.
    let usage = USAGE.lines().nth(3).unwrap().trim_start();
    let stopped =
        format!("reef translate: `x` is no context level; write 0, 1, 2 or 3\nusage: {usage}\n");
    assert_eq!(
        reef(&directory, &["translate", "--level=x"]),
        (Some(2), String::new(), stopped)
    );
}

#[test]
fn init_writes_what_it_finds_and_never_writes_it_again() {
    let directory = directory("init");
    for file in [
        "lang/en/a.php",
        "lang/nl/a.php",
        "vendor/x/lang/de/a.php",
        ".git/lang/fr/a.php",
    ] {
        let file = directory.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "").unwrap();
    }
    fs::write(directory.join("composer.json"), "\"laravel/framework\"").unwrap();
    let expected = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
                    [[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n\n\
                    [scan]\nframeworks = [\"laravel\", \"blade\"]\n";
    let said = format!(
        "{expected}\nWritten to reef.toml. Check the source and the locales.\n\n\
         Reef keeps where each translation stands in .reef/state. So that git merges it\n\
         between branches, and Reef shows a key two branches moved as a conflict, add\n\
         this to .gitattributes:\n\n\
         # Reef's state sidecars hold a line for each key. A merge keeps the lines of\n\
         # both branches, and Reef reports a key both moved as a conflict.\n\
         .reef/state/** merge=union\n"
    );
    assert_eq!(reef(&directory, &["init"]), (Some(0), said, String::new()));
    let config = directory.join("reef.toml");
    assert_eq!(fs::read_to_string(&config).unwrap(), expected);
    // The suggestion is said, and not written.
    assert!(!directory.join(".gitattributes").exists());

    fs::write(&config, "mine").unwrap();
    let refusal = "reef init: there is already a reef.toml here, and it is left as it was\n";
    assert_eq!(
        reef(&directory, &["init"]),
        (Some(1), String::new(), refusal.to_owned())
    );
    assert_eq!(fs::read_to_string(&config).unwrap(), "mine");
}

#[test]
fn init_names_the_namespaces_it_guessed() {
    let directory = directory("namespaces");
    let provider = |load: &str| {
        format!(
            "<?php\nclass P extends ServiceProvider\n{{\n    public function boot()\n    {{\n        {load};\n    }}\n}}\n"
        )
    };
    for (file, text) in [
        ("composer.json", "\"laravel/framework\"".to_owned()),
        (
            "Modules/Billing/Providers/BillingServiceProvider.php",
            provider("$this->loadTranslationsFrom(__DIR__.'/../lang', 'invoices')"),
        ),
        ("Modules/Billing/lang/en/invoice.php", String::new()),
        (
            "Modules/DevMode/Providers/DevModeServiceProvider.php",
            provider("$this->loadModuleResources('dev')"),
        ),
        ("Modules/DevMode/lang/en/console.php", String::new()),
    ] {
        let file = directory.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let (code, said, _) = reef(&directory, &["init"]);
    assert_eq!(code, Some(0));
    assert!(
        said.contains("path = \"Modules/Billing/lang/{locale}/*.php\"\nnamespace = \"invoices\"\n"),
        "{said}"
    );
    assert!(
        said.contains(
            "Written to reef.toml. Check the source and the locales.\n\n\
             No service provider was found to say the namespace of these catalogs, so each has \
             that of its directory. Where `loadTranslationsFrom` gives another, set `namespace` \
             in its [[catalog]]:\n  Modules/DevMode/lang/{locale}/*.php: devmode\n\nReef keeps "
        ),
        "{said}"
    );
}

#[test]
fn init_never_prints_a_projects_names_raw() {
    let directory = directory("escapes");
    let name = "X\u{1b}]0;pwned\u{7}\u{202e}設定";
    for file in [
        "composer.json".to_owned(),
        format!("Modules/{name}/lang/en/a.php"),
    ] {
        let file = directory.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "\"laravel/framework\"").unwrap();
    }
    // A name that is no UTF-8, where the file system allows one.
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::OsStr::from_bytes(b"Y\xff");
        let module = directory.join("Modules").join(name).join("lang/en");
        fs::create_dir_all(&module).is_ok() && fs::write(module.join("a.php"), "").is_ok()
    };
    let (code, said, _) = reef(&directory, &["init"]);
    assert_eq!(code, Some(0));
    for raw in ['\u{1b}', '\u{7}', '\u{202e}'] {
        assert!(!said.contains(raw), "{said:?}");
    }
    assert!(
        said.contains(
            "\n  Modules/X\\u{1b}]0;pwned\\u{7}\\u{202e}設定/lang/{locale}/*.php: \
             x\\u{1b}]0;pwned\\u{7}\\u{202e}設定\n"
        ),
        "{said}"
    );
    #[cfg(unix)]
    if bytes {
        assert!(
            said.contains("\n  Modules/Y\u{fffd}/lang/{locale}/*.php: y\u{fffd}\n"),
            "{said}"
        );
    }
}

#[cfg(unix)]
#[test]
fn init_says_why_it_could_not_write() {
    use std::os::unix::fs::PermissionsExt;

    let directory = directory("read-only");
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o555)).unwrap();
    let (code, _, said) = reef(&directory, &["init"]);
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef init: reef.toml cannot be written: "),
        "{said}"
    );
}

/// A project that asks for screenshots for `uk`, on line 5.
const SCREENSHOTS: &str = "[project]\nsource = \"en\"\nlocales = [\"uk\"]\n\
                           [context.locale.uk]\nlevel = 3\n";

#[test]
fn doctor_names_what_the_layer_cannot_serve_and_fails() {
    let directory = directory("doctor-layer");
    fs::write(directory.join("reef.toml"), SCREENSHOTS).unwrap();
    let (code, said, err) = reef(&directory, &["doctor"]);
    assert_eq!((code, err.as_str()), (Some(1), ""));
    assert!(
        said.contains(
            "[fail] layer: The layer\n  what:  `context.locale.uk.level` asks for screenshots of \
             the running app, which the actions layer cannot serve\n"
        ),
        "{said}"
    );
    assert!(said.contains("  at:    reef.toml:5:1\n"), "{said}");
    let (code, said, _) = reef(&directory, &["doctor", "--layer=serverless"]);
    assert_eq!(code, Some(1));
    assert!(
        said.contains("which the serverless layer cannot serve"),
        "{said}"
    );
    let (code, said, _) = reef(&directory, &["doctor", "--layer", "container"]);
    assert_eq!(code, Some(0));
    assert!(
        said.contains("the container layer serves everything reef.toml asks for"),
        "{said}"
    );
    // The layer `reef.toml` names is the one it is held to.
    let container = SCREENSHOTS.replace("\"en\"\n", "\"en\"\nlayer = \"container\"\n");
    fs::write(directory.join("reef.toml"), container).unwrap();
    assert_eq!(reef(&directory, &["doctor"]).0, Some(0));
}

#[test]
fn doctor_writes_its_report_each_way() {
    let directory = directory("doctor-formats");
    fs::write(directory.join("reef.toml"), SCREENSHOTS).unwrap();
    let written = |format: &str| {
        let (code, said, err) = reef(&directory, &["doctor", "--format", format]);
        assert_eq!((code, err.as_str()), (Some(1), ""), "{format}");
        said
    };
    let github = written("github");
    assert!(
        github.contains("\n::error title=reef doctor%3A The layer,file=reef.toml,line=5,col=1::"),
        "{github}"
    );
    assert!(written("json").starts_with('{'));
    assert!(written("sarif").contains("\"version\":\"2.1.0\""));
    assert!(written("markdown").contains("The layer"));
    assert!(written("text").contains("fail"));
}

#[test]
fn doctor_reads_the_config_it_is_named_and_says_what_it_cannot_read() {
    let directory = directory("doctor-config");
    let (code, said, _) = reef(&directory, &["doctor"]);
    assert_eq!(code, Some(1));
    assert!(said.contains("reef.toml cannot be read: "), "{said}");
    assert!(said.contains("write one with `reef init`"), "{said}");
    fs::write(
        directory.join("other.toml"),
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n[[catalog]]\nformat = \"po\"\n\
         path = \"{locale}.po\"\n",
    )
    .unwrap();
    let doctor = || reef(&directory, &["doctor", "--config", "other.toml"]);
    let (code, said, _) = doctor();
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("other.toml can be read"), "{said}");
    assert!(
        said.contains(
            "[fail] source: A catalog without a source\n  what:  `{locale}.po` leads to no file in \
             `en`, the source language\n"
        ),
        "{said}"
    );
    assert!(said.contains("\n  at:    other.toml:6:1\n"), "{said}");
    fs::write(directory.join("en.po"), "").unwrap();
    let (code, said, _) = doctor();
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("every `[[catalog]]` leads to files in `en`"),
        "{said}"
    );
    // A config with mistakes is not held to a layer.
    fs::write(directory.join("reef.toml"), "[project]\n").unwrap();
    let (code, said, _) = reef(&directory, &["doctor"]);
    assert_eq!(code, Some(1));
    assert!(said.contains("`source` is missing"), "{said}");
    assert!(!said.contains("layer"), "{said}");
}

#[test]
fn check_writes_its_report_to_the_output_and_what_stops_it_to_the_error() {
    let directory = directory("check");
    let (code, said, err) = reef(&directory, &["check"]);
    assert_eq!((code, said.as_str()), (Some(2), ""));
    assert!(
        err.starts_with("reef check: reef.toml cannot be read: "),
        "{err}"
    );
    fs::write(
        directory.join("reef.toml"),
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n[[catalog]]\nformat = \"laravel-json\"\n\
         path = \"{locale}.json\"\n[checks]\nunused = \"off\"\nhardcoded = \"off\"\n",
    )
    .unwrap();
    fs::write(directory.join("en.json"), "{\"Hi :name\": \"Hi :name\"}\n").unwrap();
    fs::write(directory.join("nl.json"), "{\"Hi :name\": \"Hoi\"}\n").unwrap();
    let (code, said, err) = reef(&directory, &["check", "--format=github"]);
    assert_eq!((code, err.as_str()), (Some(1), ""));
    assert_eq!(
        said,
        "::error title=reef check%3A Placeholders,file=nl.json::`Hi :name` in nl: `:name` is \
         missing%0Athe app fills in other values than the source asks for, or shows a \
         placeholder as it is%0Awrite each placeholder of the source as the source writes it\n"
    );
    fs::write(directory.join("nl.json"), "{\"Hi :name\": \"Hoi :name\"}\n").unwrap();
    let (code, said, err) = reef(&directory, &["check"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(
        said.ends_with("[ok]   reef check: 0 failed, 0 warned, 1 ok, 0 skipped\n"),
        "{said}"
    );
}

#[test]
fn sync_and_publish_say_what_stops_them_to_the_error() {
    let directory = directory("sync");
    let (code, said, err) = reef(&directory, &["sync"]);
    assert_eq!((code, said.as_str()), (Some(2), ""));
    assert!(
        err.starts_with("reef sync: reef.toml cannot be read: "),
        "{err}"
    );
    let (code, said, err) = reef(&directory, &["publish"]);
    assert_eq!((code, said.as_str()), (Some(1), ""));
    assert!(
        err.starts_with("reef publish: reef.toml cannot be read: "),
        "{err}"
    );

    fs::create_dir(directory.join("lang")).unwrap();
    fs::write(
        directory.join("reef.toml"),
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"hybrid\"\nlayer = \"container\"\n\
         [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n",
    )
    .unwrap();
    fs::write(directory.join("lang/en.json"), "{\"a\": \"A\"}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reef"))
        .args(["sync"])
        .current_dir(&directory)
        .env("DATABASE_URL", "sqlite::memory:")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.starts_with("lang/en.json (en)\n  to the store: `a`\n"),
        "{said}"
    );
}

#[test]
fn doctor_says_where_the_truth_is_kept() {
    let directory = directory("doctor-truth");
    let hybrid = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"hybrid\"\n";
    fs::write(directory.join("reef.toml"), hybrid).unwrap();
    let (code, said, _) = reef(&directory, &["doctor", "--layer=container"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("`hybrid` truth is kept in SQLite on `container`"),
        "{said}"
    );
    let (code, said, _) = reef(&directory, &["doctor", "--layer=serverless"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("`hybrid` truth is kept in D1 on `serverless`"),
        "{said}"
    );
}
