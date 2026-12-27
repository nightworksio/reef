//! What shows a text to a person: `[scan] hardcoded`, with its presets.
//!
//! The presets hold only what is certain to be read by a person. What may be
//! a name, an id or a value as well is left out: a finding that is wrong costs
//! more trust than one that is missed.

use lunarlight_glob::Glob;
use lunarlight_prose::{Kind, Thresholds, kind};
use reef_config::{Callee, Hardcoded, LoneWords};
use reef_model::Locale;

/// The attributes a person reads, or has read out, on any element or
/// component, whichever way it writes its words apart.
const ATTRIBUTES: &[&str] = &[
    "alt",
    "aria-description",
    "aria-label",
    "aria-placeholder",
    "aria-roledescription",
    "aria-valuetext",
    "caption",
    "data-bs-title",
    "data-confirm",
    "data-tooltip",
    "description",
    "error-message",
    "heading",
    "helper-text",
    "hint",
    "label",
    "placeholder",
    "subheading",
    "subtitle",
    "title",
    "tooltip",
    "wire:confirm",
];

/// The elements that hold code, what a person types, or the name of an icon.
const ELEMENTS: &[&str] = &[
    "code", "kbd", "mat-icon", "pre", "q-icon", "samp", "v-icon", "var",
];

/// Where a call shows a text: in which code, and with what imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum In {
    /// Anywhere.
    Any,
    /// JavaScript, TypeScript and a component of Vue.
    Script,
    /// PHP and Blade.
    Php,
    /// The same, in a file that imports a name that starts with this.
    Importing(&'static str),
}

/// What shows a text: as `[[scan.call]]` writes one, the text it is given, and
/// what else it has to be given.
type Shown = (&'static str, Slot, When);

/// An argument, or an attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// By its place.
    At(usize),
    /// By its name.
    Named(&'static str),
}

/// What an argument has to say for a call to show a text.
type When = Option<(Slot, &'static [&'static str])>;

/// The names an app flashes a message to a person under.
const FLASHED: &[&str] = &[
    "danger", "error", "info", "message", "notice", "status", "success", "warning",
];

/// The sections of a layout that are a text.
const SECTIONS: &[&str] = &[
    "description",
    "heading",
    "meta_description",
    "page-title",
    "page_title",
    "subtitle",
    "title",
];

const LARAVEL: &[Shown] = &[
    ("*.with", Slot::At(1), Some((Slot::At(0), FLASHED))),
    ("*.flash", Slot::At(1), Some((Slot::At(0), FLASHED))),
    ("Session::flash", Slot::At(1), Some((Slot::At(0), FLASHED))),
    ("*.withErrors", Slot::At(0), None),
    ("ValidationException::withMessages", Slot::At(0), None),
    ("@section", Slot::At(1), Some((Slot::At(0), SECTIONS))),
];

const NOTIFICATION: &[Shown] = &[
    ("*.action", Slot::At(0), None),
    ("*.greeting", Slot::At(0), None),
    ("*.line", Slot::At(0), None),
    ("*.salutation", Slot::At(0), None),
    ("*.subject", Slot::At(0), None),
];

const MAIL: &[Shown] = &[
    ("*.subject", Slot::At(0), None),
    ("Envelope", Slot::Named("subject"), None),
];

