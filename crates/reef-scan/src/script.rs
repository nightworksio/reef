//! JavaScript, TypeScript and components of Vue, for vue-i18n and i18next.

use lunarlight_facts::Facts;
use lunarlight_facts::script::{self, Dialect};
use reef_config::Framework;

use crate::read::Reader;
use crate::{Language, Scanned, Settings, phrases, sfc};

/// The calls that set up a framework, and say a file uses one.
const SETUPS: [&str; 4] = ["useI18n", "useTranslation", "withTranslation", "getFixedT"];

/// The usages of the file at `path`, whose text is `text`.
pub(crate) fn read(settings: &Settings, path: &str, text: &str, dialect: Dialect) -> Scanned {
    let facts = script::read(text, dialect);
    let framework = framework(settings, path, dialect, &facts);
    let mut reader = Reader::new(path, settings.calls(&[framework]));
    reader.evidence = evidence(&facts);
    if dialect == Dialect::Vue {
        let name = path.rsplit('/').next().unwrap_or(path);
        reader.component = name.strip_suffix(".vue").map(str::to_owned);
        if framework == Framework::VueI18n {
            sfc::read(&mut reader, text);
        }
    }
    reader.read(text, &facts);
    reader.found.phrases = phrases::of(settings, path, Language::Script(dialect), text, &facts);
    reader.found
}

/// The framework a file is read for, of those the project uses: the one it
/// imports from, or else vue-i18n in a component of Vue and i18next in JSX.
/// Where neither says, the first the project names.
fn framework(settings: &Settings, path: &str, dialect: Dialect, facts: &Facts) -> Framework {
    let usable = [Framework::VueI18n, Framework::I18next];
    let used: Vec<Framework> = (settings.frameworks().iter())
        .filter(|framework| usable.contains(framework))
        .copied()
        .collect();
    let from = |name: &str| {
        let modules = facts
            .imports
            .iter()
            .filter_map(|import| import.from.as_deref());
        modules.into_iter().any(|module| module.contains(name))
    };
    let named = if from("i18next") {
        Some(Framework::I18next)
    } else if from("vue-i18n") || from("nuxtjs/i18n") || dialect == Dialect::Vue {
        Some(Framework::VueI18n)
    } else if path.ends_with('x') {
        Some(Framework::I18next)
    } else {
        None
    };
    named
        .filter(|framework| used.contains(framework))
        .or_else(|| used.first().copied())
        .unwrap_or(Framework::VueI18n)
}

/// Whether a file says it uses a framework: it imports from a module whose
/// name says `i18n`, or it sets one up.
fn evidence(facts: &Facts) -> bool {
    let imports = facts
        .imports
        .iter()
        .filter_map(|import| import.from.as_deref());
    let mut calls = facts.calls.iter().filter_map(|call| call.name.as_deref());
    // `i18next` says `i18n` too.
    imports.into_iter().any(|module| module.contains("i18n"))
        || calls.any(|name| SETUPS.contains(&name))
}
