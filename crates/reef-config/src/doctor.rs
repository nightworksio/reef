//! What `reef doctor` says about `reef.toml`.

use std::collections::BTreeSet;

use lunarlight_doctor::{Finding, Location, Report};

use crate::{Config, McpTool, Proposer, read};

/// Adds to `report` what there is to say about the config `text`, read from
/// the file named `file`. Answers the config when it is one, for the checks
/// that come after.
pub fn check(file: &str, text: &str, report: &mut Report) -> Option<Config> {
    let mut add = |finding| report.push("config", "The configuration", finding);
    let config = match read(file, text) {
        Ok(config) => config,
        Err(errors) => {
            for error in errors.mistakes {
                let place = Location::at_column(file, error.line, error.column);
                let means = "Reef cannot use this configuration.";
                add(Finding::fail(error.what, means, error.fix).at(place));
            }
            return None;
        }
    };
    let mut warn = |what: String, means, todo| {
        add(Finding::warn(what, means, todo).at(Location::in_file(file)));
    };
    if config.project.catalogs.is_empty() {
        warn(
            "the project has no catalog".to_owned(),
            "Reef has nothing to check or translate.",
            "add a `[[catalog]]` with its `format` and `path`",
        );
    }
    if config.project.locales.is_empty() {
        warn(
            "the project has no locale but its source".to_owned(),
            "Reef has nothing to translate into.",
            "add the languages to `locales` in `[project]`",
        );
    }
    let by_address: Vec<String> = config
        .auth
        .iter()
        .filter(|way| way.by_address())
        .map(|way| format!("`{}`", way.name()))
        .collect();
    if !by_address.is_empty() && config.people.is_empty() {
        warn(
            format!(
                "`[editor.people]` names nobody who could sign in by {}",
                by_address.join(", ")
            ),
            "That way signs in whoever is named there, by their address, and nobody else.",
            "add an `[editor.people.<id>]` with an `email` for each person, or invite them",
        );
    }
    let chains = config.route.locales.values().chain([&config.route.default]);
    let asked: BTreeSet<&Proposer> = chains.flatten().collect();
    for id in config.engines.keys() {
        if !asked.contains(&Proposer::Engine(id.clone())) {
            warn(
                format!("no route leads to the engine `{id}`"),
                "It is never asked for a translation.",
                "name it in `[route]`, or remove it",
            );
        }
    }
    let stranded: Vec<String> = config
        .project
        .locales
        .iter()
        .filter(|locale| config.workflow.get(locale).machine.is_none())
        .filter(|locale| {
            let chain = config.route.get(locale);
            chain
                .iter()
                .any(|proposer| matches!(proposer, Proposer::Engine(_)))
        })
        .map(|locale| format!("`{locale}`"))
        .collect();
    if !stranded.is_empty() {
        warn(
            format!(
                "the workflow of {} has no state for an engine's translation",
                stranded.join(", ")
            ),
            "Reef keeps nothing the engines routed there propose.",
            "set `machine` in `[workflow]` to the state their translations wait in",
        );
    }
    if config.mcp.opens(McpTool::Translate) && config.engines.is_empty() {
        warn(
            "`translate` is open in `[mcp]`, and the project has no engine".to_owned(),
            "A coding assistant that calls it gets no translation.",
            "add an `[[engine]]`, or remove `translate` from `[mcp]`",
        );
    }
    add(Finding::ok(format!("{file} can be read")));
    let open: Vec<&str> = config.mcp.open().map(McpTool::name).collect();
    let open = if open.is_empty() {
        "nothing".to_owned()
    } else {
        open.join(", ")
    };
    let said = format!(
        "`reef mcp` opens {open} to a coding assistant, over its input and output; over HTTP it is \
         the container layer's, and to come"
    );
    report.push("mcp", "Coding assistants", Finding::ok(said));
    Some(config)
}
