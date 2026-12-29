//! What a doctor's report says about a config.

use lunarlight_doctor::{Report, Status};

use crate::LEAST;

/// What is said of the tools a coding assistant is given, by the preset.
const MCP: &str = "ok  `reef mcp` opens search, show, check, add to a coding assistant, over its \
                   input and output; over HTTP it is the container layer's, and to come";

/// Each finding, as its status, place and first sentence.
fn found(text: &str) -> (bool, Vec<String>) {
    let mut report = Report::new("reef doctor");
    let read = reef_config::check("reef.toml", text, &mut report).is_some();
    let lines = report.checks().iter().map(|checked| {
        let finding = checked.finding();
        let place = finding
            .location()
            .map(ToString::to_string)
            .unwrap_or_default();
        format!("{} {place} {}", finding.status(), finding.what())
    });
    (read, lines.collect())
}

#[test]
fn a_config_that_can_be_read_holds() {
    assert_eq!(
        found(LEAST),
        (
            true,
            vec!["ok  reef.toml can be read".to_owned(), MCP.to_owned()]
        )
    );
}

#[test]
fn every_mistake_is_a_failure_where_it_is() {
    let text = format!("{LEAST}[route]\nnl = \"a\"\nde = \"a\"\n");
    let failures = [
        "fail reef.toml:8:1 there is no engine `a`",
        "fail reef.toml:9:1 there is no engine `a`",
    ];
    assert_eq!(found(&text), (false, failures.map(str::to_owned).to_vec()));
}

#[test]
fn what_leaves_nothing_to_do_is_a_warning() {
    let engine =
        |id: &str| format!("[[engine]]\nid = \"{id}\"\nkind = \"deepl\"\nsecret = \"KEY\"\n");
    let text = format!("[project]\nsource = \"en\"\n{}{}", engine("a"), engine("b"));
    let warnings = [
        "warn reef.toml the project has no catalog",
        "warn reef.toml the project has no locale but its source",
        "warn reef.toml no route leads to the engine `b`",
        "ok  reef.toml can be read",
        MCP,
    ];
    assert_eq!(found(&text), (true, warnings.map(str::to_owned).to_vec()));
    let mut report = Report::new("reef doctor");
    reef_config::check("reef.toml", &text, &mut report);
    assert_eq!(report.status(), Status::Warn);
}

#[test]
fn an_engine_whose_translations_have_no_state_is_a_warning() {
    let own = "[[engine]]\nid = \"a\"\nkind = \"deepl\"\nsecret = \"KEY\"\n\
               [[workflow.state]]\nid = \"done\"\n\
               [[workflow.transition]]\nfrom = \"missing\"\nto = \"done\"\n\
               [[workflow.transition]]\nfrom = \"outdated\"\nto = \"done\"\n";
    let stranded = |route: &str, locales: &str| {
        let text = format!("{LEAST}{own}{route}");
        let warning = format!(
            "warn reef.toml the workflow of {locales} has no state for an engine's translation"
        );
        assert_eq!(
            found(&text),
            (
                true,
                vec![
                    warning,
                    "ok  reef.toml can be read".to_owned(),
                    MCP.to_owned()
                ]
            )
        );
    };
    stranded("", "`nl`, `de`");
    stranded("[route]\nnl = \"human\"\n", "`de`");
    let set = format!("{LEAST}{own}[workflow]\nmachine = \"done\"\n");
    assert_eq!(found(&set).1, ["ok  reef.toml can be read", MCP]);
}

#[test]
fn the_tools_an_assistant_is_given_are_named_and_one_that_can_do_nothing_is_a_warning() {
    let said = |more: &str| found(&format!("{LEAST}[mcp]\n{more}")).1;
    let open = |tools: &str| MCP.replace("search, show, check, add", tools);
    assert_eq!(
        said("translate = true\n"),
        [
            "warn reef.toml `translate` is open in `[mcp]`, and the project has no engine",
            "ok  reef.toml can be read",
            &open("search, show, check, add, translate"),
        ]
    );
    let engine = "translate = true\nadd = false\n\
                  [[engine]]\nid = \"a\"\nkind = \"deepl\"\nsecret = \"KEY\"\n";
    assert_eq!(
        said(engine),
        [
            "ok  reef.toml can be read",
            &open("search, show, check, translate")
        ]
    );
    let none = "search = false\nshow = false\ncheck = false\nadd = false\n";
    assert_eq!(said(none), ["ok  reef.toml can be read", &open("nothing")]);
}

#[test]
fn a_way_that_signs_in_whom_is_named_needs_somebody_named() {
    let text = |auth: &str| {
        format!("{LEAST}[editor]\nauth = [{auth}]\n[editor.gitlab]\nclient_id = \"reef-1\"\n")
    };
    let both = text("\"invite\", \"magic-link\", \"gitlab\"");
    let warning = "warn reef.toml `[editor.people]` names nobody who could sign in by \
                   `magic-link`, `gitlab`";
    let expected = [warning, "ok  reef.toml can be read", MCP];
    assert_eq!(found(&both), (true, expected.map(str::to_owned).to_vec()));
    let named = format!("{both}[editor.people.ada]\nemail = \"ada@example.test\"\n");
    assert_eq!(found(&named), (true, found(LEAST).1));
}
