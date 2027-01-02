//! What the sign-in answers where it does not answer what was asked: each a
//! problem document with its code. A link that can no longer be used, a limit
//! passed and a request from another site are `lunarlight-signin`'s to
//! refuse, and are answered as it says.

use std::fmt;

use lunarlight_moth::{Answer, Answered};
use lunarlight_moth_auth::AuthRefusal;
use lunarlight_problem::Problem;
use lunarlight_signin::{SignInRefusal, Unmade};
use lunarlight_store::RecordError;

use crate::gate::Shut;
use crate::held;
use crate::invite::MOST_DAYS;

lunarlight_problem::codes! {
    index: "https://github.com/nightworksio/reef/blob/main/.docs/spec/sign-in.md",
    NOBODY = "REEF-AUTH-1" {
        status: 401,
        title: "Nobody is signed in",
        docs: "The request carries no session, or one of somebody who may no longer sign in."
    },
    UNOFFERED = "REEF-AUTH-2" {
        status: 404,
        title: "Not a way to sign in here",
        docs: "The project's `[editor] auth` does not offer the way the request asks for."
    },
    UNGOVERNED = "REEF-AUTH-3" {
        status: 403,
        title: "Not an admin of what the invite opens",
        docs: "An invite is made and revoked by an admin of every language it gives a role in, whom `reef.toml` names, and gives no role its maker does not hold."
    },
    UNMADE = "REEF-AUTH-4" {
        status: 422,
        title: "Not an invite",
        docs: "An invite has a name, at least one role the workflow has, each in every language or in one the project has, and a time it stands."
    },
    UNKNOWN = "REEF-AUTH-5" {
        status: 404,
        title: "No such invite",
        docs: "A request names an invite the project has, one the admin who asks may see."
    },
    UNKEPT = "REEF-AUTH-6" {
        status: 503,
        title: "The invites could not be read or written",
        docs: "The store the invites are kept in did not answer, or holds one that does not read."
    },
    STALE = "REEF-AUTH-7" {
        status: 401,
        title: "Signed in too long ago",
        docs: "An access key and a passkey outlive the session they are made in, so each is made within ten minutes of signing in."
    },
    UNKNOWN_PASSKEY = "REEF-AUTH-9" {
        status: 404,
        title: "No such passkey",
        docs: "A request names a passkey whoever is signed in has added."
    },
    NAMELESS = "REEF-AUTH-10" {
        status: 422,
        title: "Not a passkey to add",
        docs: "A passkey has a name of 1 to 100 characters, and one person has at most 20."
    },
    KEYLESS = "REEF-AUTH-8" {
        status: 422,
        title: "Not an access key",
        docs: "An access key has a name, a time it lasts, and uses that its maker may have, and nobody holds more of them than the limit."
    },
}

/// What a request that changes nothing came to.
const UNDONE: &str = "Nothing was done.";

/// That nobody is signed in.
pub(crate) fn nobody() -> Problem {
    Problem::new(
        NOBODY,
        "The request carries no session of somebody who may sign in.",
        UNDONE,
        "Sign in, and ask again.",
    )
}

/// That the project does not offer `way`.
pub(crate) fn unoffered(way: &str) -> Problem {
    Problem::new(
        UNOFFERED,
        format!("The project offers no sign-in by `{way}`."),
        UNDONE,
        format!("Sign in another way, or add `\"{way}\"` to `auth` in `[editor]`."),
    )
}

/// That who asks may not make or revoke the invite.
pub(crate) fn ungoverned() -> Problem {
    Problem::new(
        UNGOVERNED,
        "The invite gives a role that is not yours to give.",
        UNDONE,
        "Ask an admin of every language it is for, whom `reef.toml` names.",
    )
}

