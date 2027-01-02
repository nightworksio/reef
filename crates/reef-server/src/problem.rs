//! What the server answers where it does not answer what was asked: each a
//! problem document with its code.

use lunarlight_problem::Problem;
use reef_config::Per;

lunarlight_problem::codes! {
    index: "https://github.com/nightworksio/reef/blob/main/.docs/spec/server.md",
    NOBODY = "REEF-SERVER-1" {
        status: 401,
        title: "Who asks is not known",
        docs: "A request reaches the API only through the sign-in, or `reef edit` on this machine."
    },
    UNLISTED = "REEF-SERVER-2" {
        status: 404,
        title: "No such language",
        docs: "A request names a language the project is translated into."
    },
    UNKNOWN = "REEF-SERVER-3" {
        status: 404,
        title: "No such message",
        docs: "A request names a message of a catalog the project places in that language."
    },
    UNREAD = "REEF-SERVER-4" {
        status: 500,
        title: "The project could not be read",
        docs: "The glossary, a style guide or a memory of the project does not read."
    },
    UNWRITTEN = "REEF-SERVER-5" {
        status: 500,
        title: "A file could not be written",
        docs: "A file of what a person saved could not be written, and so none was."
    },
    UNPUSHED = "REEF-SERVER-7" {
        status: 400,
        title: "The push does not read",
        docs: "A forge's push names its repository, its reference and the commit it moved to."
    },
    UNQUEUED = "REEF-SERVER-6" {
        status: 503,
        title: "The run could not be queued",
        docs: "A push's run is sent to a queue, which did not take it."
    },
    UNROUTED = "REEF-SERVER-8" {
        status: 400,
        title: "No such engine",
        docs: "A request names an engine `reef.toml` has, `tm-exact` or `human`, or none."
    },
    UNPERMITTED = "REEF-SERVER-9" {
        status: 403,
        title: "Not a translator of the language",
        docs: "The engines are asked for a language, and a translation into it is checked, for a translator of it, or a role that includes one."
    },
    SPENT = "REEF-SERVER-11" {
        status: 429,
        title: "The engines' budget is spent",
        docs: "The server holds every request that asks the engines to `[context.budget] tokens`, counted since it started, or over the day or the month its `per` says."
    },
    STORELESS = "REEF-SERVER-12" {
        status: 501,
        title: "No store",
        docs: "Comments and history are kept in the store, which a layer without one, as `reef edit` on this machine, has none of."
    },
    UNSAID = "REEF-SERVER-13" {
        status: 400,
        title: "Nothing said",
        docs: "A comment says something."
    },
    UNREVIEWED = "REEF-SERVER-15" {
        status: 403,
        title: "Not a reviewer of the language",
        docs: "A conflict is settled by a reviewer of its language, or a role that includes one."
    },
    UNCONFLICTED = "REEF-SERVER-16" {
        status: 404,
        title: "No such conflict",
        docs: "A conflict settled is one the conflicts of its language list."
    },
    UNSETTLED = "REEF-SERVER-17" {
        status: 403,
        title: "Not theirs to settle so",
        docs: "A conflict is settled as the workflow lets who settles it move a translation: its roles, and a move that needs someone else, hold there too."
    },
    RESETTLED = "REEF-SERVER-18" {
        status: 409,
        title: "It moved since",
        docs: "The record of the key, its source or its text changed since the conflict was read, or the choice is none of its choices, and nothing is written over."
    },
    UNTRUTHFUL = "REEF-SERVER-19" {
        status: 501,
        title: "Not served in this truth",
        docs: "A project whose truth is in a store, alone or beside its files, is served where there is one: by `reef serve`, and not by `reef edit`."
    },
    UNPICTURED = "REEF-SERVER-21" {
        status: 404,
        title: "No such picture",
        docs: "A request names a picture `reef screenshots` took, by the digest its index has it by."
    },
    UNFILLED = "REEF-SERVER-20" {
        status: 409,
        title: "The store holds no message yet",
        docs: "In `store` truth `reef import` puts a project's first messages in the store, and in `hybrid` truth `reef sync` does."
    },
    UNSTORED = "REEF-SERVER-14" {
        status: 503,
        title: "The store failed",
        docs: "The store did not answer, or what it holds does not read."
    },
    UNNAMED = "REEF-SERVER-10" {
        status: 400,
        title: "No message named",
        docs: "A translation again names each message it is of."
    },
}

/// Nothing is done.
const UNDONE: &str = "Nothing was done.";

