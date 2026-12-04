//! The rules over the sources.
//!
//! Every `src/` of the workspace is read as tokens, the way the compiler's
//! lexer reads it, so a comment or a string that mentions `unwrap(` is not
//! mistaken for a call. [`scan`] judges one file and [`findings`] the whole
//! workspace. Four rules are held here:
//!
//! - no lint is suppressed: no `#[allow]`, and no `#[expect]`, which is the
//!   same suppression under a newer name;
//! - no `unwrap(`, `expect(`, `panic!` or `todo!` outside `#[cfg(test)]`;
//! - no `unsafe`;
//! - no type that derives `Debug` or `Serialize` over a field named like a
//!   credential, unless the field is held in a `Secret` or a `SecretText`.
//!
//! What each rule cannot see is written on the function that holds it.

use std::fmt;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};

use crate::workspace::{Package, ReadError, Workspace, entries, inherits_lints};

/// Which rule a finding breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// A lint suppressed with `#[allow]` or `#[expect]`.
    Suppressed,
    /// `unwrap(`, `expect(`, `panic!` or `todo!` outside `#[cfg(test)]`.
    Stops,
    /// `unsafe`, or a crate that does not forbid it.
    Unsafe,
    /// A derive that would print or serialise a credential.
    Leak,
    /// A file the rules could not read as Rust.
    Unreadable,
}

/// One place a source breaks a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The file, as written from the workspace's root.
    pub file: String,
    /// The line, counted from one.
    pub line: usize,
    /// The rule it breaks.
    pub rule: Rule,
    /// What is there, and what to do instead.
    pub what: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.what)
    }
}

/// What one file holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scan {
    /// Every place the file breaks a rule.
    pub findings: Vec<Finding>,
    /// The modules the file declares as `#[cfg(test)] mod name;`, whose own
    /// files are test code.
    pub test_modules: Vec<String>,
    /// Whether the file opens with `#![cfg(test)]`, so all of it is test
    /// code.
    pub wholly_test: bool,
}

/// The words that name a credential. A field with one of them in its name
/// may hold one.
const CREDENTIAL_WORDS: &[&str] = &[
    "apikey",
    "authorization",
    "bearer",
    "cookie",
    "cookies",
    "credential",
    "credentials",
    "passphrase",
    "passwd",
    "password",
    "secret",
    "secrets",
    "token",
    "tokens",
];

/// The words that name a credential only when `key` follows them. `key` on
/// its own is not listed: a map has keys, and so does a redaction rule.
const KEY_WORDS: &[&str] = &["access", "api", "private", "secret", "signing"];

/// The types whose `Debug` and `Display` redact, and that serialise only
/// through `expose`.
const SECRET_TYPES: &[&str] = &["Secret", "SecretText"];

/// The keywords an item starts with. `#[cfg(test)]` marks test code only on
/// an item: on an expression or a match arm it does not say where the test
/// code ends, so what follows it is judged as shipped code.
const ITEM_KEYWORDS: &[&str] = &[
    "async",
    "const",
    "enum",
    "extern",
    "fn",
    "impl",
    "macro_rules",
    "mod",
    "static",
    "struct",
    "trait",
    "type",
    "union",
    "unsafe",
    "use",
];

/// Judges one file's text.
///
/// `file` is only the name findings carry.
///
/// Test code is what follows `#[cfg(test)]`, spelled exactly so, on an item:
/// up to the end of the item's body, or the whole rest of the file after
/// `#![cfg(test)]`. `cfg(any(test, …))` is not test code, because it is
/// also built without `test`. Three things are not seen:
///
/// - a module file reached through `#[path]`, or declared `#[cfg(test)]`
///   inside an inline module, is judged as shipped code;
/// - `unwrap` and `expect` are refused as calls whatever they are called
///   on, so a type here cannot have a method of its own by either name;
/// - a credential held in a tuple field, or in a field whose name is none
///   of the listed words, is not recognised.
#[must_use]
pub fn scan(file: &str, text: &str) -> Scan {
    let mut scanner = Scanner {
        file,
        scan: Scan::default(),
    };
    match text.parse::<TokenStream>() {
        Ok(stream) => scanner.level(&trees(stream), false, true),
        Err(error) => scanner.find(
            1,
            Rule::Unreadable,
            format!("cannot be read as Rust ({error}), so no rule can be held over it"),
        ),
    }
    scanner.scan
}

