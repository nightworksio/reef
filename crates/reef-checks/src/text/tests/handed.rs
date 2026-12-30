//! Placeholders of a message whose values a helper of the app passes.

use super::*;

#[test]
fn a_name_a_helper_may_pass_shorter_is_no_failure() {
    let checks = checks("");
    let message = Message::new(Syntax::Plain, "Took :nm by :name, :hoursh ago");
    let of = |handed: bool, text: &str, checks: &Checks| {
        let original = Original {
            handed,
            ..Original::of(&message, FormatId::LaravelPhp, &locale("nl"), None)
        };
        let problems = validate_written(&original, &[Said::new("", text)], checks);
        let problems = problems.into_iter();
        let said = problems.map(|problem| (problem.severity, problem.what));
        said.collect::<Vec<(Severity, String)>>()
    };
    let right = "Dat duurde bij elkaar :nmin door :name, :hoursu geleden";
    let known = of(false, right, &checks);
    assert_eq!(known.len(), 4, "{known:?}");
    assert!(
        known
            .iter()
            .all(|(severity, _)| *severity == Severity::Error)
    );
    let handed = of(true, right, &checks);
    assert_eq!(handed.len(), 4, "{handed:?}");
    for (severity, what) in &handed {
        assert_eq!(*severity, Severity::Warn);
        assert!(
            what.contains("unless the value has a shorter name"),
            "{what}"
        );
    }
    assert!(
        handed[0].1.starts_with("`:nm` is missing, unless "),
        "{handed:?}"
    );
    // One that is lost, and one that starts like none, is wrong in any case.
    let lost = of(true, "Duurde :nmin, :hoursu geleden van :wie", &checks);
    let failed = lost
        .iter()
        .filter(|(severity, _)| *severity == Severity::Error);
    let failed: Vec<&str> = failed.map(|(_, what)| what.as_str()).collect();
    assert_eq!(
        failed,
        [
            "`:name` is missing",
            "`:wie` is no placeholder of the message"
        ]
    );
    assert_eq!(
        of(true, "Duurde :nm door :name, :hoursh geleden", &checks),
        []
    );
    // It is no more serious than the project has it.
    let off = self::checks("[checks]\nplaceholders = \"off\"\n");
    assert_eq!(of(true, right, &off), []);
}
