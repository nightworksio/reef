//! What a build may ship.

use lunarlight_doctor::{Finding, Location, Report, Status};
use reef_model::{Key, Locale, State};
use reef_workflow::{ID, Shipped, ship};

use crate::{config, locale};

const RULES: &str = "[workflow.ship]\nproduction = [\"approved\"]\n\
                     staging = [\"machine\", \"reviewed\", \"approved\"]\n\
                     [workflow.locale.de.ship]\nproduction = [\"reviewed\", \"approved\"]\n";

/// Each finding, as its status, place and sentences.
fn found(report: &Report) -> Vec<String> {
    report
        .checks()
        .iter()
        .map(|checked| {
            let finding = checked.finding();
            let place = finding
                .location()
                .map(ToString::to_string)
                .unwrap_or_default();
            let todo = finding.todo().unwrap_or_default();
            format!(
                "{} {} {place} {}; {todo}",
                checked.id(),
                finding.status(),
                finding.what()
            )
        })
        .collect()
}

struct Owned(Locale, Key, State, Option<Location>);

impl Owned {
    fn new(tag: &str, key: &str, state: &str) -> Self {
        Self(locale(tag), Key::new(key), State::new(state), None)
    }

    fn shipped(&self) -> Shipped<'_> {
        Shipped {
            locale: &self.0,
            key: &self.1,
            state: &self.2,
            location: self.3.clone(),
        }
    }
}

fn gate(rules: &str, environment: &str, translations: &[Owned], checks: &Report) -> Report {
    let config = config(rules);
    ship(
        &config.workflow,
        environment,
        translations.iter().map(Owned::shipped),
        checks,
    )
}

#[test]
fn a_build_ships_what_the_environment_allows() {
    let translations = [
        Owned::new("nl", "a", "approved"),
        Owned::new("nl", "b", "missing"),
        Owned::new("de", "a", "reviewed"),
    ];
    let mut checks = Report::new("reef check");
    checks.push(
        "plurals",
        "Plural categories",
        Finding::ok("every plural is there"),
    );
    let report = gate(RULES, "production", &translations, &checks);
    assert_eq!(report.name(), "reef check");
    assert_eq!(
        found(&report),
        [
            "plurals ok  every plural is there; ",
            "ship ok  every translation is in a state `production` ships; ",
        ]
    );
    assert_eq!(report.status(), Status::Ok);
}

#[test]
fn a_state_the_environment_does_not_ship_fails_the_build() {
    let mut first = Owned::new("nl", "b", "machine");
    first.3 = Some(Location::at_line("lang/nl/auth.php", 4));
    let translations = [
        Owned::new("nl", "a", "machine"),
        first,
        Owned::new("de", "a", "machine"),
        Owned::new("nl", "c", "legal"),
    ];
    let report = gate(
        RULES,
        "production",
        &translations,
        &Report::new("reef check"),
    );
    assert_eq!(
        found(&report),
        [
            "ship fail  1 translation in `de` is `machine`, which `production` does not ship; \
             move them on to `reviewed` or `approved` in the editor, or add `machine` to \
             `production` in `[workflow.ship]`",
            "ship fail  1 translation in `nl` is `legal`, which the workflow of `nl` does not have; \
             move them to a state of the workflow, or add `legal` to it",
            "ship fail lang/nl/auth.php:4 2 translations in `nl` are `machine`, which `production` \
             does not ship; move them on to `approved` in the editor, or add `machine` to \
             `production` in `[workflow.ship]`",
        ]
    );
    assert_eq!(report.status(), Status::Fail);
    assert!(report.checks().iter().all(|checked| checked.id() == ID));
    let staging = gate(
        RULES,
        "staging",
        &translations[..3],
        &Report::new("reef check"),
    );
    assert_eq!(staging.status(), Status::Ok);
}

#[test]
fn a_finding_names_the_first_keys_and_counts_the_rest() {
    let machine = |count: usize| {
        let translations: Vec<Owned> = (0..count)
            .map(|index| Owned::new("nl", &format!("k{index:02}"), "machine"))
            .collect();
        gate(
            RULES,
            "production",
            &translations,
            &Report::new("reef check"),
        )
    };
    let shown = |report: &Report| -> Vec<(String, String)> {
        let [checked] = report.checks() else {
            panic!("one finding")
        };
        let evidence = checked.finding().evidence().iter();
        evidence
            .map(|seen| (seen.name().to_owned(), seen.printed()))
            .collect()
    };
    let mut named: Vec<(String, String)> = (0..20)
        .map(|index| ("key".to_owned(), format!("k{index:02}")))
        .collect();
    assert_eq!(shown(&machine(20)), named);
    named.push(("more".to_owned(), "5".to_owned()));
    assert_eq!(shown(&machine(25)), named);
}

#[test]
fn an_environment_without_rules_ships_everything() {
    let translations = [Owned::new("nl", "a", "machine")];
    let report = gate(RULES, "preview", &translations, &Report::new("reef check"));
    assert_eq!(
        found(&report),
        ["ship skip  `preview` has no ship rules; \
          add `preview` to `[workflow.ship]` to hold it to some"]
    );
    // A locale's own rules hold it alone.
    let only_de = "[workflow.locale.de.ship]\nproduction = [\"approved\"]\n";
    let translations = [
        Owned::new("nl", "a", "machine"),
        Owned::new("de", "a", "approved"),
    ];
    let report = gate(
        only_de,
        "production",
        &translations,
        &Report::new("reef check"),
    );
    assert_eq!(report.status(), Status::Ok);
}

#[test]
fn a_failed_check_fails_the_build_whatever_the_states() {
    let mut checks = Report::new("reef check");
    checks.push(
        "placeholders",
        "Placeholders",
        Finding::fail("`:name` is missing", "The user sees a gap.", "add it"),
    );
    let translations = [Owned::new("nl", "a", "approved")];
    let report = gate(RULES, "production", &translations, &checks);
    assert_eq!(report.status(), Status::Fail);
    assert_eq!(report.count(Status::Ok), 1);
}
