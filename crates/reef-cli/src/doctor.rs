//! `reef doctor`: what there is to say about `reef.toml`, whether each of its
//! catalogs is there, and what it asks for that the layer Reef runs on cannot
//! serve.

use std::fs;
use std::path::Path;

use lunarlight_doctor::{ExitCodes, Finding, Location, Report};
use reef_config::{Config, Layer};

use crate::walk;

/// How a report is written, each by `lunarlight-doctor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// Lines for a person.
    Text,
    /// JSON, as `lunarlight-doctor`'s schema describes it.
    Json,
    /// Annotations on a GitHub Actions run.
    Github,
    /// The summary of a step.
    Markdown,
    /// SARIF 2.1.0, for code scanning.
    Sarif,
}

impl Format {
    /// Every format, by the name `--format` takes.
    const ALL: [(&str, Self); 5] = [
        ("text", Self::Text),
        ("json", Self::Json),
        ("github", Self::Github),
        ("markdown", Self::Markdown),
        ("sarif", Self::Sarif),
    ];

    /// The format `--format` names `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let all = Self::ALL.into_iter();
        all.into_iter()
            .find(|(named, _)| *named == name)
            .map(|(_, format)| format)
    }

    /// `report`, written in this format. Each renderer escapes what the
    /// report quotes, as its reader needs.
    pub(crate) fn render(self, report: &Report) -> String {
        match self {
            Self::Text => report.text().to_string(),
            Self::Json => report.json().to_string(),
            Self::Github => report.github().to_string(),
            Self::Markdown => report.markdown().to_string(),
            Self::Sarif => report.sarif().to_string(),
        }
    }
}

/// What `reef doctor` is asked to do.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    /// The configuration, from the project's root.
    config: String,
    /// The layer it is held to, where it is not the one the configuration
    /// names.
    layer: Option<Layer>,
    /// How the report is written.
    format: Format,
}

/// The options `arguments` give, each written once as `--name value` or
/// `--name=value`. `None` where one is not an option of `reef doctor`, or
/// has no value it takes.
fn options(arguments: &[&str]) -> Option<Options> {
    let mut options = Options {
        config: "reef.toml".to_owned(),
        layer: None,
        format: Format::Text,
    };
    let mut seen = Vec::new();
    let mut rest = arguments.iter().copied();
    while let Some(argument) = rest.next() {
        let (name, value) = match argument.split_once('=') {
            Some(pair) => pair,
            None => (argument, rest.next()?),
        };
        if seen.contains(&name) {
            return None;
        }
        seen.push(name);
        match name {
            "--config" => value.clone_into(&mut options.config),
            "--layer" => {
                let layer = Layer::ALL.into_iter().find(|layer| layer.name() == value);
                options.layer = Some(layer?);
            }
            "--format" => options.format = Format::named(value)?,
            _ => return None,
        }
    }
    Some(options)
}

/// Runs `reef doctor` with `arguments` on the project in `root`, and answers
/// its exit code and its report. `None` where the arguments are not its own.
pub(crate) fn doctor(root: &Path, arguments: &[&str]) -> Option<(u8, String)> {
    let options = options(arguments)?;
    let file = options.config.as_str();
    let mut report = Report::new("reef doctor");
    match fs::read_to_string(root.join(file)) {
        Ok(text) => {
            if let Some(config) = reef_config::check(file, &text, &mut report) {
                let paths = walk::files(root, &config);
                reef_checks::sourced(&config, &paths, &mut report);
                let layer = options.layer.unwrap_or(config.layer);
                reef_config::served(file, &text, &config, layer, &mut report);
                let config = Config { layer, ..config };
                reef_store::check(file, &config, &mut report);
            }
        }
        Err(error) => {
            let finding = Finding::fail(
                format!("{file} cannot be read: {error}"),
                "Reef has no configuration to work with.",
                "write one with `reef init`, or name another with `--config`",
            );
            let finding = finding.at(Location::in_file(file));
            report.push("config", "The configuration", finding);
        }
    }
    let written = options.format.render(&report);
    Some((report.exit_code(ExitCodes::FAILURES), written))
}

#[cfg(test)]
mod tests {
    use reef_config::Layer;

    use super::{Format, Options, options};

    #[test]
    fn each_option_is_read_with_its_value_beside_it_or_after_it() {
        assert_eq!(
            options(&[]),
            Some(Options {
                config: "reef.toml".to_owned(),
                layer: None,
                format: Format::Text,
            })
        );
        assert_eq!(
            options(&[
                "--config",
                "a=b.toml",
                "--layer=serverless",
                "--format",
                "sarif"
            ]),
            Some(Options {
                config: "a=b.toml".to_owned(),
                layer: Some(Layer::Serverless),
                format: Format::Sarif,
            })
        );
    }

    #[test]
    fn what_is_not_an_option_of_doctor_is_refused() {
        for arguments in [
            &["--layer"][..],
            &["--layer", "edge"],
            &["--format=yaml"],
            &["--config", "a", "--config=b"],
            &["--online"],
            &["--online=true"],
            &["--online", "true"],
            &["reef.toml"],
        ] {
            assert_eq!(options(arguments), None, "{arguments:?}");
        }
    }
}
