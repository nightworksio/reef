//! What `reef doctor` says about the states a catalog's format can write.

use lunarlight_doctor::{Finding, Location, Report};
use reef_config::{Authority, Config, Workflow};
use reef_model::{CatalogFiles, Locale, State};

use crate::StateTable;

/// The id the doctor's findings about formats' states have.
pub const STATES: &str = "states";

/// Adds to `report` what each catalog of `config`, read from the file named
/// `file`, loses of its workflows' states, by the state table `table` gives
/// its files, where their format writes states.
///
/// The record keeps a state the format cannot say. Where the file wins a
/// disagreement, though, a move made in the file can only be recorded as a
/// state the file says, and that is a warning. A state the file is read as
/// that the workflow does not have is a warning wherever the file is
/// believed.
pub fn check<T: StateTable>(
    file: &str,
    config: &Config,
    table: &dyn Fn(&CatalogFiles) -> Option<T>,
    report: &mut Report,
) {
    let title = "What the catalogs can say of where a translation stands";
    let mut add = |finding: Finding| {
        report.push(STATES, title, finding.at(Location::in_file(file)));
    };
    let workflows = workflows(config);
    for files in &config.project.catalogs {
        let Some(table) = table(files) else {
            continue;
        };
        let format = files.format.name();
        let authority = config.states.authority(files.format);
        if authority == Authority::Sidecar {
            continue;
        }
        let catalog = format!("`{format}` catalog `{}`", files.path);
        for (workflow, locales) in &workflows {
            let of = locales.as_ref().map_or_else(String::new, |locales| {
                let locales: Vec<String> = locales.iter().map(|tag| format!("`{tag}`")).collect();
                format!(" in {}", locales.join(", "))
            });
            let lost = lost(&table, workflow);
            if !lost.is_empty() {
                let states = listed(lost.iter().map(|(state, _)| *state));
                let said: Vec<String> = lost
                    .iter()
                    .map(|(state, back)| match back.as_slice() {
                        [] => format!("`{state}` not at all"),
                        back => format!("`{state}` as {}", either(back)),
                    })
                    .collect();
                if authority == Authority::File {
                    add(Finding::warn(
                        format!("the {catalog} cannot say {states}{of}"),
                        format!(
                            "The file wins where it disagrees with the record, so a move made \
                             in the file is recorded as a state the file says. It says {}.",
                            said.join(", ")
                        ),
                        format!(
                            "write `{format} = \"both\"` in `[state.authority]`, so that such \
                             a move is a conflict to settle"
                        ),
                    ));
                } else {
                    add(Finding::ok(format!(
                        "the sidecar keeps {states} for the {catalog}{of}, which it cannot say"
                    )));
                }
            }
            let foreign: Vec<String> = table
                .reads()
                .into_iter()
                .filter(|(_, state)| !workflow.states.contains(state))
                .map(|(native, state)| format!("`{native}` as `{state}`"))
                .collect();
            if !foreign.is_empty() {
                add(Finding::warn(
                    format!("the {catalog} reads states the workflow does not have{of}"),
                    format!(
                        "It reads {}, which are passed over, so a translation in one is \
                         recorded as one without a record would be.",
                        foreign.join(", ")
                    ),
                    "give the catalog a `states` table that reads them as states of the \
                     workflow, or add those states to it",
                ));
            }
        }
    }
}

/// Each workflow of `config` once, with the locales it is theirs, or none
/// for the project's.
fn workflows(config: &Config) -> Vec<(&Workflow, Option<Vec<&Locale>>)> {
    let mut all: Vec<(&Workflow, Option<Vec<&Locale>>)> = vec![(&config.workflow.default, None)];
    for (locale, workflow) in &config.workflow.locales {
        match all.iter_mut().find(|(other, _)| *other == workflow) {
            Some((_, Some(locales))) => locales.push(locale),
            Some((_, None)) => {}
            None => all.push((workflow, Some(vec![locale]))),
        }
    }
    all
}

/// Each state of `workflow` a translation in it is not read back as, with
/// those it is read back as instead. A translation is never written as
/// missing.
fn lost<'w, 't>(
    table: &'t impl StateTable,
    workflow: &'w Workflow,
) -> Vec<(&'w State, Vec<&'t State>)> {
    workflow
        .states
        .iter()
        .filter(|state| state.as_str() != State::MISSING)
        .map(|state| (state, table.round_trip(state)))
        .filter(|(state, back)| !back.contains(state))
        .collect()
}

/// `states` in backticks, as a list.
fn listed<'s>(states: impl Iterator<Item = &'s State>) -> String {
    let states: Vec<String> = states.map(|state| format!("`{state}`")).collect();
    match states.as_slice() {
        [] | [_] => states.concat(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// `states` in backticks, one or another.
fn either(states: &[&State]) -> String {
    let states: Vec<String> = states.iter().map(|state| format!("`{state}`")).collect();
    states.join(" or ")
}
