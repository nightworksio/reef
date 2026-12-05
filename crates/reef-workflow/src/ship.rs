//! The ship rules: whether a build may ship its translations to an
//! environment.

use std::collections::BTreeMap;

use lunarlight_doctor::{Finding, Location, Report};
use reef_config::{PerLocale, Workflow};
use reef_model::{Key, Locale, State};

/// The id the gate's report gives the ship rules' findings.
pub const ID: &str = "ship";

/// The most keys a finding names. A report that lists ten thousand keys is
/// read by no one.
const NAMED: usize = 20;

/// One translation a build would ship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shipped<'a> {
    /// Its locale.
    pub locale: &'a Locale,
    /// Its key.
    pub key: &'a Key,
    /// Its state.
    pub state: &'a State,
    /// Where it is written, where that is known: a finding points there.
    pub location: Option<Location>,
}

/// The gate's report for a build that would ship `translations` to
/// `environment`: everything `checks` found, then what the ship rules find.
///
/// A translation may ship when its locale's workflow has its state and lets
/// `environment` ship it. An environment `[workflow.ship]` does not name
/// ships every state, and a missing translation is not shipped at all: the
/// `missing` check is about those. The build may ship when the report
/// fails nowhere.
///
/// ```
/// use lunarlight_doctor::{Report, Status};
/// use reef_model::{Key, Locale, State};
/// use reef_workflow::{Shipped, ship};
///
/// let text = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\
///             [workflow.ship]\nproduction = [\"approved\"]\n";
/// let config = reef_config::read("reef.toml", text)?;
/// let nl: Locale = "nl".parse()?;
/// let (key, machine) = (Key::new("auth.failed"), State::new("machine"));
/// let shipped = Shipped { locale: &nl, key: &key, state: &machine, location: None };
///
/// let checks = Report::new("reef check");
/// let report = ship(&config.workflow, "production", [shipped.clone()], &checks);
/// assert_eq!(report.status(), Status::Fail);
/// let report = ship(&config.workflow, "staging", [shipped], &checks);
/// assert_eq!(report.status(), Status::Skip);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn ship<'a>(
    workflows: &PerLocale<Workflow>,
    environment: &str,
    translations: impl IntoIterator<Item = Shipped<'a>>,
    checks: &Report,
) -> Report {
    let mut report = Report::new(checks.name());
    for checked in checks.checks() {
        report.push(checked.id(), checked.title(), checked.finding().clone());
    }
    let title = format!("What may ship to `{environment}`");
    let mut add = |finding| report.push(ID, &title, finding);
    let ruled = workflows
        .locales
        .values()
        .chain([&workflows.default])
        .any(|workflow| workflow.ship.contains_key(environment));
    if !ruled {
        add(Finding::skip(format!("`{environment}` has no ship rules"))
            .with_means("Every state ships to it.")
            .with_todo(format!(
                "add `{environment}` to `[workflow.ship]` to hold it to some"
            )));
        return report;
    }
    let mut held: BTreeMap<(&Locale, &State), Vec<Shipped<'a>>> = BTreeMap::new();
    for shipped in translations {
        let workflow = workflows.get(shipped.locale);
        let known = workflow.states.contains(shipped.state);
        let allowed = workflow
            .ship
            .get(environment)
            .is_none_or(|states| states.contains(shipped.state));
        if shipped.state.as_str() != State::MISSING && !(known && allowed) {
            held.entry((shipped.locale, shipped.state))
                .or_default()
                .push(shipped);
        }
    }
    if held.is_empty() {
        add(Finding::ok(format!(
            "every translation is in a state `{environment}` ships"
        )));
    }
    for ((locale, state), translations) in held {
        let workflow = workflows.get(locale);
        let many = counted(translations.len(), locale, state);
        let mut finding = if workflow.states.contains(state) {
            let allowed = workflow
                .ship
                .get(environment)
                .map_or_else(Vec::new, |states| {
                    states.iter().map(|state| format!("`{state}`")).collect()
                });
            Finding::fail(
                format!("{many}, which `{environment}` does not ship"),
                "The build would ship text the workflow has not cleared for it.",
                format!(
                    "move them on to {} in the editor, or add `{state}` to `{environment}` \
                     in `[workflow.ship]`",
                    allowed.join(" or ")
                ),
            )
        } else {
            Finding::fail(
                format!("{many}, which the workflow of `{locale}` does not have"),
                "No rule says whether they may ship.",
                format!("move them to a state of the workflow, or add `{state}` to it"),
            )
        };
        if let Some(location) = translations
            .iter()
            .find_map(|shipped| shipped.location.clone())
        {
            finding = finding.at(location);
        }
        for shipped in translations.iter().take(NAMED) {
            finding = finding.shown("key", shipped.key.as_str());
        }
        if translations.len() > NAMED {
            finding = finding.displayed("more", &(translations.len() - NAMED));
        }
        add(finding);
    }
    report
}

/// "3 translations in `nl` are `machine`", or one.
fn counted(count: usize, locale: &Locale, state: &State) -> String {
    if count == 1 {
        format!("1 translation in `{locale}` is `{state}`")
    } else {
        format!("{count} translations in `{locale}` are `{state}`")
    }
}
