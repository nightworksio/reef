use std::path::PathBuf;

use reef_model::Locale;

use super::*;

/// An empty directory of one test, holding `files`.
fn project(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("reef-check-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    for (path, text) in files {
        let path = directory.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(&directory).unwrap();
    directory
}

const CONFIG: &str = "[project]
source = \"en\"
locales = [\"de\", \"nl\"]
[[catalog]]
format = \"laravel-json\"
path = \"lang/{locale}.json\"
[scan]
frameworks = [\"laravel\"]
";

/// A Laravel app whose Dutch misses a placeholder, and which has a message
/// no code asks for, with `more` in its `reef.toml`.
fn laravel(test: &str, more: &str) -> PathBuf {
    project(
        test,
        &[
            ("reef.toml", &format!("{CONFIG}{more}")),
            (
                "lang/en.json",
                "{\"Hello :name\": \"Hello :name\", \"Save\": \"Save\", \"Old\": \"Old\"}\n",
            ),
            (
                "lang/de.json",
                "{\"Hello :name\": \"Hallo :name\", \"Save\": \"Speichern\", \"Old\": \"Alt\"}\n",
            ),
            (
                "lang/nl.json",
                "{\"Hello :name\": \"Hallo :naam\", \"Save\": \"Opslaan\", \"Old\": \"Oud\"}\n",
            ),
            (
                "app/Pay.php",
                "<?php echo __('Hello :name', ['name' => $n]); echo __('Save');\n",
            ),
        ],
    )
}

#[test]
fn its_options_are_read() {
    let all = options(&[
        "--locale",
        "de,NL",
        "--locale=fr",
        "--config=app/reef.toml",
        "--format",
        "github",
    ])
    .unwrap();
    assert_eq!(
        all.asked.locales,
        ["de", "nl", "fr"].map(|tag| tag.parse::<Locale>().unwrap())
    );
    assert_eq!(all.config, "app/reef.toml");
    assert_eq!(all.format, Format::Github);
    assert_eq!(
        options(&[]),
        Ok(Options {
            asked: Asked::default(),
            config: "reef.toml".to_owned(),
            format: Format::Text,
        })
    );
    assert_eq!(
        options(&["--config"]),
        Err("`--config` needs a value".to_owned())
    );
    assert_eq!(
        options(&["--format=yaml"]),
        Err(
            "`yaml` is no format of the report; write text, json, github, markdown or sarif"
                .to_owned()
        )
    );
    assert_eq!(
        options(&["--outdated"]),
        Err("`--outdated` is not an option of reef check".to_owned())
    );
    assert_eq!(
        options(&["-x=1"]),
        Err("`-x=1` is not an option of reef check".to_owned())
    );
    assert!(options(&["--locale", "not a tag"]).is_err());
}

#[test]
fn a_project_is_held_to_its_checks_and_fails_where_one_is_an_error() {
    let directory = laravel("fails", "");
    let (code, said) = check(&directory, &["--locale=nl"]);
    assert_eq!(
        said,
        "[warn] unused: Unused keys
  what:  1 used by no code: `Old`
  means: they are kept and translated for nothing, or code asks for them in a way the scan does not read
  todo:  remove them, or name the keys code builds in `dynamic` of `[scan]`
  at:    lang/en.json
[fail] placeholders: Placeholders
  what:  `Hello :name` in nl: `:name` is missing
  means: the app fills in other values than the source asks for, or shows a placeholder as it is
  todo:  write each placeholder of the source as the source writes it
  at:    lang/nl.json
[fail] placeholders: Placeholders
  what:  `Hello :name` in nl: `:naam` is no placeholder of the message
  means: the app fills in other values than the source asks for, or shows a placeholder as it is
  todo:  write each placeholder of the source as the source writes it
  at:    lang/nl.json
[ok]   checked: What was checked
  what:  3 messages in 1 catalogs of the source language, held to 1 languages
[fail] reef check: 2 failed, 1 warned, 1 ok, 0 skipped
"
    );
    assert_eq!(code, 1);
    // German has nothing wrong but what is not used.
    let (code, said) = check(&directory, &["--locale", "de", "--format", "json"]);
    assert_eq!(code, 0);
    assert!(said.starts_with('{'), "{said}");
    assert!(said.contains("\"name\":\"reef check\""), "{said}");
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn the_code_is_read_only_where_its_keys_are_checked() {
    let directory = laravel(
        "unused-off",
        "[checks]\nunused = \"off\"\nunknown = \"off\"\nplaceholders = \"warn\"\n\
         hardcoded = \"off\"\n",
    );
    let (code, said) = check(&directory, &[]);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("unused"), "{said}");
    assert!(
        said.ends_with("[warn] reef check: 0 failed, 2 warned, 1 ok, 0 skipped\n"),
        "{said}"
    );
    let _ = fs::remove_dir_all(directory);

    let unnamed = CONFIG.replace("frameworks = [\"laravel\"]", "frameworks = []");
    let directory = project(
        "unnamed",
        &[
            ("reef.toml", unnamed.as_str()),
            ("lang/en.json", "{\"Save\": \"Save\"}\n"),
        ],
    );
    let (code, said) = check(&directory, &[]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(
            "[skip] unused: Unused keys\n  what:  no framework is named in `frameworks` of \
             `[scan]`, so nothing says how the code asks for a key or shows a text; \
             name them, or set `unused`, `unknown` and `hardcoded` to `\"off\"` in `[checks]`\n[skip] unknown: Unknown keys\n"
        ),
        "{said}"
    );
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn what_stops_a_check_is_said_on_one_line() {
    let directory = project("stops", &[]);
    assert_eq!(
        check(&directory, &["--format"]),
        (2, format!("reef check: `--format` needs a value\n{USAGE}"))
    );
    let (code, said) = check(&directory, &[]);
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef check: reef.toml cannot be read: "),
        "{said}"
    );
    assert!(said.ends_with("; `reef init` writes one"), "{said}");
    fs::write(directory.join("reef.toml"), "[project]\n").unwrap();
    let (code, said) = check(&directory, &[]);
    assert_eq!(code, 2);
    assert!(said.starts_with("reef check: reef.toml:"), "{said}");
    assert!(said.contains("`source` is missing"), "{said}");
    fs::write(directory.join("reef.toml"), CONFIG).unwrap();
    assert_eq!(
        check(&directory, &["--locale=fr"]),
        (
            2,
            "reef check: `fr` is not a language the project is translated into; add it to \
             `locales` in reef.toml, or name one of them"
                .to_owned()
        )
    );
    // A file every check needs, and which does not read.
    let glossary = directory.join(".reef/glossary.toml");
    fs::create_dir_all(glossary.parent().unwrap()).unwrap();
    fs::write(&glossary, "[[term]\n").unwrap();
    let (code, said) = check(&directory, &[]);
    assert_eq!(code, 2);
    assert!(
        said.starts_with("reef check: .reef/glossary.toml: "),
        "{said}"
    );
    assert!(!said.contains('\n'), "{said}");
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn a_catalog_whose_sidecar_does_not_read_is_checked_and_fails_the_gate() {
    let directory = laravel(
        "unkept",
        "[checks]\nunused = \"off\"\nhardcoded = \"off\"\nplaceholders = \"warn\"\n",
    );
    let sidecar = directory.join(".reef/state/nl/lang/nl.json.jsonl");
    fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
    fs::write(&sidecar, "not a record\n").unwrap();
    let (code, said) = check(&directory, &["--locale=nl", "--format=github"]);
    assert_eq!(
        said,
        "::error title=reef check%3A A state sidecar,file=.reef/state/nl/lang/nl.json.jsonl::line \
         1: this is not a record: expected ident; write the record as Reef does, or remove the \
         line and run Reef again%0Awhere each translation of its catalog stands is not known, so \
         `outdated` is not checked there%0Aput it right, or remove the line it names, and run \
         again\n::warning title=reef check%3A Placeholders,file=lang/nl.json::`Hello :name` in \
         nl: `:name` is missing%0Athe app fills in other values than the source asks for, or \
         shows a placeholder as it is%0Awrite each placeholder of the source as the source \
         writes it\n::warning title=reef check%3A Placeholders,file=lang/nl.json::`Hello :name` \
         in nl: `:naam` is no placeholder of the message%0Athe app fills in other values than \
         the source asks for, or shows a placeholder as it is%0Awrite each placeholder of the \
         source as the source writes it\n"
    );
    assert_eq!(code, 1);
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn a_text_the_code_shows_is_told_where_it_is() {
    let directory = laravel(
        "hardcoded",
        "[checks]\nunused = \"off\"\nplaceholders = \"off\"\n",
    );
    let view = directory.join("resources/views/pay.blade.php");
    fs::create_dir_all(view.parent().unwrap()).unwrap();
    fs::write(&view, "<h1>{{ __('Save') }}</h1>\n<p>Pay now</p>\n").unwrap();
    let (code, said) = check(&directory, &["--locale=nl"]);
    assert_eq!(
        said,
        "[warn] hardcoded: Hard-coded text
  what:  1 written in the code: `Pay now` (line 2)
  means: the app shows text no translator sees
  todo:  move it into a catalog; where it is not to be translated, say so in a comment that starts with `reef-ignore`
  at:    resources/views/pay.blade.php:2
[ok]   checked: What was checked
  what:  3 messages in 1 catalogs of the source language, held to 1 languages
[warn] reef check: 0 failed, 1 warned, 1 ok, 0 skipped
"
    );
    assert_eq!(code, 0);
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn a_catalog_that_leads_to_no_source_fails_the_gate_at_its_line() {
    let directory = laravel("sourceless", "[checks]\nunused = \"off\"\n");
    let config = fs::read_to_string(directory.join("reef.toml")).unwrap();
    let typo = config.replace("lang/{locale}.json", "language/{locale}.json");
    fs::write(directory.join("reef.toml"), typo).unwrap();
    let (code, said) = check(&directory, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.starts_with(
            "[fail] source: A catalog without a source\n  what:  `language/{locale}.json` leads to \
             no file in `en`, the source language\n"
        ),
        "{said}"
    );
    assert!(said.contains("\n  at:    reef.toml:6:1\n"), "{said}");
    assert!(
        said.contains("[warn] checked: What was checked\n  what:  0 messages in 0 catalogs"),
        "{said}"
    );
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn a_placeholder_is_not_failed_for_the_values_of_a_helper() {
    let directory = laravel("helper", "[checks]\nunused = \"off\"\n");
    let config = fs::read_to_string(directory.join("reef.toml")).unwrap();
    let write = |path: &str, text: &str| fs::write(directory.join(path), text).unwrap();
    write(
        "lang/en.json",
        "{\"wait.left\": \":hoursh left\", \"wait.by\": \"By :name\"}\n",
    );
    write(
        "lang/nl.json",
        "{\"wait.left\": \"nog :hoursuur\", \"wait.by\": \"Door :name\"}\n",
    );
    write(
        "app/Pay.php",
        "<?php Copy::of('wait.left', ['hours' => $h]); __('wait.by', ['name' => $n]);\n",
    );
    let said = |more: &str| {
        write("reef.toml", &format!("{config}{more}"));
        check(&directory, &["--locale=nl"])
    };
    // A helper nothing is said of, and one of which it is not said what it
    // passes.
    let call = "[[scan.call]]\nframework = \"laravel\"\nname = \"Copy::of\"\n";
    for more in ["", call] {
        let (code, said) = said(more);
        assert_eq!(code, 0, "{said}");
        assert!(
            said.contains(
                "[warn] placeholders: Placeholders\n  what:  `wait.left` in nl: `:hoursh` is \
                 missing, unless the value has a shorter name: "
            ),
            "{said}"
        );
    }
    let (code, whole) = said(&format!("{call}values = 1\n"));
    assert_eq!(code, 0, "{whole}");
    assert!(!whole.contains("placeholders"), "{whole}");
    // What is wrong all the same is still one.
    write(
        "lang/nl.json",
        "{\"wait.left\": \"nog uren\", \"wait.by\": \"Door :name\"}\n",
    );
    let (code, lost) = said(call);
    assert_eq!(code, 1, "{lost}");
    let _ = fs::remove_dir_all(directory);
}
