//! The project's code, read for the keys it uses.

use std::collections::BTreeMap;
use std::future::poll_fn;
use std::task::Poll;

use lunarlight_files::{Below, Files};
use reef_context::Scanned;
use reef_model::Key;
use reef_scan::{Confidence, Index, Keys, Settings};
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
    let usages = index.usages().iter();
    // A call whose key is built of nothing that is written out may ask for
    // any key, which says nothing of this one.
    let usages = usages.filter(|usage| usage.confidence > Confidence::Low);
    let usages = usages.filter(|usage| !index.found(&keys, usage).is_empty());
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

#[cfg(test)]
mod tests;
