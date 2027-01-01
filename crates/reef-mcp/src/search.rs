//! `search`: keys by words in them, in their source text or in a
//! translation.

use reef_engines::project::Survey;
use reef_model::{Entry, Locale};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Reef;
use crate::answer::{Answer, Answered, Words, notes, short, texts};

/// How many are answered where nobody says.
const PAGE: usize = 20;

/// What `search` is asked.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Search {
    words: String,
    locale: Option<String>,
    #[serde(default)]
    from: usize,
    #[serde(default = "page")]
    most: usize,
}

/// [`PAGE`], as serde asks for it.
pub(crate) const fn page() -> usize {
    PAGE
}

/// How near a key is to what was asked, the nearest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Near {
    /// Its name or one of its texts is what was asked.
    Is,
    /// One of them holds the words beside each other, as asked.
    Holds,
    /// The words are in them, apart.
    Apart,
}

impl Reef {
    pub(crate) async fn search(&self, asked: Search) -> Answered {
        let source = self.config.project.source.canonical();
        let named = asked.locale.filter(|tag| {
            let named = tag.parse::<Locale>().map(|locale| locale.canonical());
            named.as_ref() != Ok(&source)
        });
        let locales = match named {
            Some(tag) => Some(self.languages(&[tag])?),
            None => None,
        };
        let reading = self.reading(locales.as_deref()).await?;
        let survey = self.read(&reading, locales).await?;
        let words = asked.words.to_lowercase();
        let mut found = matched(&survey, &words);
        found.sort_by_key(|(near, _)| *near);
        let count = found.len();
        let page = found.into_iter().skip(asked.from).take(asked.most);
        let page: Vec<Value> = page.map(|(_, found)| found).collect();
        let next = asked.from.saturating_add(page.len());
        let next = (next < count).then_some(next);
        let mut words = Words::count(count, "key was found.", "keys were found.");
        if count == 0 {
            words = words.and("Try fewer words, or one of them. If no key says it, add one.");
        } else if next.is_some() {
            words = words.and("These are not all: call it again with `from` set to `next`.");
        }
        let passed = &survey.project.passed;
        if !passed.is_empty() {
            words = words.and("Some catalogs do not read, and were not searched: `unread`.");
        }
        let unread = passed.iter().map(|n| (n.path.as_str(), n.what.as_str()));
        let data = json!({ "found": count, "keys": page, "next": next, "unread": notes(unread) });
        Ok(Answer::new(words, data))
    }
}

/// Each key of `survey` that has every one of `words`, in lower case, and how
/// near it is, in the order of the catalogs.
fn matched(survey: &Survey, words: &str) -> Vec<(Near, Value)> {
    let project = &survey.project;
    let mut found = Vec::new();
    for (at, source) in project.sources.iter().enumerate() {
        let target = project.targets.iter().find(|target| target.source == at);
        for entry in &source.catalog.entries {
            let translated = target.and_then(|target| {
                let mut entries = target.catalog.entries.iter();
                entries.find(|has| has.key == entry.key)
            });
            if let Some(near) = near(entry, translated, words) {
                let shown = json!({
                    "key": short(entry.key.as_str()),
                    "catalog": source.path,
                    "source": texts(entry),
                    "translation": translated.map(texts),
                });
                found.push((near, shown));
            }
        }
    }
    found
}

/// How near `entry` and its translation are to `words`: not at all where one
/// of them is in neither.
fn near(entry: &Entry, translated: Option<&Entry>, words: &str) -> Option<Near> {
    let entries = [Some(entry), translated];
    let variants = entries.into_iter().flatten();
    let variants = variants.flat_map(|entry| &entry.message.variants);
    let said = variants.map(|variant| variant.text.as_str());
    let every: Vec<String> = std::iter::once(entry.key.as_str())
        .chain(said)
        .map(str::to_lowercase)
        .collect();
    let has = |word: &str| every.iter().any(|text| text.contains(word));
    let whole = words.trim();
    if whole.is_empty() || !whole.split_whitespace().all(has) {
        return None;
    }
    Some(if every.iter().any(|text| text.trim() == whole) {
        Near::Is
    } else if has(whole) {
        Near::Holds
    } else {
        Near::Apart
    })
}

#[cfg(test)]
mod tests;
