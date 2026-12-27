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
        ("remove = true", "unknown variant `remove`"),
        ("add = \"yes\"", "invalid type: string \"yes\""),
    ] {
        let text = format!("{LEAST}[mcp]\n{written}\n");
        let errors = reef_config::read("reef.toml", &text).unwrap_err();
        assert_eq!(errors.mistakes[0].what, what);
        assert_eq!(errors.mistakes[0].line, 8);
    }
}