/// That no admission named who sent the request.
pub(crate) fn nobody() -> Problem {
    Problem::new(
        NOBODY,
        "The request does not say who sent it.",
        UNDONE,
        "Sign in, or open the editor `reef edit` serves on this machine.",
    )
}

/// That `locale` is not a language the project is translated into.
pub(crate) fn unlisted(locale: &str) -> Problem {
    Problem::new(
        UNLISTED,
        format!("`{locale}` is not a language the project is translated into."),
        UNDONE,
        "Name one of the `locales` of reef.toml.",
    )
}

/// That the project has no message `key` in the catalog at `path`.
pub(crate) fn unknown(path: &str, key: &str) -> Problem {
    Problem::new(
        UNKNOWN,
        format!("The project has no message `{key}` in `{path}`."),
        UNDONE,
        "Name a message of a catalog the queue lists.",
    )
}

/// That the project could not be read, as `why` says.
pub(crate) fn unread(why: &impl std::fmt::Display) -> Problem {
    Problem::new(
        UNREAD,
        format!("The project could not be read: {why}."),
        UNDONE,
        "Put the file right, and ask again.",
    )
}

/// That the project's files could not be listed.
pub(crate) fn unlisted_files() -> Problem {
    Problem::new(
        UNREAD,
        "The project's files could not be listed.",
        UNDONE,
        "Ask again; where it stays so, whoever runs the server reads why in its log.",
    )
}

/// That the file at `path` was not written, and so none was.
pub(crate) fn unwritten(path: &str) -> Problem {
    Problem::new(
        UNWRITTEN,
        format!("`{path}` could not be written."),
        "Nothing was saved: every file is as it was.",
        "Make the files writable, and save again.",
    )
}

/// That a push does not read, as `why` says.
pub(crate) fn unpushed(why: impl std::fmt::Display) -> Problem {
    Problem::new(
        UNPUSHED,
        format!("The push does not read: {why}."),
        "The push is not translated.",
        "Send the push as the forge sends one.",
    )
}

/// That the queue did not take a push's run.
pub(crate) fn unqueued() -> Problem {
    Problem::new(
        UNQUEUED,
        "The queue did not take the run of a push.",
        "The push is not translated.",
        "Deliver the push again from the forge's settings of the hook.",
    )
}

/// That the queue did not take a job.
pub(crate) fn unjobbed() -> Problem {
    Problem::new(
        UNQUEUED,
        "The queue did not take the job.",
        "Nothing is translated.",
        "Ask again.",
    )
}

/// That the engine a request names is not one, as `why` says.
pub(crate) fn unrouted(why: impl std::fmt::Display) -> Problem {
    Problem::new(
        UNROUTED,
        why.to_string(),
        UNDONE,
        "Name an engine `reef.toml` has, or none.",
    )
}

/// That who asks holds no translator's role in `locale`.
pub(crate) fn unpermitted(locale: &reef_model::Locale) -> Problem {
    Problem::new(
        UNPERMITTED,
        format!("The engines are asked for `{locale}` for a translator of it."),
        UNDONE,
        "Ask an admin of the language for a translator's role in it.",
    )
}

/// That who asks for a check holds no translator's role in `locale`.
pub(crate) fn unchecked(locale: &reef_model::Locale) -> Problem {
    Problem::new(
        UNPERMITTED,
        format!("A translation into `{locale}` is checked for a translator of it."),
        UNDONE,
        "Ask an admin of the language for a translator's role in it.",
    )
}

/// That a translation again names no message.
pub(crate) fn unnamed() -> Problem {
    Problem::new(
        UNNAMED,
        "The request names no message to translate again.",
        UNDONE,
        "Name each message by the path of its catalog and its key.",
    )
}

/// That the budget for the engines is spent, which is counted over `per`.
pub(crate) fn spent(per: Per) -> Problem {
    let (over, todo) = match per {
        Per::Run => (
            "since the server started",
            "have an admin raise `tokens` in `[context.budget]` and start the server again",
        ),
        Per::Day => (
            "today",
            "go on tomorrow, or have an admin raise `tokens` in `[context.budget]`",
        ),
        Per::Month => (
            "this month",
            "go on next month, or have an admin raise `tokens` in `[context.budget]`",
        ),
    };
    Problem::new(
        SPENT,
        format!("The tokens of `[context.budget]` are spent, counted over every request {over}."),
        "No engine is asked.",
        format!("Translate it yourself, or {todo}."),
    )
}

/// That the server keeps no store.
pub(crate) fn storeless() -> Problem {
    Problem::new(
        STORELESS,
        "Comments and history are kept in the store, and this server has none.",
        UNDONE,
        "Serve the project where `[store] backend` names a store: the container or a Worker.",
    )
}

