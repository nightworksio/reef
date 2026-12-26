//! The editor's pages, embedded in the binary as it was built.

use reef_server::Pages;

/// Each file of `crates/reef-editor/dist` by its name, as `build.rs` found
/// them: none in a binary built without the editor.
const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/editor.rs"));

/// The pages the binary has: the editor, or the one that says how to build
/// it in.
pub(crate) fn pages() -> Pages {
    Pages::new(FILES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_embedded_is_a_whole_editor_or_nothing() {
        let has = |start: &str, end: &str| {
            let mut names = FILES.iter().map(|(name, _)| name);
            names.any(|name| name.starts_with(start) && name.ends_with(end))
        };
        let parts = [
            has("index", ".html"),
            has("start-", ".js"),
            has("editor-", ".js"),
            has("editor-", ".css"),
            has("editor-", ".wasm"),
            has("mark-", ".svg"),
        ];
        assert_eq!(parts, [!FILES.is_empty(); 6]);
        assert!(format!("{:?}", pages()).starts_with("Pages"));
    }
}
