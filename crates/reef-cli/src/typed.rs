//! `reef typed`: the types of the keys, for each language the code is in.

use std::error::Error;
use std::fmt::{self, Write as _};
use std::fs;
use std::path::Path;

use reef_config::{Config, TypedLanguage};
use reef_typed::{Messages, Naming};

/// How `reef typed` is run.
pub(crate) const USAGE: &str = "reef typed [--lang ts|php|rust] [--check]";

/// That `reef typed` was not run as [`USAGE`] says.
#[derive(Debug)]
pub(crate) struct Usage;

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "usage: {USAGE}")
    }
}

impl Error for Usage {}

/// Writes the files of each language `arguments` or `reef.toml` in `root`
/// names, and answers what there is to say about them. With `--check`, writes
/// nothing, and fails where a file is not as it would be written.
pub(crate) fn typed(root: &Path, arguments: &[&str]) -> Result<String, Box<dyn Error>> {
    let (languages, check) = parsed(arguments)?;
    let text = fs::read_to_string(root.join("reef.toml"))
        .map_err(|error| format!("reef.toml cannot be read: {error}"))?;
    let config = reef_config::read("reef.toml", &text)?;
    let languages = languages.unwrap_or_else(|| config.typed.languages.clone());
    if languages.is_empty() {
        return Err(
            "the project has no catalogs of a language Reef writes types for; \
                    set [typed.ts], [typed.php] or [typed.rust] in reef.toml"
                .into(),
        );
    }
    let mut files = Vec::new();
    crate::init::list(root, "", &mut files);
    let mut said = String::new();
    let mut stale = Vec::new();
    for language in languages {
        let formats = match language {
            TypedLanguage::Ts => &config.typed.ts.formats,
            TypedLanguage::Php => &config.typed.php.formats,
            TypedLanguage::Rust => &config.typed.rust.formats,
        };
        let read = |path: &str| fs::read_to_string(root.join(path)).map_err(|e| e.to_string());
        let sources = reef_typed::sources(&config.project, formats, &files, &read)?;
        let messages = Messages::of(sources.iter().map(|(format, catalog)| (*format, catalog)));
        for (path, text) in written_files(&config, language, &messages)? {
            let there = fs::read_to_string(root.join(&path)).ok();
            let count = match messages.list.len() {
                1 => "1 key".to_owned(),
                count => format!("{count} keys"),
            };
            if there.as_deref() == Some(text.as_str()) {
                let _ = writeln!(said, "{path} is as it is written ({count}).");
            } else if check {
                stale.push(path);
            } else {
                let file = root.join(&path);
                if let Some(directory) = file.parent() {
                    fs::create_dir_all(directory)
                        .map_err(|error| format!("{path} cannot be written: {error}"))?;
                }
                fs::write(&file, text)
                    .map_err(|error| format!("{path} cannot be written: {error}"))?;
                let _ = writeln!(said, "Wrote {path} ({count}).");
            }
        }
        if !messages.unread.is_empty() {
            let keys: Vec<String> = messages.unread.iter().map(ToString::to_string).collect();
            let _ = writeln!(
                said,
                "The arguments of these keys are not typed, as their text does not read: {}",
                keys.join(", ")
            );
        }
    }
    if stale.is_empty() {
        Ok(said.trim_end().to_owned())
    } else {
        let (are, them) = if stale.len() == 1 {
            ("is", "it")
        } else {
            ("are", "them")
        };
        Err(format!(
            "{said}{} {are} not as `reef typed` writes {them}; run it, and commit what it writes",
            stale.join(", ")
        )
        .into())
    }
}

/// The languages asked for, where any is, and whether only to check.
fn parsed(arguments: &[&str]) -> Result<(Option<Vec<TypedLanguage>>, bool), Usage> {
    let mut languages: Option<Vec<TypedLanguage>> = None;
    let mut check = false;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match *argument {
            "--check" => check = true,
            "--lang" => {
                let language = rest
                    .next()
                    .and_then(|name| TypedLanguage::named(name))
                    .ok_or(Usage)?;
                languages.get_or_insert_with(Vec::new).push(language);
            }
            _ => return Err(Usage),
        }
    }
    Ok((languages, check))
}

/// The files of `language` for `messages`, each with its path.
fn written_files(
    config: &Config,
    language: TypedLanguage,
    messages: &Messages,
) -> Result<Vec<(String, String)>, String> {
    let named = |wrong: Vec<Naming>| {
        let each: Vec<String> = wrong.iter().map(ToString::to_string).collect();
        format!(
            "the {} types cannot be written: {}",
            language.name(),
            each.join("; ")
        )
    };
    Ok(match language {
        TypedLanguage::Ts => {
            let ts = &config.typed.ts;
            vec![(ts.out.clone(), reef_typed::typescript(messages, ts))]
        }
        TypedLanguage::Php => {
            let php = &config.typed.php;
            let written = reef_typed::php(messages, php).map_err(named)?;
            vec![
                (php.out.clone(), written.class),
                (php.stub.clone(), written.stub),
            ]
        }
        TypedLanguage::Rust => {
            let rust = &config.typed.rust;
            vec![(rust.out.clone(), reef_typed::rust(messages).map_err(named)?)]
        }
    })
}
