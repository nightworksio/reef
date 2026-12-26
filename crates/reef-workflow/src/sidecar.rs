//! The state sidecar: Reef's record of where each translation of one catalog
//! in one locale stands, as a file beside the catalogs.
//!
//! A sidecar is a line for each key, a JSON object, with a blank line between
//! two and the keys in order:
//!
//! ```text
//! {"key":"auth.failed","state":"reviewed","fingerprint":"87f093923b17e8e746d700bd09ec1f68","by":"person:ana","at":"2026-12-06T10:00:00Z"}
//!
//! {"key":"auth.password","state":"machine","fingerprint":"0c6f8b4a33b5c2d7e1f09a8b7c6d5e4f","by":"engine:deepl","at":"2026-12-06T09:00:00Z"}
//! ```
//!
//! Each choice is for git:
//!
//! - **A line is a whole record.** A diff shows one line for each translation
//!   that moved, and a merge that keeps lines from both sides keeps whole
//!   records, never half of one.
//! - **A blank line between two.** Git takes changes to lines that touch as
//!   one change, and two branches that moved neighbouring keys would conflict.
//!   With a line between them they merge.
//! - **In order of key.** The same records are the same bytes, and a new key
//!   has one place to go.
//!
//! With `merge=union` in `.gitattributes` ([`GITATTRIBUTES`]), git never
//! stops on a sidecar: where two branches moved the same key, the file keeps
//! both lines, and Reef reads the key as a conflict ([`Kept::twice`]). Without
//! it, git leaves its markers in the file, and Reef refuses the file until
//! the merge is resolved.
//!
//! What a line holds is the key and its [`Standing`], and nothing else: the
//! person who moved it, and who wrote it where that is someone else, by the
//! id the editor's sign-in knows them by, never a token or an address.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::string::FromUtf8Error;

use jiff::Timestamp;
use lunarlight_shown::Shown;
use reef_model::{Fingerprint, Key, State};
use serde::Deserialize;
use serde_json::Value;

use crate::{By, Change, Kept, Standing};

/// What a project's `.gitattributes` may say about its sidecars, for a
/// sidecar directory `dir`: git keeps the lines of both branches, and Reef
/// tells of a key two branches moved apart.
#[must_use]
pub fn gitattributes(dir: &str) -> String {
    format!(
        "# Reef's state sidecars hold a line for each key. A merge keeps the lines of\n\
         # both branches, and Reef reports a key both moved as a conflict.\n\
         {} merge=union\n",
        pattern(dir)
    )
}

/// The pattern of `.gitattributes` for every file in `dir`: what git reads as
/// a wildcard escaped, and the whole in quotes where a space would end it.
fn pattern(dir: &str) -> String {
    let parts = dir.split('/').filter(|part| !matches!(*part, "" | "."));
    let mut pattern = String::new();
    for character in parts.flat_map(|part| part.chars().chain(['/'])) {
        if matches!(character, '*' | '?' | '[') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push_str("**");
    // A line that starts with `#` is a comment, and one with `!` is refused.
    if pattern.starts_with(['#', '!']) {
        pattern.insert(0, '\\');
    }
    if pattern.contains([' ', '\t', '"']) {
        let quoted = pattern.replace('\\', "\\\\").replace('"', "\\\"");
        return format!("\"{quoted}\"");
    }
    pattern
}

/// The suggestion of [`gitattributes`] for the default directory.
pub const GITATTRIBUTES: &str = "# Reef's state sidecars hold a line for each key. A merge keeps the lines of\n\
     # both branches, and Reef reports a key both moved as a conflict.\n\
     .reef/state/** merge=union\n";

/// A sidecar as it was read, every byte of it kept.
#[derive(Debug, Clone)]
pub struct Sidecar<'t> {
    pieces: Vec<Piece<'t>>,
    /// The line ending of its first line, which new lines are written with.
    newline: &'static str,
}

/// A line of a sidecar, with its ending.
#[derive(Debug, Clone)]
enum Piece<'t> {
    /// A line with nothing on it.
    Gap(&'t str),
    /// The record of one key, and the ending of its line.
    Record {
        key: Key,
        standing: Standing,
        whole: &'t str,
        end: &'t str,
    },
}

impl<'t> Sidecar<'t> {
    /// The sidecar `text` is.
    ///
    /// # Errors
    ///
    /// The first line that is not a record, with what is wrong with it.
    pub fn parse(text: &'t str) -> Result<Self, SidecarError> {
        let mut pieces = Vec::new();
        let mut newline = "\n";
        for (index, whole) in text.split_inclusive('\n').enumerate() {
            let (line, end) = ending(whole);
            if index == 0 && end == "\r\n" {
                newline = "\r\n";
            }
            if line.trim().is_empty() {
                pieces.push(Piece::Gap(whole));
                continue;
            }
            let (key, standing) = record(line).map_err(|(what, fix)| SidecarError {
                line: index + 1,
                what,
                fix,
            })?;
            pieces.push(Piece::Record {
                key,
                standing,
                whole,
                end,
            });
        }
        Ok(Self { pieces, newline })
    }

