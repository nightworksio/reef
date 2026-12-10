//! Paths, as `[scan] ignore` names them.

/// A glob of paths from the project's root: `*` is any part of a name, `?`
/// one character of one, and `**` any directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Glob {
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece {
    Byte(u8),
    /// One character of a name.
    One,
    /// Any part of a name.
    Star,
    /// Any text, across directories: `**` that is not followed by `/`.
    Deep,
    /// Any directories, or none: `**/`.
    Directories,
}

impl Glob {
    /// The glob written `text`.
    pub(crate) fn new(text: &str) -> Self {
        let mut pieces = Vec::new();
        let mut rest = text.as_bytes();
        while let [first, after @ ..] = rest {
            let (piece, after) = match (first, after) {
                (b'*', [b'*', b'/', after @ ..]) => (Piece::Directories, after),
                (b'*', [b'*', after @ ..]) => (Piece::Deep, after),
                (b'*', after) => (Piece::Star, after),
                (b'?', after) => (Piece::One, after),
                (byte, after) => (Piece::Byte(*byte), after),
            };
            pieces.push(piece);
            rest = after;
        }
        Self { pieces }
    }

    /// Whether `path` is one of the glob's.
    pub(crate) fn matches(&self, path: &str) -> bool {
        walk(&self.pieces, path.as_bytes())
    }

    /// The glob of the directories whose every file this one matches, where
    /// it ends in `/**`, so that a walk need not go into them.
    pub(crate) fn directories(&self) -> Option<Self> {
        match self.pieces.as_slice() {
            [before @ .., Piece::Byte(b'/'), Piece::Deep] => Some(Self {
                pieces: before.to_vec(),
            }),
            _ => None,
        }
    }
}

/// Whether `pieces` match all of `path`.
fn walk(pieces: &[Piece], path: &[u8]) -> bool {
    match pieces {
        [] => path.is_empty(),
        [Piece::Byte(byte), rest @ ..] => {
            matches!(path, [first, tail @ ..] if first == byte && walk(rest, tail))
        }
        [Piece::One, rest @ ..] => {
            matches!(path, [first, tail @ ..] if *first != b'/' && walk(rest, tail))
        }
        [Piece::Star, rest @ ..] => {
            let name = path.iter().position(|byte| *byte == b'/');
            let name = name.unwrap_or(path.len());
            (0..=name).any(|at| path.get(at..).is_some_and(|tail| walk(rest, tail)))
        }
        [Piece::Deep, rest @ ..] => {
            (0..=path.len()).any(|at| path.get(at..).is_some_and(|tail| walk(rest, tail)))
        }
        [Piece::Directories, rest @ ..] => {
            let after = path.iter().enumerate().filter(|(_, byte)| **byte == b'/');
            let mut starts = std::iter::once(0).chain(after.map(|(at, _)| at + 1));
            starts.any(|at| path.get(at..).is_some_and(|tail| walk(rest, tail)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(glob: &str, path: &str) -> bool {
        Glob::new(glob).matches(path)
    }

    #[test]
    fn a_glob_matches_paths_from_the_root() {
        assert!(matches("**/vendor/**", "vendor/a/b.php"));
        assert!(matches("**/vendor/**", "Modules/Tax/vendor/b.php"));
        assert!(!matches("**/vendor/**", "Modules/Tax/vendors/b.php"));
        assert!(!matches("**/vendor/**", "vendor"));
        assert!(matches("**/.*/**", ".claude/x.php"));
        assert!(matches("**/.*/**", "a/.git/x"));
        assert!(!matches("**/.*/**", "a/b.c/x"));
        assert!(matches("**/*.min.js", "public/app.min.js"));
        assert!(matches("**/*.min.js", "app.min.js"));
        assert!(!matches("*.min.js", "public/app.min.js"));
        assert!(matches("lang/??/*.php", "lang/nl/auth.php"));
        assert!(!matches("lang/??/*.php", "lang/nl/x/auth.php"));
        assert!(!matches("lang/?", "lang/"));
        assert!(matches("a**", "a/b/c"));
        assert!(matches("a/b", "a/b"));
        assert!(!matches("a/b", "a/c"));
        assert!(!matches("a/b", "a/bc"));
    }

    #[test]
    fn a_glob_that_ends_in_every_file_names_its_directories() {
        let directories = Glob::new("**/node_modules/**").directories().unwrap();
        assert!(directories.matches("node_modules"));
        assert!(directories.matches("mobile-app/node_modules"));
        assert!(!directories.matches("mobile-app/node_modules/x"));
        assert_eq!(Glob::new("**/*.min.js").directories(), None);
    }
}