const FILAMENT: &[Shown] = &[
    ("*.addActionLabel", Slot::At(0), None),
    ("*.body", Slot::At(0), None),
    ("*.description", Slot::At(0), None),
    ("*.emptyStateDescription", Slot::At(0), None),
    ("*.emptyStateHeading", Slot::At(0), None),
    ("*.failureNotificationTitle", Slot::At(0), None),
    ("*.falseLabel", Slot::At(0), None),
    ("*.heading", Slot::At(0), None),
    ("*.helperText", Slot::At(0), None),
    ("*.hint", Slot::At(0), None),
    ("*.label", Slot::At(0), None),
    ("*.loadingMessage", Slot::At(0), None),
    ("*.modalCancelActionLabel", Slot::At(0), None),
    ("*.modalDescription", Slot::At(0), None),
    ("*.modalHeading", Slot::At(0), None),
    ("*.modalSubmitActionLabel", Slot::At(0), None),
    ("*.modelLabel", Slot::At(0), None),
    ("*.navigationLabel", Slot::At(0), None),
    ("*.noSearchResultsMessage", Slot::At(0), None),
    ("*.options", Slot::At(0), None),
    ("*.placeholder", Slot::At(0), None),
    ("*.pluralModelLabel", Slot::At(0), None),
    ("*.searchPrompt", Slot::At(0), None),
    ("*.searchingMessage", Slot::At(0), None),
    ("*.subheading", Slot::At(0), None),
    ("*.successNotificationTitle", Slot::At(0), None),
    ("*.title", Slot::At(0), None),
    ("*.tooltip", Slot::At(0), None),
    ("*.trueLabel", Slot::At(0), None),
    ("*.validationMessages", Slot::At(0), None),
    ("Fieldset::make", Slot::At(0), None),
    ("NavigationGroup::make", Slot::At(0), None),
    ("NavigationItem::make", Slot::At(0), None),
    ("Section::make", Slot::At(0), None),
    ("Stat::make", Slot::At(0), None),
    ("Step::make", Slot::At(0), None),
    ("Tab::make", Slot::At(0), None),
];

const SCRIPT: &[Shown] = &[
    ("alert", Slot::At(0), None),
    ("confirm", Slot::At(0), None),
    ("prompt", Slot::At(0), None),
    ("window.alert", Slot::At(0), None),
    ("window.confirm", Slot::At(0), None),
    ("window.prompt", Slot::At(0), None),
    ("toast", Slot::At(0), None),
    ("toast.error", Slot::At(0), None),
    ("toast.info", Slot::At(0), None),
    ("toast.loading", Slot::At(0), None),
    ("toast.message", Slot::At(0), None),
    ("toast.success", Slot::At(0), None),
    ("toast.warning", Slot::At(0), None),
];

const PAGE: &[Shown] = &[
    (
        "<input value>",
        Slot::Named("value"),
        Some((Slot::Named("type"), &["button", "reset", "submit"])),
    ),
    (
        "<meta content>",
        Slot::Named("content"),
        Some((Slot::Named("name"), &["description"])),
    ),
    (
        "<meta content>",
        Slot::Named("content"),
        Some((Slot::Named("property"), &["og:description", "og:title"])),
    ),
];

/// Every preset, with where it holds.
const PRESETS: &[(In, &[Shown])] = &[
    (In::Php, LARAVEL),
    (
        In::Importing("Illuminate\\Notifications\\Messages\\MailMessage"),
        NOTIFICATION,
    ),
    (In::Importing("Illuminate\\Mail\\Mailable"), MAIL),
    (In::Importing("Filament\\"), FILAMENT),
    (In::Script, SCRIPT),
    (In::Any, PAGE),
];

/// Something that shows a text it is called with.
#[derive(Debug, Clone)]
pub(crate) struct Shower {
    pub(crate) holds: In,
    pub(crate) callee: Callee,
    pub(crate) text: Slot,
    pub(crate) when: When,
}

/// What shows a text, and which texts are looked at.
#[derive(Debug, Clone)]
pub(crate) struct Showing {
    ignore: Vec<Glob>,
    attributes: Vec<String>,
    pub(crate) showers: Vec<Shower>,
    elements: Vec<String>,
    thresholds: Thresholds,
    lone_words: LoneWords,
    /// The languages of the project, as a directory may name them.
    languages: Vec<String>,
}

