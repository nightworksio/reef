//! The editor's pages, embedded in the binary as it was built.

/// Each file of `crates/reef-editor/dist` by its name, as `build.rs` found
/// them: none in a binary built without the editor, whose pages say how to
/// build it in.
pub(crate) const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/editor.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    /// Which parts of an editor `files` have.
    fn parts(files: &[(&str, &[u8])]) -> [bool; 6] {
        [
            ("index", ".html"),
            ("start-", ".js"),
            ("editor-", ".js"),
            ("editor-", ".css"),
            ("editor-", ".wasm"),
            ("mark-", ".svg"),
        ]
        .map(|(start, end)| {
            let mut names = files.iter().map(|(name, _)| name);
            names.any(|name| name.starts_with(start) && name.ends_with(end))
        })
    }

    #[test]
    fn what_is_embedded_is_a_whole_editor_or_nothing() {
        assert_eq!(parts(FILES), [!FILES.is_empty(); 6]);
        // As this binary may be built with none, one that has a part.
        let part: [(&str, &[u8]); 1] = [("editor-1.css", b"")];
        assert_eq!(parts(&part), [false, false, false, true, false, false]);
    }
}
