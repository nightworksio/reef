//! `po`: gettext's catalogs.
//!
//! A message's key is its `msgid`, after its `msgctxt` and a `\u{4}` where it
//! has one. The file holds the source text too, as that key and as
//! `msgid_plural`, so a file in another language is one catalog, of its
//! `msgstr`s. In a file of the source language, a message without a `msgstr`
//! says its `msgid`, as a template does.

mod parse;
mod plural;

use std::collections::BTreeSet;

use reef_model::{Catalog, Entry, FormatId, Key, Locale, Message, StateMap, Variant, When};

use self::parse::{Comment, Str, Unit, escape};
use self::plural::Plurals;
use crate::{Beside, Change, Edits, Error, File, Format, Order};

/// gettext PO.
pub(crate) struct Po;

/// The states a PO file keeps: a message is `fuzzy`, or it is not.
const FUZZY: &str = "fuzzy";
const TRANSLATED: &str = "translated";

/// How PO's states are mapped to the workflow's, unless a catalog says.
///
/// A message that is not fuzzy is what gettext shows, so it is approved, and
/// any state after a machine's is written so. A fuzzy one waits for a person.
pub(crate) fn states() -> StateMap {
    StateMap::of(
        &[(FUZZY, "machine"), (TRANSLATED, "approved")],
        &[
            ("missing", &[FUZZY]),
            ("outdated", &[FUZZY]),
            ("machine", &[FUZZY]),
            ("reviewed", &[TRANSLATED]),
            ("reviewed-twice", &[TRANSLATED]),
            ("approved", &[TRANSLATED]),
            ("done", &[TRANSLATED]),
        ],
    )
}

/// The width gettext keeps `#:` lines within.
const WIDTH: usize = 79;

impl Format for Po {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let po = parse::Po::parse(file.text)?;
        let read = Read::new(&po, file, Order::default());
        let mut seen = BTreeSet::new();
        let entries = po
            .units
            .iter()
            .filter(|unit| is_message(unit))
            // A key's first message is its message, translated or not.
            .filter(|unit| seen.insert(key_of(unit)))
            .filter_map(|unit| read.entry(unit))
            .collect();
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            namespace: None,
            entries,
        }])
    }

    fn empty(&self, _: &Locale, locale: &Locale) -> String {
        let header = format!(
            "msgid \"\"\nmsgstr \"\"\n\"Language: {}\\n\"\n\"MIME-Version: 1.0\\n\"\n\
             \"Content-Type: text/plain; charset=UTF-8\\n\"\n\
             \"Content-Transfer-Encoding: 8bit\\n\"\n",
            FormatId::Po.spell(locale)
        );
        let forms = plural::usual(locale).map(|forms| format!("\"Plural-Forms: {forms}\\n\"\n"));
        header + &forms.unwrap_or_default()
    }

    fn states(&self) -> Option<StateMap> {
        Some(states())
    }

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
        let mut po = parse::Po::parse(file.text)?;
        // Only a message is changed, never the header, so what it says holds
        // for every change.
        let read = Read::new(&po, file, order);
        let mut text = file.text.to_owned();
        for change in changes {
            if let Some(changed) = change_one(&read, &po, &text, change)? {
                po = parse::Po::parse(&changed)?;
                text = changed;
            }
        }
        Ok(text)
    }
}

/// Whether `unit` is a message: not the header, nor obsolete, nor comments
/// alone.
fn is_message(unit: &Unit) -> bool {
    !unit.obsolete && unit.id.is_some() && !unit.is_header()
}

/// The key of a message.
fn key_of(unit: &Unit) -> Option<Key> {
    let id = &unit.id.as_ref()?.value;
    Some(Key::new(match &unit.context {
        Some(context) => format!("{}\u{4}{id}", context.value),
        None => id.clone(),
    }))
}

/// What the whole file says about each of its messages.
struct Read<'f> {
    file: &'f File<'f>,
    plurals: Plurals,
    states: StateMap,
    /// Whether the file is in the source language, so that a message without a
    /// `msgstr` says its `msgid`.
    source: bool,
    /// The order of the keys in the source.
    order: Order<'f>,
}

