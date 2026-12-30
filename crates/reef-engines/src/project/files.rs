//! Which files are a project's, wherever they are listed.

/// Directories that hold what a project is built from or into, and never a
/// catalog of its own: they are not walked.
const PASSED: &[&str] = &["node_modules", "target"];

/// Whether the files of a directory called `name` are a project's: not where it
/// starts with a dot, as `.git` and Reef's own do, and not where a tool fills it.
#[must_use]
pub fn is_walked(name: &str) -> bool {
    !name.starts_with('.') && !PASSED.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::is_walked;

    #[test]
    fn a_directory_of_a_tool_s_is_none_of_the_project_s() {
        for name in [".git", ".reef", "node_modules", "target"] {
            assert!(!is_walked(name), "{name}");
        }
        for name in ["lang", "targets", "a.b"] {
            assert!(is_walked(name), "{name}");
        }
    }
}
