//! `reef typed`, as it is started.

#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A directory of one test, with `files` in it.
fn project(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("typed")
        .join(test);
    let _ = fs::remove_dir_all(&directory);
    for (path, text) in files {
        let file = directory.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fs::create_dir_all(&directory).unwrap();
    directory
}

/// The exit code, and what was written to each stream.
fn reef(directory: &Path, arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_reef"))
        .arg("typed")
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

const LARAVEL: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\
                       [[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n";

const AUTH: &str =
    "<?php\n\nreturn ['failed' => 'No.', 'apples' => ':count apple|:count apples'];\n";

#[test]
fn it_writes_each_language_the_project_has_and_then_finds_them_as_written() {
    let directory = project(
        "laravel",
        &[
            ("reef.toml", LARAVEL),
            ("lang/en/auth.php", AUTH),
            ("lang/nl/auth.php", "<?php return ['failed' => 'Nee.'];"),
        ],
    );
    let wrote = "Wrote app/Lang/Keys.php (2 keys).\nWrote stubs/reef.stub (2 keys).\n";
    assert_eq!(
        reef(&directory, &[]),
        (Some(0), wrote.to_owned(), String::new())
    );
    let class = fs::read_to_string(directory.join("app/Lang/Keys.php")).unwrap();
    assert!(
        class.contains("    public const AUTH_FAILED = 'auth.failed';\n"),
        "{class}"
    );
    let stub = fs::read_to_string(directory.join("stubs/reef.stub")).unwrap();
    assert!(stub.contains("@param 'auth.apples' $key"), "{stub}");

    let same = "app/Lang/Keys.php is as it is written (2 keys).\n\
                stubs/reef.stub is as it is written (2 keys).\n";
    assert_eq!(
        reef(&directory, &["--check"]),
        (Some(0), same.to_owned(), String::new())
    );
    fs::write(directory.join("stubs/reef.stub"), "mine").unwrap();
    assert_eq!(
        reef(&directory, &["--check"]),
        (
            Some(1),
            String::new(),
            "reef typed: app/Lang/Keys.php is as it is written (2 keys).\n\
             stubs/reef.stub is not as `reef typed` writes it; run it, and commit what it writes\n"
                .to_owned()
        )
    );
    fs::remove_file(directory.join("app/Lang/Keys.php")).unwrap();
    let (code, _, said) = reef(&directory, &["--check"]);
    assert_eq!(code, Some(1));
    assert!(
        said.ends_with(
            "app/Lang/Keys.php, stubs/reef.stub are not as `reef typed` writes them; \
                        run it, and commit what it writes\n"
        ),
        "{said}"
    );
    assert_eq!(
        fs::read_to_string(directory.join("stubs/reef.stub")).unwrap(),
        "mine"
    );
}

#[test]
fn it_writes_the_language_asked_for() {
    let toml =
        format!("{LARAVEL}[[catalog]]\nformat = \"vue-i18n\"\npath = \"js/{{locale}}.json\"\n");
    let directory = project(
        "rust",
        &[
            ("reef.toml", &toml),
            ("lang/en/auth.php", AUTH),
            ("js/en.json", r#"{ "oops": "{unclosed" }"#),
        ],
    );
    let (code, said, _) = reef(&directory, &["--lang", "rust", "--lang", "ts"]);
    assert_eq!(code, Some(0));
    let unread = "The arguments of these keys are not typed, as their text does not read: oops\n";
    assert_eq!(
        said,
        format!("Wrote src/keys.rs (3 keys).\n{unread}Wrote types/reef.d.ts (1 key).\n{unread}")
    );
    let module = fs::read_to_string(directory.join("src/keys.rs")).unwrap();
    assert!(module.contains("pub fn auth_apples(count: impl ::std::convert::Into<f64>)"));
    assert!(!directory.join("app").exists());
}

#[test]
fn what_cannot_be_done_is_said() {
    let usage = (
        Some(2),
        String::new(),
        "usage: reef typed [--lang ts|php|rust] [--check]\n".to_owned(),
    );
    let directory = project("usage", &[]);
    assert_eq!(reef(&directory, &["--lang"]), usage);
    assert_eq!(reef(&directory, &["--lang", "go"]), usage);
    assert_eq!(reef(&directory, &["now"]), usage);

    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: reef.toml cannot be read: "),
        "{said}"
    );

    let directory = project("config", &[("reef.toml", "[project]\n")]);
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(said.contains("`source` is missing"), "{said}");

    let po = "[project]\nsource = \"en\"\n[[catalog]]\nformat = \"po\"\npath = \"{locale}.po\"\n";
    let directory = project("nothing", &[("reef.toml", po)]);
    assert_eq!(
        reef(&directory, &[]),
        (
            Some(1),
            String::new(),
            "reef typed: the project has no catalogs of a language Reef writes types for; set \
             [typed.ts], [typed.php] or [typed.rust] in reef.toml\n"
                .to_owned()
        )
    );

    let directory = project(
        "unreadable",
        &[
            ("reef.toml", LARAVEL),
            ("lang/en/auth.php", "<?php return ["),
        ],
    );
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: lang/en/auth.php: line "),
        "{said}"
    );

    let clash = "<?php return ['a.b' => 'x', 'a_b' => 'y'];";
    let directory = project("clash", &[("reef.toml", LARAVEL), ("lang/en/x.php", clash)]);
    assert_eq!(
        reef(&directory, &[]),
        (
            Some(1),
            String::new(),
            "reef typed: the php types cannot be written: the key `x.a.b` and the key `x.a_b` \
             are each `X_A_B` in PHP\n"
                .to_owned()
        )
    );
    assert_eq!(reef(&directory, &["--lang", "rust"]).0, Some(1));

    // Where the file's directory is a file.
    let directory = project(
        "blocked",
        &[
            ("reef.toml", LARAVEL),
            ("lang/en/auth.php", AUTH),
            ("app", ""),
        ],
    );
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: app/Lang/Keys.php cannot be "),
        "{said}"
    );

    // Where the file is a directory.
    let directory = project(
        "directory",
        &[
            ("reef.toml", LARAVEL),
            ("lang/en/auth.php", AUTH),
            ("app/Lang/Keys.php/x", ""),
        ],
    );
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: app/Lang/Keys.php cannot be "),
        "{said}"
    );

    let missing = "[project]\nsource = \"en\"\n[[catalog]]\nformat = \"laravel-json\"\n\
                   path = \"lang/{locale}.json\"\n";
    let directory = project("not-utf-8", &[("reef.toml", missing), ("lang/en.json", "")]);
    fs::write(directory.join("lang/en.json"), [0xff, 0xfe]).unwrap();
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(said.starts_with("reef typed: lang/en.json: "), "{said}");
}

#[test]
fn a_path_no_file_system_takes_is_refused() {
    let toml = format!("{LARAVEL}[typed.php]\nout = \"app/Keys\\u0000.php\"\n");
    let directory = project("nul", &[("reef.toml", &toml), ("lang/en/auth.php", AUTH)]);
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    // What is said is shown, a NUL as its escape.
    assert!(
        said.starts_with("reef typed: app/Keys\\u{0}.php: "),
        "{said:?}"
    );
    assert!(!directory.join("app").exists());
}

/// A link in the project leads to no file outside it: neither a catalog read
/// through one, nor a type written through one.
#[cfg(unix)]
#[test]
fn a_link_on_the_way_is_refused_and_nothing_outside_is_touched() {
    use std::os::unix::fs::symlink;

    let outside = project(
        "outside",
        &[("secret.php", "<?php return ['token' => 'hunter2'];")],
    );
    let files = [("reef.toml", LARAVEL), ("lang/en/auth.php", AUTH)];

    // A directory on the way to the class that links out of the project.
    let directory = project("linked-directory", &files);
    symlink(&outside, directory.join("app")).unwrap();
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: app/Lang/Keys.php cannot be "),
        "{said}"
    );
    assert!(!outside.join("Lang").exists());

    // The class itself a link to a file outside.
    let directory = project("linked-file", &files);
    fs::create_dir_all(directory.join("app/Lang")).unwrap();
    symlink(
        outside.join("secret.php"),
        directory.join("app/Lang/Keys.php"),
    )
    .unwrap();
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: app/Lang/Keys.php cannot be "),
        "{said}"
    );
    assert_eq!(
        fs::read_to_string(outside.join("secret.php")).unwrap(),
        "<?php return ['token' => 'hunter2'];"
    );

    // A catalog that is a link to a file outside is not read.
    let directory = project("linked-catalog", &files);
    symlink(
        outside.join("secret.php"),
        directory.join("lang/en/secret.php"),
    )
    .unwrap();
    let (code, _, said) = reef(&directory, &[]);
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: lang/en/secret.php: "),
        "{said}"
    );
    assert!(!directory.join("app").exists());
}

/// A directory that keeps its files is no place to write one.
#[cfg(unix)]
#[test]
fn a_directory_that_takes_no_file_is_said() {
    use std::os::unix::fs::PermissionsExt;

    let directory = project(
        "kept-directory",
        &[("reef.toml", LARAVEL), ("lang/en/auth.php", AUTH)],
    );
    let kept = directory.join("app/Lang");
    fs::create_dir_all(&kept).unwrap();
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o555)).unwrap();
    let (code, _, said) = reef(&directory, &[]);
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with("reef typed: app/Lang/Keys.php cannot be written: "),
        "{said}"
    );
}
