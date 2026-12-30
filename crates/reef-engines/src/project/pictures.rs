//! The pictures of a project's texts in its running app: what
//! `reef screenshots` takes, and context level 3 shows.
//!
//! Each is kept by the digest of its bytes in [`SCREENS`], beside an index of
//! which text has which. They are of the source language, which every
//! translator and engine reads.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use lunarlight_crypto::Digest;
use lunarlight_files::Files;
use reef_context::{Screens, Screenshot};
use reef_model::{Key, Locale};
use serde::{Deserialize, Serialize};

use super::apply::put;
use super::read::bytes;

/// Where the pictures are kept, from the project's root.
pub const SCREENS: &str = ".reef/screens";

/// The key of each number the marked texts carry, in order from 1.
pub const MARKS: &str = ".reef/screens/marks.json";

/// Which text has which picture.
const INDEX: &str = ".reef/screens/index.json";

/// What kind of image each is.
const PNG: &str = "image/png";

/// The picture of one text, as the index has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    /// The digest of its bytes, which names its file.
    pub digest: String,
    /// The page it is on, as a path of the app.
    pub page: String,
    /// Whether the page shows the whole text.
    pub whole: bool,
}

/// A picture that was taken, of the text of a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// The key.
    pub key: Key,
    /// The page it is on.
    pub page: String,
    /// Whether the page shows the whole text.
    pub whole: bool,
    /// Its bytes, a PNG's.
    pub png: Vec<u8>,
}

/// The pictures a project keeps, by the key of their text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pictures {
    index: BTreeMap<String, Picture>,
    /// The bytes of each, by its digest, where they were read.
    bytes: BTreeMap<String, Arc<[u8]>>,
}

/// Where the picture of `digest` is, where that is one.
fn place(digest: &str) -> Option<String> {
    let is_one = !digest.is_empty() && digest.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_one.then(|| format!("{SCREENS}/{digest}.png"))
}

impl Pictures {
    /// The pictures `files` keep, none where none were taken, with the bytes
    /// of each where `whole` asks for them.
    ///
    /// # Errors
    ///
    /// Why the index, or a picture it names, cannot be read.
    pub async fn read<F: Files>(files: &F, whole: bool) -> Result<Self, String> {
        let index = bytes(files, INDEX).await?;
        let index = index
            .map(|index| serde_json::from_slice(&index))
            .transpose();
        let index: Option<BTreeMap<String, Picture>> =
            index.map_err(|error| format!("{INDEX}: {error}; take the pictures again"))?;
        let mut pictures = Self {
            index: index.unwrap_or_default(),
            bytes: BTreeMap::new(),
        };
        if whole {
            let digests: BTreeSet<&String> = pictures
                .index
                .values()
                .map(|picture| &picture.digest)
                .collect();
            for digest in digests {
                let place = place(digest)
                    .ok_or_else(|| format!("{INDEX}: a digest in it names no picture"))?;
                // One that was removed is a text without a picture.
                if let Some(png) = bytes(files, &place).await? {
                    pictures.bytes.insert(digest.clone(), png.into());
                }
            }
        }
        Ok(pictures)
    }

    /// The bytes of the picture `digest` names, where the index `files` keep
    /// names it too: whoever asks chooses among its pictures, and names no
    /// file of their own.
    ///
    /// # Errors
    ///
    /// Why the index, or the picture, cannot be read.
    pub async fn png<F: Files>(files: &F, digest: &str) -> Result<Option<Vec<u8>>, String> {
        let kept = Self::read(files, false).await?;
        let mut named = kept.index.values();
        let named = named.find(|picture| picture.digest == digest);
        match named.and_then(|picture| place(&picture.digest)) {
            Some(place) => bytes(files, &place).await,
            None => Ok(None),
        }
    }

    /// The picture of the text of `key`.
    #[must_use]
    pub fn of(&self, key: &Key) -> Option<&Picture> {
        self.index.get(key.as_str())
    }

    /// How many texts have one.
    #[must_use]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Whether no text has one.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Keeps what was `taken` through `files`, the best of each text: one
    /// that shows it whole before one that does not, and the first of those.
    /// A text without one keeps the picture it had where not `every` page was
    /// visited, and has none otherwise. A picture no text has any longer is
    /// removed.
    ///
    /// # Errors
    ///
    /// Why a file cannot be read or written.
    pub async fn keep<F: Files>(files: &F, taken: Vec<Taken>, every: bool) -> Result<Self, String> {
        let before = Self::read(files, false).await?.index;
        let mut best: BTreeMap<Key, Taken> = BTreeMap::new();
        for picture in taken {
            let known = best.get(&picture.key);
            if known.is_none_or(|known| picture.whole && !known.whole) {
                best.insert(picture.key.clone(), picture);
            }
        }
        let mut kept = Self::default();
        if !every {
            kept.index.clone_from(&before);
        }
        for (key, taken) in best {
            let digest = Digest::of(&taken.png).hex();
            let path = format!("{SCREENS}/{digest}.png");
            put(files, &path, Some(&taken.png)).await?;
            let (page, whole) = (taken.page, taken.whole);
            let picture = Picture {
                digest,
                page,
                whole,
            };
            kept.index.insert(key.as_str().to_owned(), picture);
        }
        let index = serde_json::to_vec_pretty(&kept.index).unwrap_or_default();
        put(files, INDEX, Some(&[index.as_slice(), b"\n"].concat())).await?;
        let used: BTreeSet<&str> = kept
            .index
            .values()
            .map(|kept| kept.digest.as_str())
            .collect();
        for old in before
            .values()
            .filter(|old| !used.contains(old.digest.as_str()))
        {
            // The index is a file anybody edits: only a picture is removed.
            if let Some(path) = place(&old.digest) {
                put(files, &path, None).await?;
            }
        }
        Ok(kept)
    }
}

impl Screens for Pictures {
    fn screenshot(&self, key: &Key, _: &Locale) -> Option<Screenshot> {
        let picture = self.index.get(key.as_str())?;
        Some(Screenshot {
            digest: picture.digest.clone(),
            media_type: PNG.to_owned(),
            bytes: self.bytes.get(&picture.digest).cloned(),
        })
    }
}

/// The key of each number of the marked texts, as [`MARKS`] has them.
///
/// # Errors
///
/// That there are none, as no text was marked, or that they cannot be read.
pub async fn marks<F: Files>(files: &F) -> Result<Vec<Key>, String> {
    let marks = bytes(files, MARKS).await?;
    let marks = marks.ok_or_else(|| {
        "no text is marked; run `reef screenshots --mark`, and the app in the test language"
            .to_owned()
    })?;
    let marks: Vec<String> = serde_json::from_slice(&marks)
        .map_err(|error| format!("{MARKS}: {error}; run `reef screenshots --mark` again"))?;
    Ok(marks.into_iter().map(Key::new).collect())
}

#[cfg(test)]
mod tests;
