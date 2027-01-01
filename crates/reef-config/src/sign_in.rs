//! The ways to sign in to a deployed editor, and the providers some of them
//! ask who somebody is.

use lunarlight_gitconfig::Forge;
use lunarlight_oauth::vendors::forge::Instance;
use serde::Deserialize;

/// A way to sign in to a deployed editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SignIn {
    /// A link sent by email.
    MagicLink,
    /// A link made for one person.
    Invite,
    /// A passkey somebody added once they had signed in another way.
    Passkey,
    /// GitHub.
    Github,
    /// GitLab.
    Gitlab,
    /// Forgejo.
    Forgejo,
    /// Any provider that speaks OIDC.
    Oidc,
}

impl SignIn {
    /// Each that asks a provider who somebody is.
    pub const PROVIDED: [Self; 4] = [Self::Github, Self::Gitlab, Self::Forgejo, Self::Oidc];

    /// Its name in `[editor] auth`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::MagicLink => "magic-link",
            Self::Invite => "invite",
            Self::Passkey => "passkey",
            Self::Github => "github",
            Self::Gitlab => "gitlab",
            Self::Forgejo => "forgejo",
            Self::Oidc => "oidc",
        }
    }

    /// Whether it signs in whom `[editor.people]` names, each by their
    /// address: every way but an invite, which names its own person, and a
    /// passkey, which somebody has to be signed in to add.
    #[must_use]
    pub const fn by_address(self) -> bool {
        !matches!(self, Self::Invite | Self::Passkey)
    }

    /// The environment variable that holds the secret of the application at
    /// its provider, where it asks one. Each starts as Reef's own do, so that
    /// none is an engine's key ([`is_reserved`](crate::is_reserved)).
    #[must_use]
    pub const fn secret(self) -> Option<&'static str> {
        match self {
            Self::MagicLink | Self::Invite | Self::Passkey => None,
            Self::Github => Some("REEF_GITHUB_SECRET"),
            Self::Gitlab => Some("REEF_GITLAB_SECRET"),
            Self::Forgejo => Some("REEF_FORGEJO_SECRET"),
            Self::Oidc => Some("REEF_OIDC_SECRET"),
        }
    }
}

/// Who is asked who somebody is, and as which application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInProvider {
    /// The id the provider knows the editor by. Its secret is in the
    /// environment, as [`SignIn::secret`] names it.
    pub client_id: String,
    /// What the sign-in page calls it.
    pub name: String,
    /// Where it is.
    pub at: ProviderAt,
}

/// Where a provider is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderAt {
    /// A forge, on its public host or on one's own.
    Forge(Instance),
    /// An `OpenID` provider, by the issuer it names itself as.
    Issuer(String),
}

impl ProviderAt {
    /// Whether the project wrote where it is, as `reef.toml` does of a
    /// self-hosted one, which may be on the network the editor is on.
    #[must_use]
    pub fn own(&self) -> bool {
        match self {
            Self::Forge(instance) => *instance != Instance::public(instance.forge()),
            Self::Issuer(_) => true,
        }
    }
}

/// What `forge`'s public instance is called.
pub(crate) const fn brand(forge: Forge) -> &'static str {
    match forge {
        Forge::GitHub => "GitHub",
        Forge::GitLab => "GitLab",
        Forge::Forgejo => "Codeberg",
    }
}
