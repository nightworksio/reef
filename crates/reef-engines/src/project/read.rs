//! Reading what a run needs through the `Files` port.

use std::collections::BTreeMap;

use lunarlight_files::{Below, Files};
use reef_config::Config;
use reef_formats::{Format, Place};
use reef_memory::{Glossary, Memory, StyleGuide};
use reef_model::Locale;

use super::{Gathered, Instead, MEMORY_DIR, PLACELESS, Remembered, STYLE_DIR, Unread, saying};

/// The most bytes of one file that are read: more than any catalog, memory
/// or sidecar a project keeps by hand.
pub(super) const MOST: u64 = 64 << 20;

/// What reads a project's files, and keeps each catalog and sidecar as it
/// was read.
pub(super) struct Reader<'f, F> {
    files: &'f F,
    /// What some files hold in place of what `files` has of them.
    instead: Option<&'f Instead>,
    /// Each file read, by its path: nothing for one that is not there.
    pub(super) texts: BTreeMap<String, Option<String>>,
}

impl<'f, F: Files> Reader<'f, F> {
    pub(super) const fn new(files: &'f F) -> Self {
        Self {
            files,
            instead: None,
            texts: BTreeMap::new(),
        }
    }

    /// One that reads each file `instead` names as that has it.
    pub(super) const fn over(files: &'f F, instead: &'f Instead) -> Self {
        Self {
            files,
            instead: Some(instead),
            texts: BTreeMap::new(),
        }
    }

    /// The bytes of the file at `path`, or nothing where there is none.
    ///
    /// # Errors
    ///
    /// Why it cannot be read.
    async fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        match self.instead.and_then(|instead| instead.get(path)) {
            Some(held) => Ok(held.clone()),
            None => bytes(self.files, path).await,
        }
    }

    /// The text of the file at `path`, which a run cannot do without where
    /// it is there, or nothing where it is not.
    ///
    /// # Errors
    ///
    /// Why it cannot be read, or is no UTF-8 text.
    async fn required(&self, path: &str) -> Result<Option<String>, Unread> {
        let unread = |what: String| Unread {
            path: path.to_owned(),
            what,
        };
        let bytes = self.bytes(path).await.map_err(unread)?;
        bytes
            .map(|bytes| {
                String::from_utf8(bytes).map_err(|_| unread("it is not UTF-8 text".to_owned()))
            })
            .transpose()
    }

    /// The text of the file at `path`, or nothing where there is none.
    ///
    /// # Errors
    ///
    /// Why it cannot be read, or is no UTF-8 text.
    pub(super) async fn optional(&mut self, path: &str) -> Result<Option<String>, String> {
        if let Some(text) = self.texts.get(path) {
            return Ok(text.clone());
        }
        let text = self.bytes(path).await?;
        let text = text
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map_err(|_| "it is not UTF-8 text, which is all Reef writes".to_owned())
            })
            .transpose()?;
        self.texts.insert(path.to_owned(), text.clone());
        Ok(text)
    }

    /// The text of the catalog at `path`, which is there.
    ///
    /// # Errors
    ///
    /// Why it cannot be read, or that it is no longer there.
    pub(super) async fn catalog(&mut self, path: &str) -> Result<String, String> {
        self.optional(path)
            .await?
            .ok_or_else(|| "it is no longer there".to_owned())
    }

    /// `place` with what the files that `format` reads its file with hold. One
    /// that is not there is left for the format to name.
    ///
    /// # Errors
    ///
    /// Why one of them cannot be read.
    pub(super) async fn beside(
        &mut self,
        format: &dyn Format,
        mut place: Place,
    ) -> Result<Place, String> {
        for path in format.beside(&place) {
            let text = self.optional(&path).await;
            let text = text.map_err(|what| format!("it is read with `{path}`: {what}"))?;
            if let Some(text) = text {
                place.hold(path, text);
            }
        }
        Ok(place)
    }

    /// The glossary, and the style guide of each of `targets`, where the
    /// project keeps them, and where `remembered` says so the memory of each
    /// from the source language.
    pub(super) async fn material(
        &mut self,
        config: &Config,
        targets: &[&Locale],
        remembered: bool,
    ) -> Result<Gathered, Unread> {
        let glossary = match self.required(&config.glossary).await? {
            Some(text) => {
                Some(
                    Glossary::read(&config.glossary, &text).map_err(|errors| Unread {
                        path: config.glossary.clone(),
                        what: errors.to_string(),
                    })?,
                )
            }
            None => None,
        };
        let source = &config.project.source;
        let mut styles = BTreeMap::new();
        let mut memories = BTreeMap::new();
        for target in targets {
            let path = format!("{STYLE_DIR}/{target}.md");
            if let Some(text) = self.required(&path).await? {
                let style = StyleGuide::read(target, &path, &text).map_err(|errors| Unread {
                    path: path.clone(),
                    what: errors.to_string(),
                })?;
                styles.insert((*target).clone(), style);
            }
            if !remembered {
                continue;
            }
            let path = format!("{MEMORY_DIR}/{source}-{target}.jsonl");
            let before = self.required(&path).await?;
            let memory = Memory::read(
                source.clone(),
                (*target).clone(),
                &path,
                before.as_deref().unwrap_or_default(),
            );
            let memory = memory.map_err(|errors| Unread {
                path: path.clone(),
                what: errors.to_string(),
            })?;
            let remembered = Remembered {
                path,
                before: before.map(String::into_bytes),
                memory,
            };
            memories.insert((*target).clone(), remembered);
        }
        Ok(Gathered {
            glossary,
            styles,
            memories,
        })
    }
}

/// The bytes of the file at `path`, or nothing where there is none.
///
/// # Errors
///
/// Why it cannot be read.
pub(super) async fn bytes<F: Files>(files: &F, path: &str) -> Result<Option<Vec<u8>>, String> {
    let below = Below::new(path).map_err(saying(PLACELESS))?;
    files
        .read(&below, MOST)
        .await
        .map_err(saying("it cannot be read"))
}