impl<'f> Read<'f> {
    fn new(po: &parse::Po, file: &'f File<'f>, order: Order<'f>) -> Self {
        let header = po.units.iter().find(|unit| unit.is_header());
        let header = header.and_then(|unit| unit.strs.first());
        Self {
            order,
            file,
            plurals: Plurals::of(header.map_or("", |str| &str.value), &file.place.locale),
            states: file.files.states.clone().unwrap_or_else(states),
            source: file.place.locale.canonical() == file.source.canonical(),
        }
    }

    fn entry(&self, unit: &Unit) -> Option<Entry> {
        let (message, translated) = self.message(unit)?;
        Some(Entry {
            key: key_of(unit)?,
            message,
            description: described(unit).map(|(_, lines)| lines.join("\n")),
            state: translated
                .then(|| self.states.read(native(unit)).cloned())
                .flatten(),
            references: references(unit),
        })
    }

    /// Its message, and whether it is a translation. None for a message
    /// without one, unless the file is in the source language.
    fn message(&self, unit: &Unit) -> Option<(Message, bool)> {
        if unit.strs.iter().all(|str| str.value.is_empty()) {
            return self
                .source
                .then(|| (self.as_id(unit), false))
                .filter(|_| unit.id.is_some());
        }
        let syntax = self.file.files.syntax;
        Some((
            match unit.plural {
                None => Message::new(syntax, unit.strs.first()?.value.clone()),
                Some(_) => Message {
                    syntax,
                    variants: unit
                        .strs
                        .iter()
                        .enumerate()
                        .map(|(form, str)| Variant {
                            when: vec![self.plurals.when(form)],
                            text: str.value.clone(),
                        })
                        .collect(),
                },
            },
            true,
        ))
    }

    /// The message its `msgid` and `msgid_plural` say.
    fn as_id(&self, unit: &Unit) -> Message {
        let plural = unit.plural.as_ref().map(|plural| plural.value.as_str());
        Message {
            syntax: self.file.files.syntax,
            variants: id_variants(unit_id(unit), plural),
        }
    }
}

/// The variants a `msgid` and a `msgid_plural` say: gettext's, for a count of
/// one and for any other.
fn id_variants(id: &str, plural: Option<&str>) -> Vec<Variant> {
    let Some(plural) = plural else {
        return vec![Variant {
            when: Vec::new(),
            text: id.to_owned(),
        }];
    };
    [("one", id), ("other", plural)]
        .into_iter()
        .map(|(name, text)| Variant {
            when: vec![When::Plural(name.to_owned())],
            text: text.to_owned(),
        })
        .collect()
}

/// The state a message's flags say.
fn native(unit: &Unit) -> &'static str {
    if fuzzy(unit) { FUZZY } else { TRANSLATED }
}

fn fuzzy(unit: &Unit) -> bool {
    unit.comments(',')
        .any(|comment| flags(comment).any(|flag| flag == FUZZY))
}

fn flags(comment: &Comment) -> impl Iterator<Item = &str> {
    comment
        .text
        .split(',')
        .map(str::trim)
        .filter(|flag| !flag.is_empty())
}

/// The comments that describe a message, and their kind: the code's, or the
/// translators' when there are none of those.
fn described(unit: &Unit) -> Option<(char, Vec<String>)> {
    ['.', ' '].into_iter().find_map(|kind| {
        let lines: Vec<String> = unit
            .comments(kind)
            .map(|comment| comment.text.clone())
            .collect();
        (!lines.is_empty()).then_some((kind, lines))
    })
}

fn references(unit: &Unit) -> Vec<String> {
    unit.comments(':')
        .flat_map(|comment| comment.text.split_whitespace())
        .map(str::to_owned)
        .collect()
}

/// The order gettext writes comments in.
const ORDER: [char; 5] = [' ', '.', ':', ',', '|'];

