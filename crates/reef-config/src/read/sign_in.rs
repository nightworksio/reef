//! `[editor.github]`, `[editor.gitlab]`, `[editor.forgejo]` and
//! `[editor.oidc]`: who is asked who somebody is.

use std::collections::BTreeMap;

use lunarlight_gitconfig::Forge;
use lunarlight_http::{Base, Plain};
use lunarlight_oauth::vendors::forge::Instance;

use super::Reader;
use crate::file::{ForgeClient, OidcClient};
use crate::sign_in::{ProviderAt, SignIn, SignInProvider, brand};

/// The most characters of the name a provider goes by on the sign-in page.
const MOST_NAME: usize = 64;

impl Reader<'_> {
    /// The providers people sign in at: one for each way of `auth` that asks
    /// one, and none besides.
    pub(super) fn providers(
        &mut self,
        forges: [(SignIn, Option<ForgeClient>); 3],
        oidc: Option<OidcClient>,
        auth: &[SignIn],
    ) -> BTreeMap<SignIn, SignInProvider> {
        let mut providers = BTreeMap::new();
        for (way, written) in forges {
            let forge = match way {
                SignIn::Gitlab => Forge::GitLab,
                SignIn::Forgejo => Forge::Forgejo,
                _ => Forge::GitHub,
            };
            if let Some(written) = written {
                let confirms = written.confirms_email;
                let instance = self.instance(way, forge, written.url.as_deref(), confirms);
                let preset = if written.url.is_some() {
                    host(instance.base())
                } else {
                    brand(forge).to_owned()
                };
                let at = ProviderAt::Forge(instance);
                let named = (written.client_id, written.name.unwrap_or(preset));
                providers.insert(way, self.provider(way, named, at));
            }
        }
        if let Some(written) = oidc {
            let preset = self.issuer(&written.issuer);
            let name = written.name.unwrap_or(preset);
            let at = ProviderAt::Issuer(written.issuer);
            let provider = self.provider(SignIn::Oidc, (written.client_id, name), at);
            providers.insert(SignIn::Oidc, provider);
        }
        for (index, way) in auth.iter().enumerate() {
            let name = way.name();
            if *way == SignIn::Passkey && auth.iter().all(|way| *way == SignIn::Passkey) {
                self.wrong(
                    &format!("editor/auth/{index}"),
                    "a passkey is added by whoever is signed in, and nobody can be",
                    "add another way beside it, such as `\"magic-link\"` or `\"invite\"`",
                );
            }
            if way.secret().is_some() && !providers.contains_key(way) {
                self.wrong(
                    &format!("editor/auth/{index}"),
                    format!("nothing says which application `{name}` signs people in to"),
                    format!("add an `[editor.{name}]` with its `client_id`"),
                );
            }
        }
        for way in providers.keys().filter(|way| !auth.contains(way)) {
            let name = way.name();
            self.wrong(
                &format!("editor/{name}"),
                format!("`auth` does not offer `{name}`, so nobody signs in there"),
                format!("add `\"{name}\"` to `auth` in `[editor]`, or remove `[editor.{name}]`"),
            );
        }
        providers
    }

    /// The provider of `way` at `at`, by its client's id and its name.
    fn provider(
        &mut self,
        way: SignIn,
        (client_id, name): (String, String),
        at: ProviderAt,
    ) -> SignInProvider {
        let here = format!("editor/{}", way.name());
        if client_id.is_empty() || !client_id.bytes().all(|byte| byte.is_ascii_graphic()) {
            self.wrong(
                &format!("{here}/client_id"),
                "`client_id` is not the id of an application",
                "write the one the provider shows beside the application's secret",
            );
        }
        let long = name.chars().count() > MOST_NAME;
        if name.trim().is_empty() || long || name.contains(char::is_control) {
            self.wrong(
                &format!("{here}/name"),
                "`name` is nothing the sign-in page can show",
                format!("write up to {MOST_NAME} characters, such as `Example`"),
            );
        }
        SignInProvider {
            client_id,
            name,
            at,
        }
    }

    /// The instance of `forge` at `url`, or its public one where there is
    /// none. What is wrong with an address is said without it: it may hold a
    /// login.
    ///
    /// One of one's own is taken where the project says it `confirms` each
    /// address: a forge set up to confirm none marks every one as verified, and
    /// whoever may register there would sign in as anybody.
    fn instance(
        &mut self,
        way: SignIn,
        forge: Forge,
        url: Option<&str>,
        confirms: bool,
    ) -> Instance {
        let public = Instance::public(forge);
        let Some(url) = url else {
            return public;
        };
        let path = format!("editor/{}/url", way.name());
        let fix = "write the root of its pages, such as `https://git.example.com`";
        let Ok(instance) = Instance::at(forge, url) else {
            // GitHub's own servers alone are at the root of their hosts.
            let whole = Base::new(url, Plain::Refused).is_ok();
            let what = if forge == Forge::GitHub && whole {
                "a GitHub server has a host of its own, and is below no path of one"
            } else {
                "`url` is no `https` address without a login, a query or a `#`"
            };
            self.wrong(&path, what, fix);
            return public;
        };
        if !confirms {
            self.wrong(
                &path,
                "nothing says this instance confirms the address of an account, and one that \
                 does not lets whoever registers there sign in as anybody",
                "have it confirm each address by a mail, and then add `confirms_email = true`",
            );
        }
        instance
    }

    /// What the provider `issuer` is called unless `name` says. The issuer is
    /// kept as it is written: the provider names itself so, letter for letter.
    fn issuer(&mut self, issuer: &str) -> String {
        if Base::new(issuer, Plain::Refused).is_ok() {
            return host(issuer);
        }
        self.wrong(
            "editor/oidc/issuer",
            "`issuer` is no `https` address without a login, a query or a `#`",
            "write it as the provider names itself, such as `https://id.example.com`",
        );
        "OpenID".to_owned()
    }
}

/// The host of the address `url`, with its port where it writes one.
fn host(url: &str) -> String {
    let after = url.split_once("://").map_or(url, |(_, after)| after);
    let host = after.split('/').next().unwrap_or_default();
    host.to_owned()
}
