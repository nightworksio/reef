//! Reading what a run needs through the `Files` port.

use std::collections::BTreeMap;

use lunarlight_files::{Below, Files};
use reef_config::Config;
use reef_memory::{Glossary, Memory, StyleGuide};
use reef_model::Locale;

use super::{Gathered, MEMORY_DIR, Note, PLACELESS, Remembered, STYLE_DIR, Unread, saying};

/// The most bytes of one file that are read: more than any catalog, memory
/// or sidecar a project keeps by hand.
pub(super) const MOST: u64 = 64 << 20;

/// What reads a project's files, and keeps each catalog and sidecar as it
/// was read.
pub(super) struct Reader<'f, F> {
    files: &'f F,
    /// Each file read, by its path: nothing for one that is not there.
    pub(super) texts: BTreeMap<String, Option<String>>,
}

impl<'f, F: Files> Reader<'f, F> {
    pub(super) const fn new(files: &'f F) -> Self {
        Self {
            files,
            texts: BTreeMap::new(),
        }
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
        let text = bytes(self.files, path).await?;
        let text = text
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map_err(|_| "it is not UTF-8 text, which is all Reef writes".to_owned())
            })
            .transpose()?;
        self.texts.insert(path.to_owned(), text.clone());
        Ok(text)
    }

    /// The text of the catalog at `path`, which is there: nothing, and a
    /// note, where it cannot be read.
    pub(super) async fn catalog(&mut self, path: &str, notes: &mut Vec<Note>) -> Option<String> {
        let what = match self.optional(path).await {
            Ok(Some(text)) => return Some(text),
            Ok(None) => "it is no longer there".to_owned(),
            Err(what) => what,
        };
        notes.push(Note {
            path: path.to_owned(),
            what,
        });
        None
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
        let glossary = match required(self.files, &config.glossary).await? {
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
            if let Some(text) = required(self.files, &path).await? {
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
            let before = required(self.files, &path).await?;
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

/// The text of the file at `path`, which a run cannot do without where it
/// is there, or nothing where it is not.
///
/// # Errors
///
/// Why it cannot be read, or is no UTF-8 text.
async fn required<F: Files>(files: &F, path: &str) -> Result<Option<String>, Unread> {
    let unread = |what: String| Unread {
        path: path.to_owned(),
        what,
    };
    let bytes = bytes(files, path).await.map_err(unread)?;
    bytes
        .map(|bytes| {
            String::from_utf8(bytes).map_err(|_| unread("it is not UTF-8 text".to_owned()))
        })
        .transpose()
}