/// `text`, which is `po`, with `change` made, or none when it changes
/// nothing.
fn change_one(
    read: &Read<'_>,
    po: &parse::Po,
    text: &str,
    change: &Change,
) -> Result<Option<String>, Error> {
    let file = read.file;
    let (locale, key) = match change {
        Change::Put { locale, entry } => (locale, &entry.key),
        Change::Remove { locale, key } => (locale, key),
    };
    let refused = |why: &str| Error::Refused {
        key: key.clone(),
        why: why.to_owned(),
    };
    let canonical = locale.canonical();
    let own = canonical == file.place.locale.canonical();
    if !own && canonical != file.source.canonical() {
        return Err(refused("it belongs in another file"));
    }
    let found = po
        .units
        .iter()
        .enumerate()
        .find(|(_, unit)| is_message(unit) && key_of(unit).as_ref() == Some(key));
    let mut write = Write {
        text,
        po,
        read,
        edits: Edits::default(),
        changed: false,
        line: if text.contains("\r\n") { "\r\n" } else { "\n" },
    };
    match (change, found) {
        (Change::Remove { .. }, Some((at, _))) => write.remove(at),
        (Change::Remove { .. }, None) => {}
        (Change::Put { entry, .. }, Some((_, unit))) if own => {
            write.update(unit, entry).map_err(|why| refused(&why))?;
        }
        (Change::Put { entry, .. }, Some((_, unit))) => {
            write.source(unit, entry).map_err(|why| refused(&why))?;
        }
        (Change::Put { entry, .. }, None) => {
            write.insert(entry, own).map_err(|why| refused(&why))?;
        }
    }
    Ok(write.changed.then(|| write.edits.apply(text)))
}

/// The changes to one file.
struct Write<'f> {
    text: &'f str,
    po: &'f parse::Po,
    read: &'f Read<'f>,
    edits: Edits,
    /// Whether there is any edit.
    changed: bool,
    /// What ends a line.
    line: &'static str,
}

impl<'f> Write<'f> {
    fn edit(&mut self, range: std::ops::Range<usize>, text: impl Into<String>) {
        self.changed = true;
        self.edits.replace(range, text);
    }

