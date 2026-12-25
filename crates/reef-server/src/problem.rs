//! What the server answers where it does not answer what was asked: each a
//! problem document with its code.

use lunarlight_problem::Problem;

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
        docs: "What a person saved was not written whole."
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

/// That the files at `paths` were not written.
pub(crate) fn unwritten(paths: &[String]) -> Problem {
    Problem::new(
        UNWRITTEN,
        format!("These files were not written: {}.", paths.join(", ")),
        "What was saved is in the files that were written, and not in these.",
        "Make the files writable, and save again.",
    )
}

/// That a push does not read, as `why` says.
pub(crate) fn unpushed(why: &impl std::fmt::Display) -> Problem {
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