/// Whether a crate root carries `#![forbid(unsafe_code)]`.
#[must_use]
pub fn forbids_unsafe(text: &str) -> bool {
    let Ok(stream) = text.parse::<TokenStream>() else {
        return false;
    };
    let tokens = trees(stream);
    (0..tokens.len())
        .filter_map(|at| Attribute::at(&tokens, at))
        .any(|attribute| {
            attribute.inner
                && is_ident(attribute.body.first(), "forbid")
                && group(attribute.body.get(1), Delimiter::Parenthesis).is_some_and(|lints| {
                    lints.iter().any(|lint| is_ident(Some(lint), "unsafe_code"))
                })
        })
}

/// Every place the workspace's sources break a rule.
///
/// Each package's `src/` is read, with its manifest, which must take the
/// workspace's lints, and its crate roots, which must forbid `unsafe`.
///
/// # Errors
///
/// When a manifest, a source file or a directory cannot be read.
pub fn findings(workspace: &Workspace) -> Result<Vec<Finding>, ReadError> {
    let mut found = Vec::new();
    for package in &workspace.packages {
        found.extend(forbidding(workspace, package)?);
        let mut paths = Vec::new();
        collect(&package.directory.join("src"), &mut paths)?;
        paths.sort();
        let mut files = Vec::new();
        for path in paths {
            let text = read(&path)?;
            files.push((path, text));
        }
        found.extend(judge(&files, &|path| workspace.label(path)));
    }
    Ok(found)
}

/// Whether a crate is under the workspace's lints and forbids `unsafe` at
/// each of its roots.
fn forbidding(workspace: &Workspace, package: &Package) -> Result<Vec<Finding>, ReadError> {
    let mut found = Vec::new();
    let manifest = package.directory.join("Cargo.toml");
    if !inherits_lints(&read(&manifest)?) {
        found.push(Finding {
            file: workspace.label(&manifest),
            line: 1,
            rule: Rule::Unsafe,
            what: "does not take the workspace's lints; add `[lints]` with `workspace = true`"
                .to_owned(),
        });
    }
    for root in &package.roots {
        if !forbids_unsafe(&read(root)?) {
            found.push(Finding {
                file: workspace.label(root),
                line: 1,
                rule: Rule::Unsafe,
                what: "is a crate root without `#![forbid(unsafe_code)]`".to_owned(),
            });
        }
    }
    Ok(found)
}

/// Judges the files of one `src/`, given as paths and texts.
///
/// A file is test code when a file beside it declares it as
/// `#[cfg(test)] mod name;`, or when it opens with `#![cfg(test)]`, and so
/// is every file in the directory of its child modules. The ways library
/// code may not stop the process are allowed in test code. Every other rule
/// holds there too.
///
/// `label` names a file in a finding. It is taken as `&dyn Fn` and not as a
/// generic, so the function is compiled once: the coverage floor counts a
/// generic function by its best-covered instance alone.
#[must_use]
pub fn judge(files: &[(PathBuf, String)], label: &dyn Fn(&Path) -> String) -> Vec<Finding> {
    let mut test_files = Vec::new();
    let mut test_directories = Vec::new();
    let mut found = Vec::new();
    for (path, text) in files {
        let scan = scan(&label(path), text);
        let children = module_directory(path);
        if scan.wholly_test {
            test_files.push(path.clone());
            test_directories.push(children.clone());
        }
        for name in &scan.test_modules {
            test_files.push(children.join(format!("{name}.rs")));
            test_directories.push(children.join(name));
        }
        found.extend(scan.findings.into_iter().map(|finding| (path, finding)));
    }
    found
        .into_iter()
        .filter(|(path, finding)| {
            let test = test_files.contains(path)
                || test_directories
                    .iter()
                    .any(|directory| path.starts_with(directory));
            !(test && finding.rule == Rule::Stops)
        })
        .map(|(_, finding)| finding)
        .collect()
}

