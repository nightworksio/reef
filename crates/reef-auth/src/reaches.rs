//! How each provider people sign in at is reached, on whatever host.

use std::collections::BTreeMap;
use std::sync::Arc;

use lunarlight_egress::{Outward, Policy};
use lunarlight_http::Http;
use lunarlight_secret::Secret;
use reef_config::{Config, ProviderAt, SignIn};

use crate::Reach;

/// How each provider `config` offers is reached: with its secret of `secrets`,
/// through the client `network` makes for the policy it is held to. One that
/// has no secret there is left out.
///
/// # Errors
///
/// As `network` does not make a client.
pub fn reaches<H: Http + Send + 'static, E>(
    config: &Config,
    mut secrets: BTreeMap<SignIn, Secret<String>>,
    network: impl Fn(Policy) -> Result<H, E>,
) -> Result<BTreeMap<SignIn, Reach>, E> {
    let mut reaches = BTreeMap::new();
    let offered = config.providers.iter();
    for (way, provider, secret) in
        offered.filter_map(|(way, provider)| Some((*way, provider, secrets.remove(way)?)))
    {
        let http = Arc::new(network(policy(&provider.at))?);
        reaches.insert(way, Reach { secret, http });
    }
    Ok(reaches)
}

/// What a request to the provider at `at` is held to. One whose address the
/// project wrote is often on the network the server is on; a public one never
/// is.
fn policy(at: &ProviderAt) -> Policy {
    if at.own() {
        Policy::STANDARD.outward(Outward::InternalAllowed)
    } else {
        Policy::STANDARD
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use lunarlight_http::{HttpError, Method, Request, Response};
    use lunarlight_testkit::answered;

    use super::*;

    /// A client that answers nothing.
    #[derive(Debug)]
    struct Silent;

    impl Http for Silent {
        fn send(&self, _: Request) -> impl Future<Output = Result<Response, HttpError>> + Send {
            std::future::pending()
        }
    }

    const OFFERED: &str = "[project]\nsource = \"en\"\n\
        [editor]\nauth = [\"github\", \"gitlab\", \"oidc\"]\n\
        [editor.github]\nclient_id = \"a\"\n\
        [editor.gitlab]\nclient_id = \"b\"\nurl = \"https://git.example\"\nconfirms_email = true\n\
        [editor.oidc]\nclient_id = \"c\"\nissuer = \"https://id.example\"\n";

    fn secrets(of: &[SignIn]) -> BTreeMap<SignIn, Secret<String>> {
        let named = of
            .iter()
            .map(|way| (*way, Secret::new("s3cr3t".to_owned())));
        named.collect()
    }

    #[test]
    fn a_provider_s_client_goes_no_further_than_it_needs() {
        let config = reef_config::read("reef.toml", OFFERED).unwrap();
        let held = RefCell::new(Vec::new());
        let network = |policy: Policy| {
            held.borrow_mut().push(policy.outward);
            Ok::<_, ()>(Silent)
        };
        let all = [SignIn::Github, SignIn::Gitlab, SignIn::Oidc];
        let found = reaches(&config, secrets(&all), network).unwrap();
        assert_eq!(found.keys().copied().collect::<Vec<_>>(), all);
        assert!(!format!("{found:?}").contains("s3cr3t"), "{found:?}");
        assert_eq!(
            held.into_inner(),
            [
                Policy::STANDARD.outward,
                Outward::InternalAllowed,
                Outward::InternalAllowed
            ]
        );
        for reach in found.values() {
            assert_eq!(reach.secret.expose(), "s3cr3t");
            let asked = Request::new(Method::Get, "https://id.example".into());
            assert!(answered(reach.http.send(asked)).is_err());
        }
    }

    #[test]
    fn one_without_its_secret_is_left_out_and_one_without_a_client_is_refused() {
        let config = reef_config::read("reef.toml", OFFERED).unwrap();
        let network = |_| Ok::<_, ()>(Silent);
        let found = reaches(&config, secrets(&[SignIn::Gitlab]), network).unwrap();
        assert_eq!(found.keys().copied().collect::<Vec<_>>(), [SignIn::Gitlab]);
        let refused = reaches(&config, secrets(&[SignIn::Gitlab]), |_| {
            Err::<Silent, _>("no client")
        });
        assert_eq!(refused.unwrap_err(), "no client");
    }
}