    /// Where each key stands, by what the sidecar says.
    #[must_use]
    pub fn kept(&self) -> Kept {
        let mut all: BTreeMap<&Key, Vec<&Standing>> = BTreeMap::new();
        for piece in &self.pieces {
            if let Piece::Record { key, standing, .. } = piece {
                let standings = all.entry(key).or_default();
                if !standings.contains(&standing) {
                    standings.push(standing);
                }
            }
        }
        let mut kept = Kept::default();
        for (key, standings) in all {
            if let [one] = standings[..] {
                kept.standings.insert(key.clone(), one.clone());
            } else {
                let standings = standings.into_iter().cloned().collect();
                kept.twice.insert(key.clone(), standings);
            }
        }
        kept
    }

    /// The sidecar's text with `changes` made, in turn, and every other byte
    /// as it was.
    ///
    /// A changed record is written on its own line, and a key that is there
    /// more than once is written once, where it first was. A removed record
    /// goes with a blank line beside it. A new one goes before the first key
    /// after it, with a blank line after it. A change that leaves a key where
    /// it stands changes nothing.
    ///
    /// Whether each change knew what it changed is the caller's question
    /// ([`Kept::stale`]).
    #[must_use]
    pub fn write(&self, changes: &[Change]) -> String {
        let kept = self.kept();
        let mut wanted: BTreeMap<&Key, Option<&Standing>> = BTreeMap::new();
        for change in changes {
            wanted.insert(&change.key, change.now.as_ref());
        }
        wanted.retain(|key, now| kept.twice.contains_key(*key) || *now != kept.standings.get(*key));
        let mut written: BTreeSet<&Key> = BTreeSet::new();
        // What is written for each piece, none for one that goes, and the
        // records that go, which take a blank line along. A second line of a
        // key goes alone: git put it right under the first.
        let mut outs: Vec<Option<Cow<'t, str>>> = Vec::with_capacity(self.pieces.len());
        let mut gone = Vec::new();
        for (index, piece) in self.pieces.iter().enumerate() {
            outs.push(match piece {
                Piece::Gap(whole) => Some(Cow::Borrowed(*whole)),
                Piece::Record {
                    key, whole, end, ..
                } => match wanted.get(key) {
                    None => Some(Cow::Borrowed(*whole)),
                    Some(_) if !written.insert(key) => None,
                    Some(None) => {
                        gone.push(index);
                        None
                    }
                    Some(Some(now)) => Some(Cow::Owned(encode(key, now) + end)),
                },
            });
        }
        let outs = self.without_gaps(outs, &gone);
        let mut new = wanted
            .iter()
            .filter(|(key, _)| !written.contains(*key))
            .filter_map(|(key, now)| now.map(|now| (*key, encode(key, now))))
            .peekable();
        let mut text = String::new();
        let mut after_record = false;
        for (piece, out) in outs {
            if let Piece::Record { key, .. } = piece {
                while let Some((_, line)) = new.next_if(|(adding, _)| adding < &key) {
                    text.push_str(&line);
                    text.push_str(self.newline);
                    text.push_str(self.newline);
                }
            }
            after_record = matches!(piece, Piece::Record { .. });
            text.push_str(&out);
        }
        for (_, line) in new {
            if after_record {
                if !text.ends_with('\n') {
                    text.push_str(self.newline);
                }
                text.push_str(self.newline);
            }
            text.push_str(&line);
            text.push_str(self.newline);
            after_record = true;
        }
        text
    }

    /// The pieces that are written, with what is written for each: a removed
    /// record takes the blank line before it along, or else the one after it.
    fn without_gaps<'s>(
        &'s self,
        mut outs: Vec<Option<Cow<'t, str>>>,
        gone: &[usize],
    ) -> Vec<(&'s Piece<'t>, Cow<'t, str>)> {
        for &index in gone {
            let gap = |at: &usize, outs: &[Option<Cow<'t, str>>]| {
                matches!(self.pieces.get(*at), Some(Piece::Gap(_)))
                    && outs.get(*at).is_some_and(Option::is_some)
            };
            let before = index.checked_sub(1).filter(|at| gap(at, &outs));
            let after = Some(index + 1).filter(|at| gap(at, &outs));
            if let Some(out) = before.or(after).and_then(|at| outs.get_mut(at)) {
                *out = None;
            }
        }
        self.pieces
            .iter()
            .zip(outs)
            .filter_map(|(piece, out)| out.map(|out| (piece, out)))
            .collect()
    }
}

/// A line without its ending, and its ending.
fn ending(whole: &str) -> (&str, &str) {
    if let Some(line) = whole.strip_suffix("\r\n") {
        (line, "\r\n")
    } else if let Some(line) = whole.strip_suffix('\n') {
        (line, "\n")
    } else {
        (whole, "")
    }
}

