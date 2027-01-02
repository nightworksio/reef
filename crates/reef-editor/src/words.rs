//! How a state, a condition, a role and what the checks found are said to
//! somebody who is no developer.

use std::collections::BTreeMap;

use crate::access::{Key, Keyless};
use crate::api::{Act, Choice, Event, Found, Project, Side, Somebody, Which};
use crate::draft::Draft;
use crate::invites::{Barred, Invite};
use crate::passkeys::{Passkey, Without};
use crate::picked::Sum;
use crate::queue::CONFLICT;
use crate::sides::Mark;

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
    held(&somebody.roles, &somebody.locales, str::to_owned)
}

/// The same of `everywhere`, held in every language, and `locales`, each held
/// in one that is `called` so.
#[must_use]
pub fn held(
    everywhere: &[String],
    locales: &BTreeMap<String, Vec<String>>,
    called: impl Fn(&str) -> String,
) -> Vec<String> {
    let everywhere = Some(everywhere).filter(|roles| !roles.is_empty());
    let everywhere = everywhere.map(|roles| format!("{} in every language", roles.join(", ")));
    let locales = locales.iter();
    let locales =
        locales.map(|(locale, roles)| format!("{} in {}", roles.join(", "), called(locale)));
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

/// What the id of whoever an invite let in begins with.
const INVITED: &str = "invite-";

/// How much of such an id tells two people apart who have no name.
const TOLD: usize = 4;

/// What somebody with the id `id` is called: their `name`, where the server
/// knows one; else their id, which is a name unless an invite gave it. Of an
/// invite that is gone, or could not be read, it is said that there was one.
#[must_use]
pub fn person(id: &str, name: Option<&str>) -> String {
    match (name, id.strip_prefix(INVITED)) {
        (Some(name), _) => name.to_owned(),
        (None, Some(drawn)) => {
            let drawn: String = drawn.chars().take(TOLD).collect();
            format!("somebody who was invited ({drawn})")
        }
        (None, None) => id.to_owned(),
    }
}

/// What `somebody` is called.
#[must_use]
pub fn called(somebody: &Somebody) -> String {
    person(&somebody.id, somebody.name.as_deref())
}

/// Who `by` is, as a record names them: a person, who may have a `name`, an
/// engine, or Reef itself.
#[must_use]
pub fn whose(by: &str, name: Option<&str>) -> String {
    match by.split_once(':') {
        Some(("person", id)) => person(id, name),
        Some(("engine", id)) => format!("the engine {id}"),
        _ if by == "reef" => "Reef".to_owned(),
        _ => by.to_owned(),
    }
}

/// What was done to a message, in one sentence.
#[must_use]
pub fn did(event: &Event) -> String {
    let who = whose(&event.by, event.name.as_deref());
    let at = state(&event.state);
    if event.wrote {
        format!("{who} wrote it, and it was {at}")
    } else {
        format!("{who} moved it to {at}")
    }
}

/// A way to settle a conflict, by the state it names and who says so.
#[must_use]
pub fn choice(choice: &Choice) -> String {
    if choice.file {
        return format!("{}, as its file says", state(&choice.state));
    }
    moved(&choice.state, choice.by.as_deref(), choice.name.as_deref())
}

/// Where something stands, and `by` whom, who may have a `name`.
fn moved(at: &str, by: Option<&str>, name: Option<&str>) -> String {
    let at = state(at);
    by.map_or_else(
        || format!("{at}, and nobody is named for it"),
        |by| format!("{at}, by {}", whose(by, name)),
    )
}

/// Which side of a conflict it is.
#[must_use]
pub const fn side(which: Which) -> &'static str {
    match which {
        Which::Base => "Before either changed it",
        Which::File => "In the project's files",
        Which::Store => "In this editor",
    }
}

/// Where the translation of `side` stands, and who says so.
#[must_use]
pub fn stood(side: &Side) -> String {
    side.state.as_deref().map_or_else(
        || "Nobody is known to have looked at it".to_owned(),
        |state| moved(state, side.by.as_deref(), side.name.as_deref()),
    )
}

/// What the button that takes `side` says.
#[must_use]
pub const fn take(side: &Side) -> &'static str {
    match side.side {
        _ if side.texts.is_none() => "Take the translation out",
        Which::Base => "Go back to this",
        Which::File => "Keep the files' version",
        Which::Store => "Keep the editor's version",
    }
}