    fn unit(&self, at: usize) -> Option<&'f Unit> {
        let po: &'f parse::Po = self.po;
        po.units.get(at)
    }

    /// Takes out the unit at `at`, with the blank lines before it, or after it
    /// when it is the first.
    fn remove(&mut self, at: usize) {
        let Some(unit) = self.unit(at) else { return };
        let before = at.checked_sub(1).and_then(|before| self.unit(before));
        let range = if let Some(before) = before {
            before.at.end..unit.at.end
        } else {
            let next = self.unit(at + 1);
            unit.at.start..next.map_or(self.text.len(), |next| next.at.start)
        };
        self.edit(range, "");
    }

    /// Makes `unit` say `entry`, in the file's language.
    fn update(&mut self, unit: &Unit, entry: &Entry) -> Result<(), String> {
        let empty = unit.strs.iter().all(|str| str.value.is_empty());
        let plural = unit.plural.as_ref().map(|plural| plural.value.as_str());
        let untranslated = self.read.source
            && empty
            && entry.message.variants == id_variants(unit_id(unit), plural);
        if !untranslated {
            let texts = self.texts(plural.is_some(), unit.strs.len(), &entry.message)?;
            self.strs(unit, &texts);
        }
        self.describe(unit, entry.description.as_deref());
        self.refer(unit, &entry.references);
        if let Some(state) = entry.state.as_ref().filter(|_| !untranslated) {
            let now = (!empty).then(|| native(unit));
            let known = |native: &str| [FUZZY, TRANSLATED].contains(&native);
            if let Some(native) = self.read.states.write(state, now, known) {
                self.flag(unit, native == FUZZY);
            }
        }
        Ok(())
    }

    /// Makes `unit` have `entry` as its source text, in a file
    /// of another language.
    fn source(&mut self, unit: &Unit, entry: &Entry) -> Result<(), String> {
        let plural = source_texts(unit_id(unit), &entry.message)?;
        match (&unit.plural, plural) {
            (Some(now), Some(plural)) => {
                let pieces = now.pieces(self.text);
                if let Ok(Some(replace)) = pieces.replace(&plural) {
                    self.edit(replace.at, escape(&replace.text));
                }
                Ok(())
            }
            (None, None) => Ok(()),
            _ => Err("its plural forms cannot change in a PO file".to_owned()),
        }
    }

    /// The text of each `msgstr` for `message`, of a message with plural
    /// forms or without, which has `now` of them.
    fn texts(&self, plural: bool, now: usize, message: &Message) -> Result<Vec<String>, String> {
        match (plural, message.variants.as_slice()) {
            (false, [variant]) if variant.when.is_empty() => Ok(vec![variant.text.clone()]),
            (false, _) => Err("a PO message without plural forms has one text".to_owned()),
            (true, variants) => {
                let mut texts = vec![String::new(); now.max(self.forms())];
                for variant in variants {
                    let form = self
                        .read
                        .plurals
                        .form(&variant.when)
                        .map_err(|()| "the file has no plural form for it".to_owned())?;
                    if let Some(form) = form {
                        let text = texts
                            .get_mut(form)
                            .ok_or_else(|| "the file has no plural form for it".to_owned())?;
                        text.clone_from(&variant.text);
                    }
                }
                Ok(texts)
            }
        }
    }

    /// How many forms a message with plurals has in this file.
    fn forms(&self) -> usize {
        (0..6)
            .take_while(|form| matches!(self.read.plurals.when(*form), When::Plural(_)))
            .count()
    }

    /// Writes `texts` into the `msgstr`s of `unit`, adding those it lacks: up to
    /// the last that says something, as one that is not there is as empty.
    fn strs(&mut self, unit: &Unit, texts: &[String]) {
        let said = texts.iter().rposition(|text| !text.is_empty());
        let last = said.map_or(0, |form| form + 1).max(unit.strs.len());
        for (form, text) in texts.iter().take(last).enumerate() {
            if let Some(str) = unit.strs.get(form) {
                self.string(str, text);
            } else {
                let end = unit.strs.last().map_or(unit.at.end, |str| str.at.end);
                let line = self.str(&format!("msgstr[{form}]"), text);
                self.edit(end..end, format!("{}{line}", self.line));
            }
        }
    }

    /// Makes `str` say `text`, changing no more than it must.
    fn string(&mut self, str: &Str, text: &str) {
        if let Ok(Some(replace)) = str.pieces(self.text).replace(text) {
            self.edit(replace.at, escape(&replace.text));
        }
    }

    /// A keyword and its string, on new lines, as the file writes them: a
    /// string of several lines starts with `""` where the file's do.
    fn str(&self, keyword: &str, text: &str) -> String {
        let split = self
            .po
            .units
            .iter()
            .flat_map(|unit| unit.strs.iter().chain(&unit.id))
            .any(|str| str.strings.len() > 1);
        let inner = text.strip_suffix('\n').unwrap_or(text);
        if !split || !inner.contains('\n') {
            return format!("{keyword} \"{}\"", escape(text));
        }
        let lines = text.split_inclusive('\n').map(escape);
        let lines: Vec<String> = lines
            .map(|line| format!("{}\"{line}\"", self.line))
            .collect();
        format!("{keyword} \"\"{}", lines.concat())
    }

    /// Makes the comments that describe `unit` say `description`.
    fn describe(&mut self, unit: &Unit, description: Option<&str>) {
        let (kind, now) = described(unit).unwrap_or(('.', Vec::new()));
        let lines: Vec<String> = description
            .map(|description| description.split('\n').map(str::to_owned).collect())
            .unwrap_or_default();
        if lines != now {
            self.comments(unit, kind, &lines);
        }
    }

    /// Makes the references of `unit` be `references`, one to a line where the
    /// file has them so, and filling lines as gettext does where not.
    fn refer(&mut self, unit: &Unit, references: &[String]) {
        if self::references(unit) == references {
            return;
        }
        let lines = self.references(references);
        self.comments(unit, ':', &lines);
    }

    fn references(&self, references: &[String]) -> Vec<String> {
        let all: Vec<&Comment> = self
            .po
            .units
            .iter()
            .flat_map(|unit| unit.comments(':'))
            .collect();
        let single = !all.is_empty()
            && all
                .iter()
                .all(|comment| comment.text.split_whitespace().count() == 1);
        if single {
            return references.to_vec();
        }
        let mut lines: Vec<String> = Vec::new();
        for reference in references {
            match lines.last_mut() {
                Some(line) if line.len() + reference.len() + 4 <= WIDTH => {
                    line.push(' ');
                    line.push_str(reference);
                }
                _ => lines.push(reference.clone()),
            }
        }
        lines
    }

    /// Makes the comments of `kind` in `unit` be `lines`.
    fn comments(&mut self, unit: &Unit, kind: char, lines: &[String]) {
        let block: String = lines
            .iter()
            .map(|line| comment_line(kind, line) + self.line)
            .collect();
        let mut now = unit.comments(kind);
        if let Some(first) = now.next() {
            self.edit(first.line.clone(), block);
            for other in now {
                self.edit(other.line.clone(), "");
            }
            return;
        }
        let after = ORDER.iter().skip_while(|known| **known != kind);
        let after: Vec<char> = after.skip(1).copied().collect();
        let later = unit
            .comments
            .iter()
            .find(|comment| after.contains(&comment.kind))
            .map(|comment| comment.line.start);
        let keyword = unit
            .context
            .as_ref()
            .or(unit.id.as_ref())
            .map_or(unit.at.start, |str| str.at.start);
        let at = later.unwrap_or(keyword);
        self.edit(at..at, block);
    }

    /// Marks `unit` fuzzy, or takes the mark off.
    fn flag(&mut self, unit: &Unit, fuzzy: bool) {
        let mut lines = unit.comments(',');
        match (fuzzy, lines.next()) {
            (true, Some(first)) => {
                let at = first.line.start + 2;
                self.edit(at..at, " fuzzy,");
            }
            (true, None) => self.comments(unit, ',', &[FUZZY.to_owned()]),
            (false, _) => {
                for comment in unit.comments(',') {
                    if flags(comment).any(|flag| flag == FUZZY) {
                        let rest: Vec<&str> =
                            flags(comment).filter(|flag| *flag != FUZZY).collect();
                        let line = if rest.is_empty() {
                            String::new()
                        } else {
                            comment_line(',', &rest.join(", ")) + self.line
                        };
                        self.edit(comment.line.clone(), line);
                    }
                }
            }
        }
    }

    /// Adds a message for `entry`, in the file's language when `own`, and as a
    /// source text alone when not.
    fn insert(&mut self, entry: &Entry, own: bool) -> Result<(), String> {
        let key = entry.key.as_str();
        let (context, id) = key
            .split_once('\u{4}')
            .map_or((None, key), |(context, id)| (Some(context), id));
        if id.is_empty() {
            return Err("an empty msgid is the header's".to_owned());
        }
        let variants = &entry.message.variants;
        let plural = variants.iter().any(|variant| !variant.when.is_empty());
        let (plural, texts) = if own && !self.read.source {
            if plural {
                return Err("put its source first, for its `msgid_plural`".to_owned());
            }
            (None, self.texts(false, 0, &entry.message)?)
        } else {
            let plural = match (own, plural) {
                (false, _) => source_texts(id, &entry.message)?,
                (true, false) => None,
                (true, true) => Some(other(&entry.message)?),
            };
            let count = if plural.is_some() {
                self.forms().max(2)
            } else {
                1
            };
            if !own || *variants == id_variants(id, plural.as_deref()) {
                (plural, vec![String::new(); count])
            } else {
                let texts = self.texts(plural.is_some(), 0, &entry.message)?;
                (plural, texts)
            }
        };
        let mut lines: Vec<String> = Vec::new();
        if let Some(description) = &entry.description {
            lines.extend(description.split('\n').map(|line| comment_line('.', line)));
        }
        let references = self.references(&entry.references);
        lines.extend(references.iter().map(|line| comment_line(':', line)));
        let known = |native: &str| [FUZZY, TRANSLATED].contains(&native);
        let state = entry.state.as_ref();
        let state = state.and_then(|state| self.read.states.write(state, None, known));
        if state == Some(FUZZY) && texts.iter().any(|text| !text.is_empty()) {
            lines.push(comment_line(',', FUZZY));
        }
        lines.extend(context.map(|context| self.str("msgctxt", context)));
        lines.push(self.str("msgid", id));
        lines.extend(
            plural
                .as_ref()
                .map(|plural| self.str("msgid_plural", plural)),
        );
        for (form, text) in texts.iter().enumerate() {
            let keyword = match plural {
                Some(_) => format!("msgstr[{form}]"),
                None => "msgstr".to_owned(),
            };
            lines.push(self.str(&keyword, text));
        }
        self.place(&entry.key, &lines.join(self.line));
        Ok(())
    }

    /// Puts a new message, written `block`, in its place: beside what it is
    /// beside in the source, where that is known, or else among the others in
    /// the order of their keys where they are in that order, and after the
    /// last that is not obsolete where they are not.
    fn place(&mut self, key: &Key, block: &str) {
        let units = &self.po.units;
        let beside = self.read.order.beside(key, |other| {
            let own = |unit: &&Unit| is_message(unit) && key_of(unit).as_ref() == Some(other);
            units.iter().find(own)
        });
        let line = self.line;
        let messages: Vec<(&Unit, Key)> = units
            .iter()
            .filter(|unit| is_message(unit))
            .filter_map(|unit| Some((unit, key_of(unit)?)))
            .collect();
        let sorted = messages.len() > 1 && messages.is_sorted_by_key(|(_, key)| key);
        // It is none of them, so this is where it would be.
        let next = messages
            .binary_search_by_key(&key, |(_, other)| other)
            .err()
            .and_then(|at| messages.get(at))
            .filter(|_| sorted)
            .map(|(next, _)| *next);
        let last = units.iter().rev().find(|unit| !unit.obsolete);
        let (next, last) = match beside {
            Some(Beside::After(unit)) => (None, Some(unit)),
            Some(Beside::Before(unit)) => (Some(unit), None),
            None => (next, last),
        };
        let (at, block) = match (next, last, units.first()) {
            (Some(next), _, _) => (next.at.start, format!("{block}{line}{line}")),
            (None, Some(last), _) => (last.at.end, format!("{line}{line}{block}")),
            (None, None, Some(first)) => (first.at.start, format!("{block}{line}{line}")),
            (None, None, None) => (0, format!("{block}{line}")),
        };
        self.edit(at..at, block);
    }
}

