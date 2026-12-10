//! A memory in and out of TMX 1.4b, the format other translation tools read.
//!
//! What TMX has a place for goes there: the source and target segments, the
//! date as `creationdate`, and a unit's note as `<note>`. A placeholder of a
//! plain text is a `<ph>`, and a tag a `<bpt>` and `<ept>` when it opens and
//! closes in the same text, or a `<ph>`, so another tool keeps them intact.
//! What TMX has no place for is a property of Reef's own, which other tools
//! keep and pass over:
//!
//! | Property | Holds |
//! |---|---|
//! | `x-reef-origin` | who translated it, as in a memory line |
//! | `x-reef-key` | the key |
//! | `x-reef-state` | the workflow state |
//! | `x-reef-syntax` | `icu` or `mf2`, when the texts are written in one |
//! | `x-reef-unit`, `x-reef-when`, `x-reef-order` | for a message with variants, which unit a `<tu>` belongs to, the conditions of its texts, and their places in the source and the target, as `0,2` or `-,1` |
//!
//! A message with variants is one `<tu>` per variant, because TMX knows no
//! plurals: a Polish translation has more of them than its English source.
//! So a memory exported and imported again is the same memory, but for the
//! time of a unit, which TMX keeps to the second, as [`Memory::learn`] does.
//!
//! A file from another tool is read for the two languages asked for. A unit
//! without both is skipped, a property TMX tools write that Reef has no place
//! for is counted, and a unit without a property of Reef's is by the tool
//! that wrote the file.

mod read;
mod write;

use read::Tuv;

use std::collections::{BTreeMap, HashMap};

use jiff::Timestamp;
use lunarlight_clock::Clock;
use reef_model::{Key, Locale, Message, State, Syntax, Variant, When};

use crate::error::{Errors, Mistake};
use crate::unit::{Origin, Unit, now};
use crate::when;
pub use write::{Export, LeftOut, export};

/// The units a TMX file holds for one pair of languages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Import {
    /// The units, in the order of the file.
    pub units: Vec<Unit>,
    /// How many translation units lacked one of the two languages.
    pub skipped: usize,
    /// The properties Reef has no place for, by their type, and how many
    /// units had each.
    pub ignored: BTreeMap<String, usize>,
}

/// The units the TMX file named `file`, `bytes`, holds from `source` into
/// `target`. A unit without a date is dated now.
///
/// A language matches its own tag in any case, and a tag with only a
/// language matches the first segment in that language when there is none
/// with the tag itself: `nl` matches `nl-NL`.
///
/// # Errors
///
/// What makes the file no TMX, or a unit unreadable, with where it is.
pub fn import(
    bytes: &[u8],
    file: &str,
    source: &Locale,
    target: &Locale,
    clock: &impl Clock,
) -> Result<Import, Errors> {
    let one = |mistake: Mistake| Errors::new(file, vec![mistake]);
    // The file is in memory already, so how long it is bounds nothing more.
    let decoded = lunarlight_xml::decoding(bytes.len())
        .decode(bytes)
        .map_err(|error| {
            one(Mistake {
                line: u32::try_from(error.line().unwrap_or(1)).unwrap_or(u32::MAX),
                column: 1,
                what: "this is neither UTF-8 nor UTF-16".to_owned(),
                fix: "save the file as UTF-8".to_owned(),
            })
        })?;
    let text = decoded.text();
    let document = read::read(text).map_err(one)?;
    let tool = document.tool.unwrap_or_else(|| "tmx".to_owned());
    let mut import = Import::default();
    let mut mistakes = Vec::new();
    let mut groups: HashMap<String, usize> = HashMap::new();
    // The place of each variant of a grouped unit, by the unit.
    let mut places: HashMap<usize, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for tu in document.units {
        let from = pick(&tu.tuvs, source);
        let into = pick(&tu.tuvs, target);
        let (meta, at, conditions) = match described(&tu, into, clock, &mut import.ignored) {
            Ok(described) => described,
            Err((what, fix)) => {
                mistakes.push(Mistake::at(text, tu.at, what, fix));
                continue;
            }
        };
        let variant = |text: &str| Variant {
            when: conditions.clone(),
            text: text.to_owned(),
        };
        let next = import.units.len();
        let index = meta
            .unit
            .as_ref()
            .map(|unit| *groups.entry(unit.clone()).or_insert(next));
        if let Some(index) = index {
            let (sources, targets) = places.entry(index).or_default();
            let count = sources.len() + targets.len();
            if from.is_some() {
                sources.push(meta.order.0.unwrap_or(count));
            }
            if into.is_some() {
                targets.push(meta.order.1.unwrap_or(count));
            }
        }
        if let Some(unit) = index.and_then(|index| import.units.get_mut(index)) {
            unit.source.variants.extend(from.map(segment).map(variant));
            unit.target.variants.extend(into.map(segment).map(variant));
            continue;
        }
        if meta.unit.is_none() && (from.is_none() || into.is_none()) {
            import.skipped += 1;
            continue;
        }
        let message = |text: Option<&str>| Message {
            syntax: meta.syntax,
            variants: text.map(variant).into_iter().collect(),
        };
        import.units.push(Unit {
            source: message(from.map(segment)),
            target: message(into.map(segment)),
            key: meta.key,
            note: (!tu.notes.is_empty()).then(|| tu.notes.join("\n")),
            origin: meta.origin.unwrap_or_else(|| Origin::Import(tool.clone())),
            state: meta.state,
            at,
        });
    }
    for (index, (sources, targets)) in places {
        if let Some(unit) = import.units.get_mut(index) {
            sort(&mut unit.source.variants, &sources);
            sort(&mut unit.target.variants, &targets);
        }
    }
    let whole = |unit: &Unit| !(unit.source.variants.is_empty() || unit.target.variants.is_empty());
    let before = import.units.len();
    import.units.retain(whole);
    import.skipped += before - import.units.len();
    if mistakes.is_empty() {
        Ok(import)
    } else {
        Err(Errors::new(file, mistakes))
    }
}

