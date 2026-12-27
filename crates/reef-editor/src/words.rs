//! How a state, a condition, a role and what the checks found are said to
//! somebody who is no developer.

use crate::api::{Act, Choice, Event, Found, Project, Somebody};
use crate::draft::Draft;
use crate::picked::Sum;
use crate::queue::CONFLICT;

/// `state` as a page writes it: `source_changed` as `source changed`.
#[must_use]
pub fn state(state: &str) -> String {
    state.replace(['_', '-'], " ")
}

/// How a state looks: `todo` for one that asks for a translation, `done` for
/// the last of its workflow, `apart` for a conflict and `way` for any on the
/// way. A state is always named beside it, so that no colour says anything
/// alone.
#[must_use]
pub fn tone(state: &str, states: &[String]) -> &'static str {
    if state == CONFLICT {
        "apart"
    } else if state == "missing" {
        "todo"
    } else if states.last().is_some_and(|last| last == state) {
        "done"
    } else {
        "way"
    }
}

/// When a text is shown, as the label of its field: a plural category by its
/// name, a count in words, and nothing for a text that always applies.
#[must_use]
pub fn condition(when: &str) -> String {
    let parts = when.split('&').filter(|part| !part.is_empty());
    let said: Vec<String> = parts.map(part).collect();
    said.join(", ")
}

/// One part of a condition.
fn part(part: &str) -> String {
    if let Some(category) = part.strip_prefix("ordinal:") {
        return format!("Order: {category}");
    }
    if let Some(count) = part.strip_prefix('=') {
        return format!("Exactly {count}");
    }
    if let Some((what, value)) = part.split_once('=') {
        return format!("{what}: {value}");
    }
    match part.split_once("..") {
        Some(("*", to)) => format!("Up to {to}"),
        Some((from, "*")) => format!("{from} and more"),
        Some((from, to)) => format!("{from} to {to}"),
        None => {
            let mut letters = part.chars();
            let first = letters.next().map(|first| first.to_ascii_uppercase());
            first.into_iter().chain(letters).collect()
        }
    }
}

/// The label of the text for `when` of a translation: its condition, or what
/// it is where it always applies.
#[must_use]
pub fn label(when: &str) -> String {
    if when.is_empty() {
        "Translation".to_owned()
    } else {
        condition(when)
    }
}

/// What the checks say in one sentence, for whoever does not see where each
/// is said. What they find in a text of `draft` nobody came to yet is that it
/// is still to write, and no mistake somebody made.
#[must_use]
pub fn summed(problems: &[Found], draft: &Draft) -> String {
    let (waiting, problems): (Vec<_>, Vec<_>) =
        problems.iter().partition(|found| draft.waits(&found.when));
    let blocking = problems.iter().filter(|found| found.blocks()).count();
    let warned = problems.len().saturating_sub(blocking);
    let counted = |count: usize, one: &str, more: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {more}")),
    };
    let blocking = counted(blocking, "problem to put right", "problems to put right");
    let warned = counted(warned, "warning", "warnings");
    let waiting = counted(waiting.len(), "text still to write", "texts still to write");
    let said = blocking.into_iter().chain(warned).chain(waiting);
    let said: Vec<String> = said.collect();
    if said.is_empty() {
        "The checks find nothing wrong.".to_owned()
    } else {
        format!("{}.", said.join(", "))
    }
}

/// The roles `somebody` holds, a line for each place they hold them in.
#[must_use]
pub fn roles(somebody: &Somebody) -> Vec<String> {
    let everywhere = Some(&somebody.roles).filter(|roles| !roles.is_empty());
    let everywhere = everywhere.map(|roles| format!("{} in every language", roles.join(", ")));
    let locales = somebody.locales.iter();
    let locales = locales.map(|(locale, roles)| format!("{} in {locale}", roles.join(", ")));
    let said: Vec<String> = everywhere.into_iter().chain(locales).collect();
    if said.is_empty() {
        vec!["no role in any language".to_owned()]
    } else {
        said
    }
}

/// How alike a remembered source is to the message's.
#[must_use]
pub fn alike(score: u8) -> String {
    if score >= 100 {
        "The same text".to_owned()
    } else {
        format!("{score}% alike")
    }
}

/// Who `by` is, as a record names them: a person by their id, an engine, or
/// Reef itself.
#[must_use]
pub fn whose(by: &str) -> String {
    match by.split_once(':') {
        Some(("person", id)) => id.to_owned(),
        Some(("engine", id)) => format!("the engine {id}"),
        _ if by == "reef" => "Reef".to_owned(),
        _ => by.to_owned(),
    }
}

/// What was done to a message, in one sentence.
#[must_use]
pub fn did(event: &Event) -> String {
    let (who, at) = (whose(&event.by), state(&event.state));
    if event.wrote {
        format!("{who} wrote it, and it was {at}")
    } else {
        format!("{who} moved it to {at}")
    }
}

/// A way to settle a conflict, by the state it names and who says so.
#[must_use]
pub fn choice(choice: &Choice) -> String {
    let named = state(&choice.state);
    match &choice.by {
        _ if choice.file => format!("{named}, as its file says"),
        Some(by) => format!("{named}, by {}", whose(by)),
        None => format!("{named}, and nobody is named for it"),
    }
}

/// What comes of `choice` that its state does not say: where it was made of
/// another text, the one there now is not taken for what was approved.
#[must_use]
pub const fn choice_means(choice: &Choice) -> Option<&'static str> {
    if choice.current {
        return None;
    }
    Some(
        "This was said of another text. The translation there now stays, and stands as a new one \
         that nobody looked at.",
    )
}

/// What came of `act` done with many messages.
#[must_use]
pub fn came(act: Act, sum: Sum) -> String {
    let did = match act {
        Act::Approve => "approved",
        Act::Outdated => "marked outdated",
    };
    let left = match sum.left {
        0 => return format!("{} {did}.", sum.done),
        1 => "1 was not, and is still selected".to_owned(),
        left => format!("{left} were not, and are still selected"),
    };
    format!("{} {did}. {left}: why is beside each.", sum.done)
}

/// How many messages are selected, and how many of them the list does not
/// show.
#[must_use]
pub fn picked(count: usize, unseen: usize) -> String {
    match unseen {
        0 => format!("{count} selected"),
        _ => format!("{count} selected, {unseen} of them not in this list"),
    }
}

/// What somebody typed that signing out discards: `drafts` of translations
/// and `comments` they began.
#[must_use]
pub fn unsaved(drafts: usize, comments: usize) -> String {
    let counted = |count: usize, one: &str, more: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {more}")),
    };
    let drafts = counted(drafts, "translation", "translations");
    let comments = counted(comments, "comment", "comments");
    let said: Vec<String> = drafts.into_iter().chain(comments).collect();
    format!("You typed {} and did not save it.", said.join(" and "))
}

/// The day of a time as a server writes it, `2026-12-26T10:00:00Z`.
#[must_use]
pub fn day(time: &str) -> &str {
    time.split_once('T').map_or(time, |(day, _)| day)
}

/// `locale` as a page names a language in `lang`: `pt_BR` as `pt-BR`.
#[must_use]
pub fn tag(locale: &str) -> String {
    locale.replace('_', "-")
}

/// The way `locale` is written: `rtl`, or `ltr` where the project does not
/// say.
#[must_use]
pub fn direction(project: Option<&Project>, locale: &str) -> String {
    let language = project.and_then(|project| project.language(locale));
    language.map_or_else(|| "ltr".to_owned(), |language| language.direction.clone())
}

#[cfg(test)]
mod tests;
