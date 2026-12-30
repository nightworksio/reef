//! `reef pseudo`, as it is started.

#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A directory of one test, with `files` in it.
fn project(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("pseudo")
        .join(test);
    let _ = fs::remove_dir_all(&directory);
    for (path, text) in files {
        let file = directory.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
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

/// What a run of it that went well says.
fn said(directory: &Path, arguments: &[&str]) -> String {
    let (code, said, wrong) = reef(directory, arguments);
    assert_eq!((code, wrong.as_str()), (Some(0), ""), "{said}");
    said
}

const REEF: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\
                    [scan]\nroots = [\"app\", \"docs\"]\nframeworks = [\"laravel\"]\n\
                    [[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n\
                    [[catalog]]\nformat = \"markdown\"\npath = \"docs/{locale}/**/*.md\"\n\
                    source = \"docs/**/*.md\"\n";

fn laravel(test: &str) -> PathBuf {
    project(
        test,
        &[
            ("reef.toml", REEF),
            (
                "lang/en/shop.php",
                "<?php\n\nreturn ['pay' => 'Pay :amount', 'gone' => 'Gone'];\n",
            ),
            (
                "lang/nl/shop.php",
                "<?php\n\nreturn ['pay' => 'Betaal :amount'];\n",
            ),
            ("docs/start.md", "# Start here\n"),
            (
                "app/Pay.php",
                "<?php echo __('shop.pay', ['amount' => 1]);\n",
            ),
        ],
    )
}

#[test]
fn it_writes_the_test_language_and_removes_it_again() {
    let directory = laravel("whole");
    let ignore = "\n\nIt is made anew from the source at any time, and is no translation. So that \
                  git leaves it out,\nadd this to .gitignore:\n\n/docs/en-XA/**/*.md\n\
                  /lang/en_XA/*.php\n/.reef/pseudo.json\n";
    assert_eq!(
        said(&directory, &["pseudo", "--dry-run"]),
        format!(
            "Would write docs/en-XA/start.md\nWould write lang/en_XA/shop.php\n\
             `en-XA`: 2 catalogs written, 0 as they were, 0 removed; 3 messages in them, 0 left \
             out.{ignore}"
        )
    );
    assert!(!directory.join("lang/en_XA").exists());
    assert_eq!(
        said(&directory, &["pseudo"]),
        format!(
            "Wrote docs/en-XA/start.md\nWrote lang/en_XA/shop.php\n\
             `en-XA`: 2 catalogs written, 0 as they were, 0 removed; 3 messages in them, 0 left \
             out.{ignore}"
        )
    );
    let shop = fs::read_to_string(directory.join("lang/en_XA/shop.php")).unwrap();
    assert!(shop.contains("[Þáý~~ :amount]"), "{shop}");
    assert_eq!(
        said(&directory, &["pseudo", "--config", "reef.toml"]),
        "`en-XA`: 0 catalogs written, 2 as they were, 0 removed; 3 messages in them, 0 left out.\n"
    );
    // What git is to leave out is said the first time alone.
    fs::write(directory.join("docs/start.md"), "# Start there\n").unwrap();
    assert_eq!(
        said(&directory, &["pseudo"]),
        "Wrote docs/en-XA/start.md\n\
         `en-XA`: 1 catalog written, 1 as they were, 0 removed; 3 messages in them, 0 left out.\n"
    );
    assert_eq!(
        said(&directory, &["pseudo", "--remove"]),
        "Removed docs/en-XA/start.md\nRemoved lang/en_XA/shop.php\n\
         `en-XA`: 0 catalogs written, 0 as they were, 2 removed; 0 messages in them, 0 left out.\n"
    );
    assert!(!directory.join("lang/en_XA/shop.php").exists());
    assert!(!directory.join(".reef/pseudo.json").exists());
}

#[test]
fn no_other_command_sees_it() {
    let directory = laravel("unseen");
    let commands: [&[&str]; 3] = [
        &["check"],
        &["translate", "--dry-run", "--outdated"],
        &["typed", "--lang", "rust"],
    ];
    let answers = || commands.map(|command| reef(&directory, command));
    answers();
    let before = answers();
    said(&directory, &["pseudo"]);
    assert_eq!(answers(), before);
    // Nor by the tag it had, where `reef.toml` gives it another.
    let other = format!("{REEF}[pseudo]\nlocale = \"en-XB\"\n");
    fs::write(directory.join("reef.toml"), other).unwrap();
    assert_eq!(answers(), before);
    assert!(!directory.join(".reef/state").exists());
    assert!(!directory.join(".reef/memory").exists());

    let (code, _, wrong) = reef(&directory, &["check", "--locale", "en-XB"]);
    assert_eq!(code, Some(2));
    assert!(wrong.contains("`en-XB` is the test language"), "{wrong}");

    // One that is set up anew takes it for no language.
    fs::remove_file(directory.join("reef.toml")).unwrap();
    let init = said(&directory, &["init"]);
    assert!(init.contains("locales = [\"nl\"]"), "{init}");
    assert!(!init.contains("XA"), "{init}");
}

#[test]
fn what_it_leaves_out_and_what_stops_it_is_said() {
    let toml = "[project]\nsource = \"en\"\n\
                [[catalog]]\nformat = \"icu-json\"\npath = \"m/{locale}.json\"\n\
                [[catalog]]\nformat = \"xcstrings\"\npath = \"App.xcstrings\"\n";
    let directory = project(
        "stopped",
        &[
            ("reef.toml", toml),
            ("m/en.json", "{\"a\\nb\": \"{n, plural\", \"c\": \"Yes\"}\n"),
        ],
    );
    let whole = said(&directory, &["pseudo", "--dry-run"]);
    assert!(
        whole.contains("\nm/en-XA.json: `a\\nb` is left out: "),
        "{whole}"
    );
    assert!(
        whole.contains("\nApp.xcstrings: it holds every language"),
        "{whole}"
    );
    assert!(
        whole.contains(
            "\n`en-XA`: 1 catalog written, 0 as they were, 0 removed; 1 message in them, 1 left out."
        ),
        "{whole}"
    );

    fs::write(directory.join("m/en-XA.json"), "{\"c\": \"Mine\"}\n").unwrap();
    let (code, out, wrong) = reef(&directory, &["pseudo"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(
        wrong.starts_with("reef pseudo: nothing is written, "),
        "{wrong}"
    );
    assert!(wrong.contains("m/en-XA.json"), "{wrong}");

    let (code, _, wrong) = reef(&directory, &["pseudo", "--locale", "nl"]);
    assert_eq!(code, Some(2));
    assert_eq!(
        wrong,
        "reef pseudo: `--locale` is not an option of it\n\
         usage: reef pseudo [--config <file>] [--dry-run] [--remove]\n"
    );
    let (code, _, wrong) = reef(&directory, &["pseudo", "--config", "none.toml"]);
    assert_eq!(code, Some(1));
    assert!(
        wrong.starts_with("reef pseudo: none.toml cannot be read: "),
        "{wrong}"
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_written_is_named() {
    use std::os::unix::fs::PermissionsExt;

    let directory = laravel("refused");
    let lang = directory.join("lang");
    fs::set_permissions(&lang, fs::Permissions::from_mode(0o555)).unwrap();
    let (code, _, wrong) = reef(&directory, &["pseudo"]);
    fs::set_permissions(&lang, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, Some(1));
    assert!(
        wrong.starts_with(
            "reef pseudo: not all of it was written: lang/en_XA/shop.php: it cannot be written: "
        ),
        "{wrong}"
    );
}

#[test]
fn the_texts_are_marked_in_its_place_to_be_photographed_and_go_with_it() {
    let directory = project(
        "marked",
        &[
            (
                "reef.toml",
                "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n[[catalog]]\n\
                 format = \"laravel-json\"\npath = \"lang/{locale}.json\"\n",
            ),
            ("lang/en.json", "{\"Save\": \"Save\"}\n"),
        ],
    );
    let (code, said, error) = reef(&directory, &["screenshots", "--mark"]);
    assert_eq!((code, error.as_str()), (Some(0), ""));
    assert!(
        said.starts_with("Wrote .reef/screens/marks.json\n"),
        "{said}"
    );
    assert!(said.contains("1 texts are marked."), "{said}");
    // No app is said to run anywhere.
    let (code, _, error) = reef(&directory, &["screenshots"]);
    assert_eq!(code, Some(1));
    assert!(
        error.starts_with("reef screenshots: it is not said where the app runs"),
        "{error}"
    );
    let (code, ..) = reef(&directory, &["pseudo", "--remove"]);
    assert_eq!(code, Some(0));
    assert!(!directory.join(".reef/screens/marks.json").exists());
    assert!(!directory.join("lang/en_XA.json").exists());
}

#[test]
fn the_directories_it_emptied_go_with_its_files_and_no_other_does() {
    let directory = laravel("directories");
    let there = |path: &str| directory.join(path).exists();
    fs::create_dir_all(directory.join("docs/guide/deep")).unwrap();
    fs::write(directory.join("docs/guide/deep/a.md"), "# Deep\n").unwrap();
    said(&directory, &["pseudo"]);
    assert!(there("docs/en-XA/guide/deep/a.md"));
    // One of somebody's own, with nothing in it, keeps the one it is in.
    fs::create_dir_all(directory.join("docs/en-XA/guide/mine")).unwrap();
    fs::create_dir_all(directory.join("lang/de")).unwrap();
    said(&directory, &["pseudo", "--remove"]);
    for gone in ["lang/en_XA", "docs/en-XA/guide/deep", ".reef"] {
        assert!(!there(gone), "{gone}");
    }
    for left in ["lang/nl", "lang/de", "docs/en-XA/guide/mine", "docs/guide"] {
        assert!(there(left), "{left}");
    }
    // Where it wrote nothing, it removes nothing that was empty before.
    fs::create_dir_all(directory.join(".reef")).unwrap();
    said(&directory, &["pseudo", "--remove"]);
    assert!(there(".reef"));
    // A file that somebody changed keeps its directory.
    said(&directory, &["pseudo"]);
    fs::write(directory.join("lang/en_XA/shop.php"), "<?php return [];\n").unwrap();
    said(&directory, &["pseudo", "--remove"]);
    assert!(there("lang/en_XA/shop.php"));
}

#[test]
fn the_directory_of_a_source_that_is_gone_goes_with_its_test_language() {
    let directory = laravel("source-gone");
    said(&directory, &["pseudo"]);
    fs::remove_file(directory.join("docs/start.md")).unwrap();
    assert!(said(&directory, &["pseudo"]).starts_with("Removed docs/en-XA/start.md\n"));
    assert!(!directory.join("docs").exists());
    assert!(directory.join("lang/en_XA/shop.php").exists());
    assert!(directory.join(".reef/pseudo.json").exists());
}

/// A link that leads to a directory of its own is somebody's, whatever is in
/// the directory.
#[cfg(unix)]
#[test]
fn a_link_is_never_taken_away() {
    let directory = laravel("linked");
    said(&directory, &["pseudo"]);
    fs::rename(
        directory.join("lang/en_XA"),
        directory.join("lang/elsewhere"),
    )
    .unwrap();
    std::os::unix::fs::symlink("elsewhere", directory.join("lang/en_XA")).unwrap();
    said(&directory, &["pseudo", "--remove"]);
    assert!(directory.join("lang/en_XA").is_symlink());
    assert!(directory.join("lang/elsewhere/shop.php").exists());
}
