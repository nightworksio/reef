//! What `reef doctor` says a catalog's format loses of the workflow's states.

use lunarlight_doctor::Report;
use reef_model::{CatalogFiles, FormatId, StateMap};
use reef_workflow::{STATES, check};

use crate::config;
use crate::tables::{po, xliff};

const PO: &str = "[[catalog]]\nformat = \"po\"\npath = \"locale/{locale}/django.po\"\n";
const XLIFF: &str = "[[catalog]]\nformat = \"xliff\"\npath = \"i18n/{locale}.xlf\"\n";
const PHP: &str = "[[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n";

/// Each finding, as its status and the sentences it has.
fn found(more: &str) -> Vec<String> {
    found_with(more, &|files| match files.format {
        FormatId::Po => Some(po()),
        FormatId::Xliff => Some(xliff()),
        _ => None,
    })
}

/// Each finding, with the state tables `table` gives.
fn found_with(more: &str, table: &dyn Fn(&CatalogFiles) -> Option<StateMap>) -> Vec<String> {
    let config = config(more);
    let mut report = Report::new("reef doctor");
    check("reef.toml", &config, table, &mut report);
    report
        .checks()
        .iter()
        .map(|checked| {
            assert_eq!(checked.id(), STATES);
            let finding = checked.finding();
            let place = finding
                .location()
                .map(ToString::to_string)
                .unwrap_or_default();
            let said = [Some(finding.what()), finding.means(), finding.todo()];
            let said: Vec<&str> = said.into_iter().flatten().collect();
            format!("{} {place} {}", finding.status(), said.join(" | "))
        })
        .collect()
}

#[test]
fn where_the_sidecar_keeps_what_the_file_cannot_say_nothing_is_lost() {
    assert_eq!(
        found(PO),
        [
            "ok reef.toml the sidecar keeps `outdated` and `reviewed` for the `po` catalog \
          `locale/{locale}/django.po`, which it cannot say"
        ]
    );
    let sidecar = format!("{PO}{PHP}[state.authority]\npo = \"sidecar\"\n");
    assert_eq!(found(&sidecar), Vec::<String>::new());
}

#[test]
fn where_the_file_wins_a_state_it_cannot_say_is_a_warning() {
    let text = format!(
        "{PO}{XLIFF}[state.authority]\npo = \"file\"\nxliff = \"file\"\n\
         [workflow]\npreset = \"standard\"\n[[workflow.state]]\nid = \"legal\"\n\
         [[workflow.transition]]\nfrom = \"approved\"\nto = \"legal\"\nrole = \"admin\"\n"
    );
    assert_eq!(
        found(&text),
        [
            "warn reef.toml the `po` catalog `locale/{locale}/django.po` cannot say \
             `outdated`, `reviewed` and `legal` | The file wins where it disagrees with the \
             record, so a move made in the file is recorded as a state the file says. It says \
             `outdated` as `machine`, `reviewed` as `approved`, `legal` not at all. | write \
             `po = \"both\"` in `[state.authority]`, so that such a move is a conflict to settle",
            "warn reef.toml the `xliff` catalog `i18n/{locale}.xlf` cannot say `outdated` and \
             `legal` | The file wins where it disagrees with the record, so a move made in the \
             file is recorded as a state the file says. It says `outdated` as `machine` or \
             `missing`, `legal` not at all. | write `xliff = \"both\"` in \
             `[state.authority]`, so that such a move is a conflict to settle",
        ]
    );
}

#[test]
fn a_state_the_file_is_read_as_that_the_workflow_lacks_is_a_warning_per_workflow() {
    // German's workflow is the project's, written again.
    let text = format!(
        "{PO}[workflow.locale.nl]\npreset = \"simple\"\n\
         [workflow.locale.de]\nuntracked = \"machine\"\n"
    );
    assert_eq!(
        found(&text),
        [
            "ok reef.toml the sidecar keeps `outdated` and `reviewed` for the `po` catalog \
             `locale/{locale}/django.po`, which it cannot say",
            "ok reef.toml the sidecar keeps `outdated` and `done` for the `po` catalog \
             `locale/{locale}/django.po` in `nl`, which it cannot say",
            "warn reef.toml the `po` catalog `locale/{locale}/django.po` reads states the \
             workflow does not have in `nl` | It reads `fuzzy` as `machine`, `translated` as \
             `approved`, which are passed over, so a translation in one is recorded as one \
             without a record would be. | give the catalog a `states` table that reads them as \
             states of the workflow, or add those states to it",
        ]
    );
    // Two locales with the same workflow are named together.
    let text = format!(
        "{PO}[workflow.locale.nl]\npreset = \"simple\"\n\
         [workflow.locale.de]\npreset = \"simple\"\n"
    );
    assert!(found(&text)[1].contains(" in `de`, `nl`, "));
}

#[test]
fn a_format_without_states_has_nothing_to_lose() {
    assert_eq!(found(PHP), Vec::<String>::new());
}

#[test]
fn a_format_that_says_every_state_loses_nothing() {
    let all = StateMap::of(
        &[
            ("machine", "machine"),
            ("outdated", "outdated"),
            ("reviewed", "reviewed"),
            ("approved", "approved"),
        ],
        &[
            ("machine", &["machine"]),
            ("outdated", &["outdated"]),
            ("reviewed", &["reviewed"]),
            ("approved", &["approved"]),
        ],
    );
    let text = format!("{XLIFF}[state.authority]\nxliff = \"file\"\n");
    assert_eq!(
        found_with(&text, &|_| Some(all.clone())),
        Vec::<String>::new()
    );
    // One state it cannot say is named alone.
    let all_but_outdated = StateMap::of(
        &[
            ("machine", "machine"),
            ("reviewed", "reviewed"),
            ("approved", "approved"),
        ],
        &[
            ("machine", &["machine"]),
            ("reviewed", &["reviewed"]),
            ("approved", &["approved"]),
        ],
    );
    let found = found_with(&text, &|_| Some(all_but_outdated.clone()));
    assert_eq!(found.len(), 1);
    assert!(
        found[0].starts_with(
            "warn reef.toml the `xliff` catalog `i18n/{locale}.xlf` cannot say `outdated` | "
        ),
        "{found:?}"
    );
}
