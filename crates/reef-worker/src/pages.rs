//! The editor's pages, embedded in the module as it was built.

/// Each file of `crates/reef-editor/dist` by its name, as `reef-cli`'s
/// `build.rs` found them: none in a module built without the editor, whose
/// pages say how to build it in.
pub(crate) const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/editor.rs"));