impl Showing {
    /// What `hardcoded` names, and the presets where it has them, in a project
    /// in `languages`.
    pub(crate) fn of(hardcoded: &Hardcoded, languages: &[&Locale]) -> Self {
        let presets = hardcoded.presets;
        let named = |preset: &[&str], own: &[String]| {
            let preset = preset.iter().filter(|_| presets);
            let own = own.iter().map(String::as_str);
            preset.copied().chain(own).map(plain).collect()
        };
        let preset = PRESETS.iter().filter(|_| presets);
        let preset = preset.flat_map(|(holds, calls)| calls.iter().map(move |call| (*holds, call)));
        let preset = preset.filter_map(|(holds, (name, text, when))| {
            Some(Shower {
                holds,
                callee: name.parse().ok()?,
                text: *text,
                when: *when,
            })
        });
        let own = hardcoded.calls.iter().map(|call| Shower {
            holds: In::Any,
            callee: call.callee.clone(),
            text: Slot::At(call.text),
            when: None,
        });
        // One too long to be read is longer than any path, and matches none.
        let ignore = hardcoded.ignore.iter();
        Self {
            ignore: ignore.filter_map(|glob| Glob::new(glob).ok()).collect(),
            attributes: named(ATTRIBUTES, &hardcoded.attributes),
            showers: preset.chain(own).collect(),
            elements: named(ELEMENTS, &hardcoded.ignore_elements),
            thresholds: Thresholds {
                least_letters: hardcoded.min_letters,
                least_words: hardcoded.min_words,
                least_letter_share: f64::from(hardcoded.min_letter_share) / 100.0,
            },
            lone_words: hardcoded.lone_words,
            languages: (languages.iter().filter(|_| presets))
                .map(|language| spelled(&language.to_string()))
                .collect(),
        }
    }

    /// Whether texts are looked for in the file at `path`. A file in a
    /// directory of one of the project's languages, as `mails/nl/paid.blade.php`,
    /// is a translation itself.
    pub(crate) fn reads(&self, path: &str) -> bool {
        let mut directories = path.split('/').rev().skip(1);
        !self.ignore.iter().any(|glob| glob.matches(path))
            && !directories.any(|name| self.languages.contains(&spelled(name)))
    }

    /// Whether `text` is one for a person.
    pub(crate) fn tells(&self, text: &str) -> bool {
        kind(text, &self.thresholds) == Kind::Prose
            && (self.lone_words == LoneWords::Any || !token(text))
    }

    /// Whether the attribute `name` shows its text.
    pub(crate) fn attribute(&self, name: &str) -> bool {
        self.attributes.contains(&plain(name))
    }

    /// Whether what is in the element `name` is no text to translate.
    pub(crate) fn passes(&self, name: &str) -> bool {
        self.elements.contains(&plain(name))
    }
}

/// The marks that stand beside a word in a sentence, and those of Markdown.
const MARKS: &str = ".,:;!?…()[]\"'“”„‘’‚«»‹›¿¡*_-–—、。，：；！？（）「」";

/// Whether `text` is one word that is not written as a text of one word is,
/// with a capital first: a unit, a key of the keyboard, a file's extension or a
/// value. A script without capitals tells nothing by them.
fn token(text: &str) -> bool {
    let mut words = text
        .split_whitespace()
        .filter(|word| word.contains(char::is_alphabetic));
    let (Some(word), None) = (words.next(), words.next()) else {
        return false;
    };
    // What a sentence puts beside a word is left out. `Ctrl+` is no word.
    let word = word.trim_matches(|character: char| MARKS.contains(character));
    let written = |character: char| character.is_alphabetic() || "-'’".contains(character);
    word.starts_with(char::is_lowercase)
        || (word.contains(char::is_uppercase) && !word.contains(char::is_lowercase))
        || !word.chars().all(written)
}

/// The tag of a language as every directory of it is compared: `pt_BR` is
/// `pt-br`.
fn spelled(tag: &str) -> String {
    tag.replace('_', "-").to_lowercase()
}

/// `name` in the one spelling all of its have: `helper-text` and `helperText`
/// are `helpertext`.
fn plain(name: &str) -> String {
    let characters = name.chars().filter(|character| *character != '-');
    characters.flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_written_as_a_call_is() {
        for (_, calls) in PRESETS {
            for (name, ..) in *calls {
                let callee: Callee = name.parse().unwrap();
                assert_eq!(callee.to_string(), *name);
            }
        }
    }
}