/// What the properties and the dates of `tu`, translated as `into`, say, or
/// what is wrong with them and the fix. Counts the properties Reef has no
/// place for in `ignored`.
fn described(
    tu: &read::Tu,
    into: Option<&Tuv>,
    clock: &impl Clock,
    ignored: &mut BTreeMap<String, usize>,
) -> Result<(Meta, Timestamp, Vec<When>), (String, &'static str)> {
    let mut meta = Meta::default();
    for (kind, value) in &tu.props {
        let fix = "write it as Reef exports it, or remove the property";
        meta.set(kind, value).map_err(|what| (what, fix))?;
        if !kind.starts_with("x-reef-") {
            *ignored.entry(kind.clone()).or_default() += 1;
        }
    }
    let dates = [
        tu.changedate.as_ref(),
        tu.creationdate.as_ref(),
        into.and_then(|tuv| tuv.date.as_ref()),
    ];
    let date = dates.into_iter().flatten().next();
    let at = date
        .map(|date| dated(date))
        .transpose()
        .map_err(|what| (what, "write it as YYYYMMDDThhmmssZ, as TMX does"))?
        .unwrap_or_else(|| now(clock));
    let conditions =
        when::read(&meta.when).map_err(|what| (what, "write it as Reef exports it"))?;
    Ok((meta, at, conditions))
}

/// What Reef's properties say of a unit.
struct Meta {
    origin: Option<Origin>,
    key: Option<Key>,
    state: Option<State>,
    syntax: Syntax,
    unit: Option<String>,
    when: String,
    /// The place of the texts in the source and the target.
    order: (Option<usize>, Option<usize>),
}

impl Default for Meta {
    fn default() -> Self {
        Self {
            origin: None,
            key: None,
            state: None,
            syntax: Syntax::Plain,
            unit: None,
            when: String::new(),
            order: (None, None),
        }
    }
}

impl Meta {
    fn set(&mut self, kind: &str, value: &str) -> Result<(), String> {
        match kind {
            "x-reef-origin" => self.origin = Some(value.parse()?),
            "x-reef-key" => self.key = Some(Key::new(value)),
            "x-reef-state" => self.state = Some(State::new(value)),
            "x-reef-syntax" => {
                self.syntax = match value {
                    "plain" => Syntax::Plain,
                    "icu" => Syntax::Icu,
                    "mf2" => Syntax::Mf2,
                    _ => {
                        return Err(format!(
                            "`{value}` is no syntax; it is `plain`, `icu` or `mf2`"
                        ));
                    }
                };
            }
            "x-reef-unit" => self.unit = Some(value.to_owned()),
            "x-reef-when" => value.clone_into(&mut self.when),
            "x-reef-order" => {
                let wrong =
                    || format!("`{value}` is no order; it is two places, as `0,2` or `-,1`");
                let place = |place: &str| match place {
                    "-" => Ok(None),
                    place => place.parse().map(Some).map_err(|_| wrong()),
                };
                let (source, target) = value.split_once(',').ok_or_else(wrong)?;
                self.order = (place(source)?, place(target)?);
            }
            _ => {}
        }
        Ok(())
    }
}

/// `variants` in the order of their `places`.
fn sort(variants: &mut Vec<Variant>, places: &[usize]) {
    let mut each: Vec<(usize, Variant)> = places.iter().copied().zip(variants.drain(..)).collect();
    each.sort_by_key(|(place, _)| *place);
    variants.extend(each.into_iter().map(|(_, variant)| variant));
}

fn segment(tuv: &Tuv) -> &str {
    &tuv.seg
}

/// The first `<tuv>` in `locale`, or in its language.
fn pick<'t>(tuvs: &'t [Tuv], locale: &Locale) -> Option<&'t Tuv> {
    let tagged = || {
        tuvs.iter()
            .filter_map(|tuv| Some((tuv.lang.parse::<Locale>().ok()?, tuv)))
    };
    let exact = tagged().find(|(tag, _)| tag.as_str().eq_ignore_ascii_case(locale.as_str()));
    let bare = locale.language() == Some(locale.as_str());
    let language = || tagged().find(|(tag, _)| bare && tag.language() == locale.language());
    exact.or_else(language).map(|(_, tuv)| tuv)
}

/// A TMX date, `20261205T100000Z`, as an instant.
fn dated(date: &str) -> Result<Timestamp, String> {
    let wrong = || format!("`{date}` is no TMX date");
    let parts = (
        date.get(0..4),
        date.get(4..6),
        date.get(6..8),
        date.get(8..9),
        date.get(9..11),
        date.get(11..13),
        date.get(13..),
    );
    let (Some(year), Some(month), Some(day), Some("T"), Some(hour), Some(minute), Some(rest)) =
        parts
    else {
        return Err(wrong());
    };
    format!("{year}-{month}-{day}T{hour}:{minute}:{rest}")
        .parse()
        .map_err(|_| wrong())
}

#[cfg(test)]
mod tests;