/// A record as a line is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    key: String,
    state: String,
    fingerprint: Option<String>,
    by: Option<String>,
    author: Option<String>,
    text: Option<String>,
    at: Option<String>,
}

/// The key and the standing on `line`, or what is wrong with it and the fix.
fn record(line: &str) -> Result<(Key, Standing), (String, String)> {
    if ["<<<<<<<", "|||||||", "=======", ">>>>>>>"]
        .iter()
        .any(|marker| line.starts_with(marker))
    {
        return Err((
            "git left a conflict here".to_owned(),
            "keep the line of each key that is right, or set `merge=union` for the sidecars \
             in `.gitattributes` and merge again, so Reef shows the conflicts"
                .to_owned(),
        ));
    }
    let wrong = |what: String| {
        (
            what,
            "write the record as Reef does, or remove the line and run Reef again".to_owned(),
        )
    };
    let line: Line = serde_json::from_str(line).map_err(|error| {
        let what = error.to_string();
        let what = what.split(" at line ").next().unwrap_or_default();
        wrong(format!("this is not a record: {what}"))
    })?;
    // A catalog may have an empty key, as JSON does, and no workflow a state
    // without a name.
    if line.state.is_empty() {
        return Err(wrong("the record has no state".to_owned()));
    }
    let fingerprint = line
        .fingerprint
        .map(|text| text.parse::<Fingerprint>())
        .transpose()
        .map_err(|error| wrong(error.to_string()))?;
    let who = |field: &str, text: Option<String>| {
        text.map(|text| {
            by(&text).ok_or_else(|| {
                wrong(format!(
                    "`{field}` is `{text}`, and not `reef`, `person:<id>` or `engine:<id>`"
                ))
            })
        })
        .transpose()
    };
    let by = who("by", line.by)?;
    // Only who wrote a text may be someone Reef cannot name.
    let author = match line.author.as_deref() {
        Some("unknown") => Some(By::Unknown),
        _ => who("author", line.author)?,
    };
    let text = line
        .text
        .map(|text| text.parse::<Fingerprint>())
        .transpose()
        .map_err(|error| wrong(format!("`text` is not a fingerprint: {error}")))?;
    let at = line
        .at
        .map(|text| text.parse::<Timestamp>())
        .transpose()
        .map_err(|error| wrong(format!("`at` is not a time: {error}")))?;
    Ok((
        Key::new(line.key),
        Standing {
            state: State::new(line.state),
            fingerprint,
            by,
            author,
            text,
            at,
        },
    ))
}

/// Who `text` says made a move: the text [`By`] is written as.
fn by(text: &str) -> Option<By> {
    if text == "reef" {
        return Some(By::Reef);
    }
    let (kind, id) = text.split_once(':')?;
    match kind {
        "person" => Some(By::Person(id.to_owned())),
        "engine" => Some(By::Engine(id.to_owned())),
        _ => None,
    }
}

/// The line that records `standing` for `key`, its fields always in the same
/// order and those that are not known left out.
#[must_use]
pub fn encode(key: &Key, standing: &Standing) -> String {
    let text = |text: &str| Value::from(text).to_string();
    let mut fields = vec![
        ("key", text(key.as_str())),
        ("state", text(standing.state.as_str())),
    ];
    let known = [
        (
            "fingerprint",
            standing.fingerprint.as_ref().map(ToString::to_string),
        ),
        ("by", standing.by.as_ref().map(ToString::to_string)),
        ("author", standing.author.as_ref().map(ToString::to_string)),
        ("text", standing.text.as_ref().map(ToString::to_string)),
        ("at", standing.at.as_ref().map(ToString::to_string)),
    ];
    fields.extend(
        known
            .into_iter()
            .filter_map(|(name, value)| value.map(|value| (name, text(&value)))),
    );
    let fields: Vec<String> = fields
        .into_iter()
        .map(|(name, value)| format!("\"{name}\":{value}"))
        .collect();
    format!("{{{}}}", fields.join(","))
}

/// A sidecar Reef cannot read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarError {
    /// The line, counted from one.
    pub line: usize,
    /// What is wrong there.
    pub what: String,
    /// What to do about it.
    pub fix: String,
}

impl SidecarError {
    /// That the file is not text, at the line `error` found it on.
    pub(crate) fn not_text(error: &FromUtf8Error) -> Self {
        let text = error.as_bytes().get(..error.utf8_error().valid_up_to());
        Self {
            line: text
                .unwrap_or_default()
                .split(|byte| *byte == b'\n')
                .count(),
            what: "this is not UTF-8".to_owned(),
            fix: "save the file as UTF-8, or take it back from git".to_owned(),
        }
    }
}

impl fmt::Display for SidecarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // What is wrong may quote the file.
        write!(f, "line {}: {}; {}", self.line, Shown(&self.what), self.fix)
    }
}

impl std::error::Error for SidecarError {}