/// The text of a message for any count but one, which is a `msgid_plural`.
fn other(message: &Message) -> Result<String, String> {
    let other = [When::Plural("other".to_owned())];
    message
        .variants
        .iter()
        .find(|variant| variant.when == other)
        .map(|variant| variant.text.clone())
        .ok_or_else(|| "a message with plural forms has none for `other`".to_owned())
}

/// The `msgid_plural` a source text gives a PO file, if it has plural forms.
/// Its text for a count of one is its `msgid`, which is its key.
fn source_texts(id: &str, message: &Message) -> Result<Option<String>, String> {
    let wrong = || "its source text is its key, `msgid`, in a PO file".to_owned();
    match message.variants.as_slice() {
        [variant] if variant.when.is_empty() && variant.text == id => Ok(None),
        variants => {
            let one = [When::Plural("one".to_owned())];
            let singular = variants.iter().find(|variant| variant.when == one);
            if singular.is_none_or(|singular| singular.text != id) {
                return Err(wrong());
            }
            other(message).map(Some)
        }
    }
}

fn unit_id(unit: &Unit) -> &str {
    unit.id.as_ref().map_or("", |id| id.value.as_str())
}

/// One comment line of `kind`, without its end.
fn comment_line(kind: char, text: &str) -> String {
    let mark = if kind == ' ' {
        String::new()
    } else {
        kind.to_string()
    };
    if text.is_empty() {
        format!("#{mark}")
    } else {
        format!("#{mark} {text}")
    }
}