/// That what was asked for is no invite, as `why` says.
pub(crate) fn unmade(why: impl std::fmt::Display) -> Problem {
    Problem::new(
        UNMADE,
        format!("{why}."),
        UNDONE,
        format!(
            "Name who it is for, a role of the workflow in every language or in one of the \
             project's, and from 1 to {MOST_DAYS} days."
        ),
    )
}

/// That there is no such invite, or none who asks may see.
pub(crate) fn unknown() -> Problem {
    Problem::new(
        UNKNOWN,
        "The project has no such invite.",
        UNDONE,
        "Name one of the invites the list shows.",
    )
}

/// That whoever makes a key signed in too long ago.
pub(crate) fn stale() -> Problem {
    Problem::new(
        STALE,
        "You signed in too long ago to make what opens the editor longer than your session does.",
        UNDONE,
        "Sign in again, and do it within ten minutes.",
    )
}

/// That whoever asks has no such passkey.
pub(crate) fn unknown_passkey() -> Problem {
    Problem::new(
        UNKNOWN_PASSKEY,
        "You have no such passkey.",
        UNDONE,
        "Name one of the passkeys your list shows.",
    )
}

/// That a passkey has no name to tell it by, or its holder as many as they may.
pub(crate) fn nameless() -> Problem {
    Problem::new(
        NAMELESS,
        "The passkey has no name you would know it by, or a longer one than it may have.",
        UNDONE,
        "Call it after what holds it, such as your laptop, in a few words.",
    )
}

/// That whoever asks has as many passkeys as one person may.
pub(crate) fn too_many() -> Problem {
    Problem::new(
        NAMELESS,
        "You have as many passkeys as one person may.",
        UNDONE,
        "Remove one you no longer use, and add this one then.",
    )
}

/// That a key is not made, as `why` says.
pub(crate) fn keyless(why: Unmade) -> Problem {
    let (what, todo) = match why {
        Unmade::Name => (
            "The key has no name, or a longer one than a key may have.",
            "Call it after where you use it, such as your laptop, in a few words.".to_owned(),
        ),
        Unmade::Lasts => (
            "The key lasts for a time no key may.",
            format!("Have it last from 1 to {} days.", held::MOST_DAYS),
        ),
        Unmade::TooMany => (
            "You have as many keys as one person may.",
            "Revoke one you no longer use, and make this one then.".to_owned(),
        ),
        // Reef asks for no other use than its own.
        _ => (
            "The key may do something you may not.",
            "Leave that out, or ask an admin to make you a translator.".to_owned(),
        ),
    };
    Problem::new(KEYLESS, what, UNDONE, todo)
}

/// That the store failed. What it said is not repeated: it may quote a key.
fn unkept() -> Problem {
    Problem::new(
        UNKEPT,
        "The store did not answer, or holds an invite that does not read.",
        "What was asked may not have been done.",
        "Look at the invites, and ask again.",
    )
}

/// Why a request of the sign-in was not answered as it asked.
#[derive(Debug)]
#[non_exhaustive]
pub enum Refused {
    /// By `lunarlight-signin`.
    Auth(AuthRefusal),
    /// By the sign-in here.
    Problem(Problem),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auth(refusal) => refusal.fmt(f),
            Self::Problem(problem) => problem.fmt(f),
        }
    }
}

impl std::error::Error for Refused {}

impl Answer for Refused {
    fn answer(self) -> Answered {
        match self {
            Self::Auth(refusal) => refusal.answer(),
            Self::Problem(problem) => problem.answer(),
        }
    }
}

impl From<SignInRefusal> for Refused {
    fn from(refusal: SignInRefusal) -> Self {
        Self::Auth(refusal.into())
    }
}

impl From<Problem> for Refused {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}

impl From<RecordError> for Refused {
    fn from(_: RecordError) -> Self {
        Self::Problem(unkept())
    }
}

impl From<Shut> for Refused {
    fn from(shut: Shut) -> Self {
        match shut {
            Shut::Refused(refusal) => refusal.into(),
            Shut::Unkept(error) => error.into(),
        }
    }
}