/// What `side` is without a text.
#[must_use]
pub const fn gone(side: &Side) -> &'static str {
    match side.side {
        Which::Base => "It had no translation yet.",
        Which::File | Which::Store => {
            "The translation was taken out here. Choosing this takes it out of the other side too."
        }
    }
}

/// What was done to a text, in a word or two.
#[must_use]
pub const fn mark(mark: Mark) -> &'static str {
    match mark {
        Mark::Same => "as before",
        Mark::Changed => "changed",
        Mark::Added => "new",
        Mark::Gone => "taken out",
    }
}

/// What becomes of a conflict that was settled as `which`, where the editor
/// `waits` for the next sync to have it, or has it now.
#[must_use]
pub const fn settled(which: Which, waits: bool) -> &'static str {
    match which {
        Which::File if waits => {
            "Settled: the files' version is kept. This editor still shows its own until the next \
             `reef sync` brings the files' over. Leave the message as it is until then: a change \
             made here before that puts it in conflict again."
        }
        Which::File => {
            "Settled: the files' version is kept, and is here now. The files say where \
             it stands once the next `reef sync` ran."
        }
        Which::Base => {
            "Settled: it is as it was before either changed it. The files have it once the next \
             `reef sync` ran."
        }
        Which::Store => {
            "Settled: the editor's version is kept. The files have it once the next `reef sync` \
             ran."
        }
    }
}

/// `count` of messages, in words.
fn messages(count: usize) -> String {
    match count {
        1 => "1 message".to_owned(),
        _ => format!("{count} messages"),
    }
}

/// The question whether `count` messages are translated again.
#[must_use]
pub fn again(count: usize) -> String {
    format!("Translate {} again?", messages(count))
}

/// That `kept` of those selected are not asked for, where any are.
#[must_use]
pub fn unasked(kept: usize) -> Option<String> {
    let (are, their) = match kept {
        0 => return None,
        1 => ("is", "its"),
        _ => ("are", "their"),
    };
    Some(format!(
        "{} of those selected {are} not asked for: an engine's translation may not take {their} \
         place.",
        messages(kept)
    ))
}

/// That `count` messages are queued to be translated again, and not that they
/// are.
#[must_use]
pub fn queued(count: usize) -> String {
    let (are, each) = match count {
        1 => ("is", "It changes"),
        _ => ("are", "Each changes"),
    };
    format!(
        "{} {are} queued to be translated again. {each} once an engine answered and the checks \
         passed. Read the list again to see.",
        messages(count)
    )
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

/// Who made `invite`.
#[must_use]
pub fn maker(invite: &Invite) -> String {
    if invite.host {
        "whoever runs Reef here".to_owned()
    } else {
        person(&invite.by, None)
    }
}

/// Whether `invite` stands, in a word or three.
#[must_use]
pub const fn stands(invite: &Invite) -> &'static str {
    if invite.revoked.is_some() {
        "Revoked"
    } else if invite.stands {
        "Stands"
    } else {
        "Stands no more"
    }
}

/// Why `invite` stands no more, where nobody revoked it.
#[must_use]
pub const fn ended(invite: &Invite) -> Option<&'static str> {
    if invite.stands || invite.revoked.is_some() {
        return None;
    }
    Some("Its time is up, or whoever made it may no longer give what it gives.")
}

/// What came of revoking the invite of `name`.
#[must_use]
pub fn revoked(name: &str) -> String {
    format!("The invite of {name} is revoked. It lets nobody in from now on.")
}

/// That the invite of `name` is made.
#[must_use]
pub fn made(name: &str) -> String {
    format!("The invite of {name} is made.")
}

/// Why somebody has no page of invites, and what to do.
#[must_use]
pub const fn barred(barred: Barred) -> [&'static str; 2] {
    match barred {
        Barred::Here => [
            "There is nobody to invite here: Reef serves this machine alone, and nobody signs in.",
            "Invites are made where the project is served to others, with `reef serve`.",
        ],
        Barred::Unoffered => [
            "This project lets nobody in by an invite.",
            "Whoever looks after it can add `invite` to `auth` in `reef.toml`.",
        ],
        Barred::Theirs => [
            "You may not invite anybody.",
            "Only an admin whom the project's `reef.toml` names does, and nobody who was invited \
             themselves. Ask one of them.",
        ],
    }
}

