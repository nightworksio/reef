//! The project's code, read for the keys it uses.

use std::collections::BTreeMap;
use std::future::poll_fn;
use std::task::Poll;

use lunarlight_files::{Below, Files};
use reef_checks::Used;
use reef_context::Scanned;
use reef_model::Key;
use reef_scan::{Index, Keys, Settings, Unknown};
use serde_json::{Value, json};

use crate::Reef;

/// The most bytes of a file of code that is read: more than anybody writes
/// by hand.
const MOST: u64 = 4 << 20;

/// The most places of a key's use that are named.
const PLACES: usize = 20;

impl Reef {
    /// Every usage the code has, of the files at `paths` that a scan reads,
    /// and the text of each file that has one. The code is read as it is
    /// now, since whoever asks is writing it.
    pub(crate) async fn scanned(&self, paths: &[String]) -> (Index, BTreeMap<String, String>) {
        let settings = Settings::new(&self.config);
        let mut index = Index::new(&settings);
        let mut texts = BTreeMap::new();
        for path in reef_scan::read_in(&self.config, &settings, paths) {
            yielded().await;
            let text = self.text(path).await;
            let found =
                text.and_then(|text| Some((reef_scan::scan(&settings, path, &text)?, text)));
            let Some((found, text)) = found else {
                continue;
            };
            if !found.usages.is_empty() {
                texts.insert(path.clone(), text);
            }
            index.add(path, found);
        }
        (index, texts)
    }

    /// The same, as an engine's context is made of it.
    pub(crate) async fn context(&self, paths: &[String]) -> Scanned {
        let (index, files) = self.scanned(paths).await;
        let usages = index.usages().iter().filter_map(reef_scan::Usage::context);
        Scanned {
            usages: usages.collect(),
            files,
        }
    }

    /// The text of the file at `path`: none where it cannot be read, or is no
    /// text, as no code is then.
    async fn text(&self, path: &str) -> Option<String> {
        let path = Below::new(path).ok()?;
        let bytes = self.files.read(&path, MOST).await.ok()??;
        String::from_utf8(bytes).ok()
    }
}

/// Lets whoever runs this stop it here: a scan reads many files, and each is
/// read at once.
async fn yielded() {
    let mut yielded = false;
    poll_fn(|context| {
        if yielded {
            return Poll::Ready(());
        }
        yielded = true;
        context.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}

/// The places `index` has of the use of `key`, and how many there are: each
/// call that may ask for it, and each text that has its shape.
pub(crate) fn places(index: &Index, key: &Key) -> (Vec<Value>, usize) {
    let keys: Keys = [key.clone()].into_iter().collect();
    // A call whose key is built of nothing that is written out may ask for
    // any key, says nothing of this one, and is not found.
    let usages = index
        .usages()
        .iter()
        .filter(|usage| !index.found(&keys, usage).is_empty());
    let calls = usages.map(|usage| {
        json!({
            "path": usage.file,
            "line": usage.at.position.line,
            "call": usage.call,
            "in": usage.component,
            "built": usage.is_dynamic(),
        })
    });
    let mentions = index.mentions().iter();
    let mentions = mentions.filter(|mention| mention.covers(key.as_str()));
    // The text a call takes is one too, and is named with its call.
    let called = |path: &str, line| {
        let mut usages = index.usages().iter();
        usages.any(|usage| usage.file == path && usage.at.position.line == line)
    };
    let mentions = mentions.filter(|one| !called(&one.file, one.at.position.line));
    let mentions = mentions.map(
        |mention| json!({ "path": mention.file, "line": mention.at.position.line, "call": null }),
    );
    let places: Vec<Value> = calls.chain(mentions).collect();
    let count = places.len();
    (places.into_iter().take(PLACES).collect(), count)
}

/// What the code that `index` holds uses of the keys `project` has in the source
/// language, what it asks for beside them, and which texts it shows without
/// one: what [`reef_checks::check`] is told.
#[must_use]
pub fn used(index: &Index, project: &reef_checks::Project) -> Used {
    let sources = project.sources.iter();
    let keys = sources.flat_map(|source| {
        let messages = source.catalog.entries.iter().map(|entry| &entry.key);
        messages.chain(&source.kept)
    });
    let keys: Keys = keys.cloned().collect();
    let unknown = index.unknown(&keys).into_iter();
    let unknown = unknown.map(|Unknown { usage, sure }| reef_checks::Unknown {
        key: usage.key.pattern().to_string(),
        path: usage.file.clone(),
        line: u32::try_from(usage.at.position.line).unwrap_or(u32::MAX),
        sure,
    });
    let passed = index.passed(&keys).into_iter();
    let passed = passed.map(|(key, names)| {
        let names = names.into_iter().map(str::to_owned);
        (key.clone(), names.collect())
    });
    let hardcoded = index.phrases().iter().map(|phrase| reef_checks::Hardcoded {
        text: phrase.text.clone(),
        path: phrase.file.clone(),
        line: u32::try_from(phrase.line).unwrap_or(u32::MAX),
    });
    Used {
        hardcoded: hardcoded.collect(),
        unknown: unknown.collect(),
        passed: passed.collect(),
        handed: index.handed(&keys).into_iter().cloned().collect(),
        keys: index.used(&keys).into_iter().cloned().collect(),
    }
}

#[cfg(test)]
mod tests;
