//! Which translation from beside a message a key takes up: what an engine
//! suggested, as somebody asked for it, or else the best the memory has.

use crate::api::{Context, Suggestion, Text};
use crate::draft::Draft;

impl Suggestion {
    /// The texts it is, where there are any: also of one that failed the
    /// checks, which is there to start from.
    #[must_use]
    pub fn texts(&self) -> Option<&[Text]> {
        match self {
            Self::Proposed { texts, .. } => Some(texts),
            Self::Failed { texts, .. } => texts.as_deref(),
            Self::Unasked => None,
        }
    }
}

/// Where the translation the key takes up is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Best {
    /// What an engine suggested.
    Suggested,
    /// The match of the memory at this place.
    Remembered(usize),
}

/// Where the translation `draft` takes up by the key is: the suggestion, or
/// the best match, that has a text for one of its fields.
#[must_use]
pub fn best(
    draft: &Draft,
    suggestion: Option<&Suggestion>,
    context: Option<&Context>,
) -> Option<Best> {
    let suggested = suggestion.and_then(Suggestion::texts);
    if suggested.is_some_and(|texts| draft.takes(texts)) {
        return Some(Best::Suggested);
    }
    let mut memory = context?.memory.iter();
    let at = memory.position(|found| draft.takes(&found.translation))?;
    Some(Best::Remembered(at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Remembered;
    use crate::draft::tests::{message, text};

    fn remembered(when: &str) -> Remembered {
        Remembered {
            score: 90,
            source: Vec::new(),
            translation: vec![text(when, "Dag")],
        }
    }

    #[test]
    fn the_key_takes_what_was_asked_for_before_what_was_remembered() {
        let draft = Draft::of(&message("1", &[""], None));
        let context = Context {
            memory: vec![remembered("one"), remembered("")],
            ..Context::default()
        };
        let proposed = |when: &str| Suggestion::Proposed {
            engine: "deepl".to_owned(),
            texts: vec![text(when, "Doei")],
            warnings: Vec::new(),
        };
        let failed = |texts| Suggestion::Failed {
            texts,
            problems: Vec::new(),
            silent: Vec::new(),
        };
        let best = |suggestion: Option<&Suggestion>| best(&draft, suggestion, Some(&context));
        let remembered = Some(Best::Remembered(1));
        assert_eq!(best(Some(&proposed(""))), Some(Best::Suggested));
        assert_eq!(
            best(Some(&failed(Some(vec![text("", "Doe")])))),
            Some(Best::Suggested)
        );
        // One there is no field for, one that failed with nothing, none asked.
        assert_eq!(best(Some(&proposed("one"))), remembered);
        assert_eq!(best(Some(&failed(None))), remembered);
        assert_eq!(best(Some(&Suggestion::Unasked)), remembered);
        assert_eq!(best(None), remembered);
        assert_eq!(super::best(&draft, None, None), None);
        assert_eq!(super::best(&draft, None, Some(&Context::default())), None);
    }
}
