//! `[mcp]`: what a coding assistant may do, and its presets.

use reef_config::McpTool;

use crate::{LEAST, config};

fn open(more: &str) -> Vec<&'static str> {
    let config = config(&format!("{LEAST}{more}"));
    config.mcp.open().map(McpTool::name).collect()
}

#[test]
fn an_assistant_reads_and_adds_and_translates_only_where_the_project_says() {
    let preset = ["search", "show", "check", "add"];
    assert_eq!(open(""), preset);
    assert_eq!(open("[mcp]\n"), preset);
    assert_eq!(
        open("[mcp]\ntranslate = true\n"),
        ["search", "show", "check", "add", "translate"]
    );
    assert_eq!(
        open("[mcp]\nadd = false\nsearch = true\n"),
        ["search", "show", "check"]
    );
}

#[test]
fn a_text_is_added_over_http_unless_the_store_alone_is_the_truth() {
    let served = |truth: &str| {
        let truth = format!("truth = \"{truth}\"\nlayer = \"container\"\nlocales");
        let config = config(&LEAST.replacen("locales", &truth, 1));
        let served = config.served_tools().map(McpTool::name);
        served.collect::<Vec<_>>()
    };
    let every = ["search", "show", "check", "add"];
    assert_eq!(served("files"), every);
    assert_eq!(served("hybrid"), every);
    assert_eq!(served("store"), ["search", "show", "check"]);
}

#[test]
fn a_tool_is_known_by_the_name_reef_toml_writes() {
    for tool in McpTool::ALL {
        assert_eq!(McpTool::named(tool.name()), Some(tool));
        let shut = format!("[mcp]\n{} = false\n", tool.name());
        assert!(!open(&shut).contains(&tool.name()), "{shut}");
    }
    assert_eq!(McpTool::named("remove"), None);
}

#[test]
fn what_is_no_tool_and_what_is_neither_open_nor_closed_are_mistakes() {
    for (written, what) in [
        ("remove = true", "unknown field `remove`"),
        ("add = \"yes\"", "invalid type: string \"yes\""),
    ] {
        let text = format!("{LEAST}[mcp]\n{written}\n");
        let errors = reef_config::read("reef.toml", &text).unwrap_err();
        assert_eq!(errors.mistakes[0].what, what);
        assert_eq!(errors.mistakes[0].line, 8);
    }
}

#[test]
fn how_alike_two_texts_are_is_the_project_s_to_say_in_percent() {
    let similar = |more: &str| config(&format!("{LEAST}{more}")).mcp.similar;
    assert_eq!(similar(""), 90);
    assert_eq!(similar("[mcp]\nadd = true\n"), 90);
    for percent in [1, 75, 100] {
        assert_eq!(similar(&format!("[mcp]\nsimilar = {percent}\n")), percent);
    }
    for wrong in [0, 101] {
        let text = format!("{LEAST}[mcp]\nsimilar = {wrong}\n");
        let errors = reef_config::read("reef.toml", &text).unwrap_err();
        let mistake = &errors.mistakes[0];
        assert_eq!(
            mistake.what,
            format!("`{wrong}` is no percentage of 1 to 100")
        );
        assert_eq!(
            mistake.fix,
            "write how alike two texts are, as `similar = 90`; `100` stops a text that is the same"
        );
        assert_eq!(mistake.line, 8);
    }
}