/// What a key that may do `one` lets an assistant do, as a box to tick says it.
#[must_use]
pub fn lets(one: &str) -> String {
    match one {
        "add" => "Add texts that are not there yet".to_owned(),
        "translate" => "Have the project's engines translate, which may cost money".to_owned(),
        other => other.to_owned(),
    }
}

/// What a key with `uses` may do, in a sentence.
#[must_use]
pub fn uses(uses: &[String]) -> String {
    let said = uses.iter().map(|one| match one.as_str() {
        "read" => "find and check texts",
        "add" => "add new ones",
        "translate" => "have them translated",
        other => other,
    });
    let said: Vec<&str> = said.collect();
    match said.split_last() {
        Some((last, before)) if !before.is_empty() => {
            format!("May {}, and {last}.", before.join(", "))
        }
        _ => format!("May {}.", said.concat()),
    }
}

/// Whether `key` opens anything, in a word or two.
#[must_use]
pub const fn opens(key: &Key) -> &'static str {
    if key.stands { "Works" } else { "Works no more" }
}

/// Why `key` opens nothing any more, where it does not.
#[must_use]
pub fn lapsed(key: &Key) -> Option<&'static str> {
    (!key.stands).then_some(
        "Its time is up, you signed out everywhere, or the way you signed in is no longer offered.",
    )
}

/// That the key called `name` is made.
#[must_use]
pub fn keyed(name: &str) -> String {
    format!("The key {name} is made.")
}

/// What came of revoking the key called `name`.
#[must_use]
pub fn unkeyed(name: &str) -> String {
    format!("The key {name} is revoked. It opens nothing from now on.")
}

/// Why somebody has no page of access keys, and what to do.
#[must_use]
pub const fn keyless(why: Keyless) -> [&'static str; 2] {
    match why {
        Keyless::Here => [
            "There are no keys here: Reef serves this machine alone, and nobody signs in.",
            "An assistant on this machine uses `reef mcp`, which needs none.",
        ],
        Keyless::Unserved => [
            "This project lets no assistant in over the network.",
            "Whoever looks after it can set `http = true` under `[mcp]` in `reef.toml`.",
        ],
    }
}

/// Where `passkey` is.
#[must_use]
pub const fn synced(passkey: &Passkey) -> &'static str {
    if passkey.synced {
        "On your other devices too, where they share a password manager."
    } else {
        "On one device alone."
    }
}

/// That the passkey called `name` is added.
#[must_use]
pub fn passkeyed(name: &str) -> String {
    format!("The passkey {name} is added. You can sign in with it from now on.")
}

/// What came of removing the passkey called `name`.
#[must_use]
pub fn unpasskeyed(name: &str) -> String {
    format!("The passkey {name} is removed. It signs nobody in from now on.")
}

/// Why somebody has no page of passkeys, and what to do.
#[must_use]
pub const fn passkeyless(why: Without) -> [&'static str; 2] {
    match why {
        Without::Here => [
            "There are no passkeys here: Reef serves this machine alone, and nobody signs in.",
            "An editor that others reach has them, where its project offers them.",
        ],
        Without::Unoffered => [
            "This project signs nobody in by a passkey.",
            "Whoever looks after it can add `\"passkey\"` to `auth` under `[editor]` in `reef.toml`.",
        ],
    }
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

/// Why a provider signed nobody in, and what to do, by the word the sign-in
/// says it in.
#[must_use]
pub fn turned(refused: &str) -> [&'static str; 2] {
    match refused {
        "nobody" => [
            "Nobody may sign in here with that account.",
            "Sign in with one whose own address, verified there, is the one you are known by \
             here, or ask an admin.",
        ],
        "denied" => [
            "The provider did not sign you in.",
            "Try again, and allow it to tell who you are.",
        ],
        "again" => [
            "That sign-in is over, or was begun in another browser.",
            "Sign in once more.",
        ],
        "often" => [
            "Too many sign-ins were begun from where you are.",
            "Wait a minute, and sign in once more.",
        ],
        "provider" => [
            "The provider could not be asked who you are.",
            "Try again in a moment, or sign in another way.",
        ],
        _ => [
            "You could not be signed in.",
            "Try again in a moment. If it stays so, ask whoever runs this editor.",
        ],
    }
}

#[cfg(test)]
mod tests;
