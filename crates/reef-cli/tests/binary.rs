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

#[test]
fn without_a_command_it_says_how_it_is_used() {
    let directory = directory("usage");
    let usage = (
        Some(2),
        String::new(),
        "usage: reef init | reef typed [--lang ts|php|rust] [--check]\n".to_owned(),
    );
    assert_eq!(reef(&directory, &[]), usage);
    assert_eq!(reef(&directory, &["init", "now"]), usage);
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
