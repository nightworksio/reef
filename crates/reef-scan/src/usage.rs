//! What a scan finds: the places code uses a key.

use lunarlight_facts::Location;
use reef_config::Framework;
use reef_model::Key;

use crate::Pattern;

/// One place where code looks a key up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    /// The file, from the project's root, with `/` between its parts.
    pub file: String,
    /// The call, the directive or the element that holds the key: its bytes,
    /// line and column.
    pub at: Location,
    /// The framework whose key it is.
    pub framework: Framework,
    /// What is called, as the code calls it: `__`, `Lang::get`, `@lang`,
    /// `$t`, `i18n.t`, `<i18n-t keypath>`, `t!`.
    pub call: String,
    /// The key as the code writes it.
    pub key: Written,
    /// The keys of a catalog it may be: the written key with the namespace or
    /// prefix the code puts before it, as i18next's `useTranslation('ns')`
    /// does. A key of Laravel and of vue-i18n is the one target.
    pub targets: Vec<Pattern>,
    /// How sure the scan is that this is a key.
    pub confidence: Confidence,
    /// The function, class, component or view it is in.
    pub component: Option<String>,
    /// The names of the values it passes into the message.
    pub variables: Vec<String>,
    /// Whether `variables` are all it passes: false where the code builds the
    /// list, or a name in it, and for a framework this is not read of.
    pub whole: bool,
    /// Whether it hands its key to a helper of the project's own that may pass
    /// values the scan does not know.
    pub handed: bool,
    /// Whether it says what is shown where there is no text, as `t('a.b',
    /// 'Save')` does.
    pub fallback: bool,
}

impl Usage {
    /// Whether the key is built when the code runs.
    #[must_use]
    pub fn is_dynamic(&self) -> bool {
        !matches!(self.key, Written::Literal(_))
    }

    /// Whether the key is written out and looks like text rather than a name:
    /// it has a space, or no dot and no `::` to tell its file, as
    /// `__('Save changes')` and `__('Dashboard')`. Laravel looks those up in
    /// its JSON, whose keys are the source texts, and shows the key itself
    /// where there is none.
    #[must_use]
    pub fn is_text(&self) -> bool {
        let Written::Literal(key) = &self.key else {
            return false;
        };
        let name = |character: char| character.is_alphanumeric() || "_-.:".contains(character);
        let grouped = key.contains('.') || key.contains("::");
        let edge = |character: char| matches!(character, '.' | ':');
        let named = grouped && key.chars().all(name);
        !named || key.starts_with(edge) || key.ends_with(edge)
    }

    /// The usage as a translator or an engine is told it, where the key is
    /// written out.
    #[must_use]
    pub fn context(&self) -> Option<reef_model::Usage> {
        let target = self.targets.first()?.as_literal()?;
        Some(reef_model::Usage {
            key: Key::new(target),
            file: self.file.clone(),
            line: u32::try_from(self.at.position.line).unwrap_or(u32::MAX),
            call: self.call.clone(),
            component: self.component.clone(),
            variables: self.variables.clone(),
        })
    }
}

/// A key as code writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    /// Written out in full: `__('auth.failed')`.
    Literal(String),
    /// Built when the code runs, of parts that are written out:
    /// `__('errors.' . $code)` is `errors.*`.
    Pattern(Pattern),
    /// Built of nothing that is written out: `__($key)`.
    Unknown,
}

impl Written {
    /// The pattern of the keys it may be. An unknown key may be any.
    #[must_use]
    pub fn pattern(&self) -> Pattern {
        match self {
            Self::Literal(key) => Pattern::literal(key),
            Self::Pattern(pattern) => pattern.clone(),
            Self::Unknown => Pattern::parse("*"),
        }
    }
}

/// How sure a scan is of a usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Confidence {
    /// The key is built of nothing that is written out.
    Low,
    /// The key is built in part, is one of several, or the call has a name
    /// that other code may have too, such as `t`, in a file that names no
    /// framework.
    Medium,
    /// A known call with its key written out.
    High,
}

/// A text in code that has the shape of a key, outside any call that takes
/// one: `'calendar::days.' . $day` kept in a list, or a key handed to a
/// helper that looks it up. It counts as a use of the keys it may be, and
/// says nothing of whether they are missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The file.
    pub file: String,
    /// The text.
    pub at: Location,
    /// The key it may be: written out, or a pattern where the text is the
    /// start of one.
    pub key: Written,
}

impl Mention {
    /// The keys of a catalog it may be. A key that names something inside a
    /// file, `alerts.reason` or `tax::page.reason`, is also every key under
    /// it, as a helper may add to it. One that names only a file, as
    /// `tax::page` does, may be a view and is that key alone.
    #[must_use]
    pub fn covers(&self, key: &str) -> bool {
        match &self.key {
            Written::Literal(written) => {
                let inside = written.rsplit("::").next().unwrap_or(written).contains('.');
                key == written
                    || (inside
                        && key
                            .strip_prefix(written.as_str())
                            .is_some_and(|rest| rest.starts_with('.')))
            }
            written => written.pattern().matches(key),
        }
    }
}

/// A text code shows to a person as it is written there, where no translation
/// can reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    /// The file.
    pub file: String,
    /// The line it starts on, from 1.
    pub line: usize,
    /// What it says: its blanks each one space, and `…` for what the code
    /// puts in it.
    pub text: String,
}

/// Something in a file that could not be read, so its usages may be missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file.
    pub file: String,
    /// Where in the file.
    pub at: Location,
    /// What is wrong, in a word that stays the same.
    pub code: &'static str,
    /// What is wrong, in a sentence.
    pub message: String,
}

/// What a scan found in one file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scanned {
    /// The usages, in the order of the file.
    pub usages: Vec<Usage>,
    /// The keys the file holds messages for itself, in a component's
    /// `<i18n>` block.
    pub local: Vec<String>,
    /// The texts with the shape of a key outside a call that takes one.
    pub mentions: Vec<Mention>,
    /// The texts it shows that no call translates.
    pub phrases: Vec<Phrase>,
    /// What could not be read.
    pub problems: Vec<Problem>,
}