/// That a comment says nothing.
pub(crate) fn unsaid() -> Problem {
    Problem::new(
        UNSAID,
        "The comment says nothing.",
        UNDONE,
        "Write what you have to say of the message.",
    )
}

/// That the store failed.
pub(crate) fn unstored() -> Problem {
    Problem::new(
        UNSTORED,
        "The store did not answer, or what it holds does not read.",
        UNDONE,
        "Ask again; where it fails again, see to the store.",
    )
}

/// That the store was handed a comment, and did not say whether it kept it.
pub(crate) fn unanswered() -> Problem {
    Problem::new(
        UNSTORED,
        "The store did not say whether it kept the comment.",
        "The comment may be there.",
        "Read the comments again, and send it only where it is not among them.",
    )
}

/// That who asks holds no reviewer's role in `locale`.
pub(crate) fn unreviewed(locale: &reef_model::Locale) -> Problem {
    Problem::new(
        UNREVIEWED,
        format!("A conflict in `{locale}` is settled by a reviewer of it."),
        UNDONE,
        "Ask a reviewer of the language to settle it.",
    )
}

/// That `key` of the catalog at `path` is in no conflict.
pub(crate) fn unconflicted(path: &str, key: &str) -> Problem {
    Problem::new(
        UNCONFLICTED,
        format!("`{key}` in `{path}` is in no conflict."),
        UNDONE,
        "Name a key the conflicts of its language list.",
    )
}

/// That the workflow does not let who settles `key` settle it so, as
/// `refusal` says.
pub(crate) fn unsettled(key: &str, refusal: &reef_workflow::Refusal) -> Problem {
    let said = refusal.to_string();
    let why = said.split_once("; ").map_or(said.as_str(), |(why, _)| why);
    Problem::new(
        UNSETTLED,
        format!("`{key}` is not settled so: {why}."),
        UNDONE,
        "Make another choice, or ask someone the workflow lets make this one.",
    )
}

/// That the record of `key` moved since its conflict was read.
pub(crate) fn resettled(key: &str) -> Problem {
    Problem::new(
        RESETTLED,
        format!("`{key}` changed since its conflict was read."),
        "Nothing was written over.",
        "Read its conflict again, and choose from what it is now.",
    )
}

/// That the record of the catalog at `path` could not be read or written.
pub(crate) fn unrecorded(path: &str) -> Problem {
    Problem::new(
        UNWRITTEN,
        format!("The record of `{path}` could not be read or written."),
        "Nothing was written: the record is as it was.",
        "Make the record readable and writable, and settle it again.",
    )
}

/// That the project's truth is in a store, and this server has none.
pub(crate) fn untruthful() -> Problem {
    Problem::new(
        UNTRUTHFUL,
        "The project's messages are in a store, and this server has none.",
        UNDONE,
        "Serve the project with `reef serve`, which has one, or set `truth = \"files\"`.",
    )
}

/// That the store holds none of the project's messages, which `fill` puts
/// there.
pub(crate) fn unfilled(fill: &str) -> Problem {
    Problem::new(
        UNFILLED,
        "The store holds none of the project's messages yet, so there is nothing to show.",
        UNDONE,
        format!("Run `{fill}` where the project is checked out, with the store this server has."),
    )
}

/// That the store holds none of the project's messages yet, which this server
/// puts there itself every so many `minutes`.
pub(crate) fn unsynced(minutes: u16) -> Problem {
    let every = match minutes {
        1 => "minute".to_owned(),
        more => format!("{more} minutes"),
    };
    Problem::new(
        UNFILLED,
        "The store holds none of the project's messages yet, so there is nothing to show.",
        UNDONE,
        format!(
            "Reef puts them there by itself, every {every}: wait for that. Where it \
             stays so, whoever runs the server reads why in its log."
        ),
    )
}

/// That the project keeps no picture of the digest a request names.
pub(crate) fn unpictured() -> Problem {
    Problem::new(
        UNPICTURED,
        "The project keeps no such picture.",
        UNDONE,
        "Read the message again: its picture may have been taken anew.",
    )
}

/// That the store failed, whatever it says of it: that is its host's to read.
pub(crate) fn failed<E>(_: E) -> Problem {
    unstored()
}

/// That the store was handed an edit, and did not say that it took it.
pub(crate) fn unsaved() -> Problem {
    Problem::new(
        UNSTORED,
        "The store did not say that it took the edit.",
        "It may be made, or its text alone, which nobody approved then.",
        "Read the message again, and make the edit only where it is not there.",
    )
}