/// The directory the modules a file declares are looked for in.
fn module_directory(file: &Path) -> PathBuf {
    let parent = file.parent().unwrap_or(Path::new(""));
    match file.file_stem().and_then(|stem| stem.to_str()) {
        Some("lib" | "main" | "mod") | None => parent.to_path_buf(),
        Some(stem) => parent.join(stem),
    }
}

fn read(path: &Path) -> Result<String, ReadError> {
    std::fs::read_to_string(path).map_err(|source| ReadError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Every `.rs` file under `directory`, which may not exist.
fn collect(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), ReadError> {
    if !directory.is_dir() {
        return Ok(());
    }
    for path in entries(directory)? {
        if path.is_dir() {
            collect(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

struct Scanner<'a> {
    file: &'a str,
    scan: Scan,
}

impl Scanner<'_> {
    fn find(&mut self, line: usize, rule: Rule, what: String) {
        self.scan.findings.push(Finding {
            file: self.file.to_owned(),
            line,
            rule,
            what,
        });
    }

    /// Reads one nesting level of tokens. `top` is the file's own level,
    /// where a declared test module names a file beside this one.
    fn level(&mut self, tokens: &[TokenTree], in_test: bool, top: bool) {
        let mut at = 0;
        while let Some(tree) = tokens.get(at) {
            if let Some(attribute) = Attribute::at(tokens, at) {
                at = self.attribute(tokens, &attribute, top);
                continue;
            }
            match tree {
                TokenTree::Group(inner) => self.level(&trees(inner.stream()), in_test, false),
                TokenTree::Ident(ident) => {
                    self.ident(tokens, at, &ident.to_string(), line(tree), in_test);
                }
                TokenTree::Punct(_) | TokenTree::Literal(_) => {}
            }
            at += 1;
        }
    }

    /// Judges an attribute, and answers where reading goes on.
    fn attribute(&mut self, tokens: &[TokenTree], attribute: &Attribute, top: bool) -> usize {
        if suppresses(&attribute.body) {
            self.find(
                attribute.line,
                Rule::Suppressed,
                "a lint is suppressed here; change the code, or change the rule for everyone"
                    .to_owned(),
            );
        }
        if is_cfg_test(&attribute.body) {
            if attribute.inner {
                self.scan.wholly_test |= top;
                self.level(tokens.get(attribute.next..).unwrap_or_default(), true, top);
                return tokens.len();
            }
            if let Some(end) = item_end(tokens, attribute.next) {
                let item = tokens.get(attribute.next..end).unwrap_or_default();
                if top && let Some(name) = declared_module(item) {
                    self.scan.test_modules.push(name);
                }
                self.level(item, true, false);
                return end;
            }
        }
        let derives = derived(&attribute.body);
        if derives
            .iter()
            .any(|name| name == "Debug" || name == "Serialize")
        {
            self.leaks(tokens, attribute.next);
        }
        attribute.next
    }

    fn ident(&mut self, tokens: &[TokenTree], at: usize, name: &str, line: usize, in_test: bool) {
        let previous = at.checked_sub(1).and_then(|before| tokens.get(before));
        let next = tokens.get(at + 1);
        match name {
            "unwrap" | "expect" => {
                let called = group(next, Delimiter::Parenthesis).is_some();
                if called && !in_test && !is_ident(previous, "fn") {
                    self.find(
                        line,
                        Rule::Stops,
                        format!("`{name}(` outside #[cfg(test)]; answer an error value instead"),
                    );
                }
            }
            "panic" | "todo" => {
                let invoked =
                    is_punct(next, '!') && matches!(tokens.get(at + 2), Some(TokenTree::Group(_)));
                if invoked && !in_test {
                    self.find(
                        line,
                        Rule::Stops,
                        format!("`{name}!` outside #[cfg(test)]; answer an error value instead"),
                    );
                }
            }
            "unsafe" => self.find(
                line,
                Rule::Unsafe,
                "`unsafe`, which no crate may hold".to_owned(),
            ),
            _ => {}
        }
    }

    /// Judges the fields of the struct, enum or union that starts at `from`
    /// and derives `Debug` or `Serialize`.
    fn leaks(&mut self, tokens: &[TokenTree], from: usize) {
        let start = after_prelude(tokens, from);
        let keyword = tokens.get(start);
        let body = tokens
            .get(start..)
            .unwrap_or_default()
            .iter()
            .take_while(|tree| !is_punct(Some(tree), ';'))
            .find_map(|tree| group(Some(tree), Delimiter::Brace));
        let Some(body) = body else {
            return;
        };
        if is_ident(keyword, "enum") {
            for variant in body
                .iter()
                .filter_map(|tree| group(Some(tree), Delimiter::Brace))
            {
                self.fields(&variant);
            }
        } else if is_ident(keyword, "struct") || is_ident(keyword, "union") {
            self.fields(&body);
        }
    }

    fn fields(&mut self, tokens: &[TokenTree]) {
        let mut at = 0;
        while let Some(tree) = tokens.get(at) {
            let named = matches!(tree, TokenTree::Ident(_)) && lone_colon(tokens.get(at + 1));
            if !named {
                at += 1;
                continue;
            }
            let end = type_end(tokens, at + 2);
            let field = tree.to_string();
            let kept = tokens.get(at + 2..end).unwrap_or_default();
            if credential(&field) && !holds_secret(kept) {
                self.find(
                    line(tree),
                    Rule::Leak,
                    format!(
                        "`{field}` may hold a credential and its type derives Debug or Serialize; hold it in a Secret or a SecretText"
                    ),
                );
            }
            at = end;
        }
    }
}

/// An attribute: `#[…]` or `#![…]`.
struct Attribute {
    /// Whether it is written `#![…]`, and so applies to what encloses it.
    inner: bool,
    /// What is between the brackets.
    body: Vec<TokenTree>,
    /// The index of the token after it.
    next: usize,
    /// The line its `#` is on.
    line: usize,
}

impl Attribute {
    fn at(tokens: &[TokenTree], at: usize) -> Option<Self> {
        let hash = tokens.get(at)?;
        if !is_punct(Some(hash), '#') {
            return None;
        }
        let inner = is_punct(tokens.get(at + 1), '!');
        let bracket = at + 1 + usize::from(inner);
        let body = group(tokens.get(bracket), Delimiter::Bracket)?;
        Some(Self {
            inner,
            body,
            next: bracket + 1,
            line: line(hash),
        })
    }
}

fn trees(stream: TokenStream) -> Vec<TokenTree> {
    stream.into_iter().collect()
}

fn line(tree: &TokenTree) -> usize {
    tree.span().start().line
}

fn is_ident(tree: Option<&TokenTree>, name: &str) -> bool {
    matches!(tree, Some(TokenTree::Ident(ident)) if ident == name)
}

fn is_punct(tree: Option<&TokenTree>, character: char) -> bool {
    matches!(tree, Some(TokenTree::Punct(punct)) if punct.as_char() == character)
}

/// A `:` that is not half of a `::`.
fn lone_colon(tree: Option<&TokenTree>) -> bool {
    matches!(tree, Some(TokenTree::Punct(punct)) if punct.as_char() == ':' && punct.spacing() == Spacing::Alone)
}

/// The tokens inside `tree`, when it is a group of the given delimiter.
fn group(tree: Option<&TokenTree>, delimiter: Delimiter) -> Option<Vec<TokenTree>> {
    match tree {
        Some(TokenTree::Group(inner)) if inner.delimiter() == delimiter => {
            Some(trees(inner.stream()))
        }
        _ => None,
    }
}

/// Whether an attribute's body suppresses a lint: `allow(…)`, `expect(…)`,
/// or a `cfg_attr` that applies either.
fn suppresses(body: &[TokenTree]) -> bool {
    let first = body.first();
    if is_ident(first, "allow") || is_ident(first, "expect") {
        return true;
    }
    is_ident(first, "cfg_attr")
        && group(body.get(1), Delimiter::Parenthesis).is_some_and(|inner| {
            inner
                .split(|tree| is_punct(Some(tree), ','))
                .skip(1)
                .any(suppresses)
        })
}

/// Whether an attribute's body is `cfg(test)`, exactly.
fn is_cfg_test(body: &[TokenTree]) -> bool {
    body.len() == 2
        && is_ident(body.first(), "cfg")
        && group(body.get(1), Delimiter::Parenthesis)
            .is_some_and(|inner| inner.len() == 1 && is_ident(inner.first(), "test"))
}

/// The names an attribute derives, wherever in it `derive(…)` is written.
fn derived(body: &[TokenTree]) -> Vec<String> {
    let mut names = Vec::new();
    for (at, tree) in body.iter().enumerate() {
        let Some(inner) = group(Some(tree), Delimiter::Parenthesis) else {
            continue;
        };
        if is_ident(
            at.checked_sub(1).and_then(|before| body.get(before)),
            "derive",
        ) {
            names.extend(
                inner
                    .iter()
                    .filter(|tree| matches!(tree, TokenTree::Ident(_)))
                    .map(ToString::to_string),
            );
        } else {
            names.extend(derived(&inner));
        }
    }
    names
}

/// The index after an item's further attributes and its visibility.
fn after_prelude(tokens: &[TokenTree], from: usize) -> usize {
    let mut at = from;
    while let Some(attribute) = Attribute::at(tokens, at) {
        at = attribute.next;
    }
    if is_ident(tokens.get(at), "pub") {
        at += 1;
        if group(tokens.get(at), Delimiter::Parenthesis).is_some() {
            at += 1;
        }
    }
    at
}

/// The index after the item that starts at `from`: after its body, or after
/// the `;` that ends it. `None` when what starts there is not an item.
fn item_end(tokens: &[TokenTree], from: usize) -> Option<usize> {
    let start = after_prelude(tokens, from);
    let keyword = tokens.get(start)?;
    if !ITEM_KEYWORDS
        .iter()
        .any(|word| is_ident(Some(keyword), word))
    {
        return None;
    }
    let rest = tokens.get(start..).unwrap_or_default();
    let length = rest
        .iter()
        .position(|tree| is_punct(Some(tree), ';') || group(Some(tree), Delimiter::Brace).is_some())
        .map_or(rest.len(), |last| last + 1);
    Some(start + length)
}

/// The name of the module an item declares without a body: `mod name;`.
fn declared_module(item: &[TokenTree]) -> Option<String> {
    let start = after_prelude(item, 0);
    let declared = is_ident(item.get(start), "mod") && is_punct(item.get(start + 2), ';');
    match item.get(start + 1) {
        Some(TokenTree::Ident(name)) if declared => Some(name.to_string()),
        _ => None,
    }
}

/// The index of the comma that ends the type starting at `from`, or the end
/// of the tokens. A comma between `<` and `>` belongs to the type.
fn type_end(tokens: &[TokenTree], from: usize) -> usize {
    let mut depth = 0_usize;
    for (at, tree) in tokens.iter().enumerate().skip(from) {
        let arrow = at
            .checked_sub(1)
            .and_then(|before| tokens.get(before))
            .is_some_and(|before| is_punct(Some(before), '-'));
        if is_punct(Some(tree), '<') {
            depth += 1;
        } else if is_punct(Some(tree), '>') && !arrow {
            depth = depth.saturating_sub(1);
        } else if is_punct(Some(tree), ',') && depth == 0 {
            return at;
        }
    }
    tokens.len().max(from)
}

/// Whether a field's name says it may hold a credential.
fn credential(field: &str) -> bool {
    let name = field.trim_start_matches("r#").to_lowercase();
    let words: Vec<&str> = name.split('_').filter(|word| !word.is_empty()).collect();
    let named = words.iter().any(|word| CREDENTIAL_WORDS.contains(word));
    let keyed = words
        .windows(2)
        .any(|pair| matches!(pair, [first, "key" | "keys"] if KEY_WORDS.contains(first)));
    named || keyed
}

/// Whether a type is, or wraps, one of the redacting types.
fn holds_secret(kept: &[TokenTree]) -> bool {
    kept.iter().any(|tree| match tree {
        TokenTree::Ident(ident) => SECRET_TYPES.iter().any(|name| ident == name),
        TokenTree::Group(inner) => holds_secret(&trees(inner.stream())),
        TokenTree::Punct(_) | TokenTree::Literal(_) => false,
    })
}

#[cfg(test)]
mod tests;
