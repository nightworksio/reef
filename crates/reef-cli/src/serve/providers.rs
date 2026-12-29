//! The providers people sign in at, reached as `lunarlight-egress` lets a
//! request out.

use std::collections::BTreeMap;
use std::sync::Arc;

use lunarlight_egress::{Outward, Policy};
use reef_auth::Reach;
use reef_config::{Config, ProviderAt, SignIn};

use super::Secrets;
use crate::server::{Stopped, refused};

/// How each provider `config` offers is reached, with its secret of
/// `secrets`.
pub(super) fn reaches(
    config: &Config,
    mut secrets: Secrets,
) -> Result<BTreeMap<SignIn, Reach>, Stopped> {
    let mut reaches = BTreeMap::new();
    let offered = config.providers.iter();
    for (way, provider, secret) in
        offered.filter_map(|(way, provider)| Some((*way, provider, secrets.remove(way)?)))
    {
        let http = lunarlight_egress_reqwest::client(policy(&provider.at));
        let http = Arc::new(http.map_err(refused)?);
        reaches.insert(way, Reach { secret, http });
    }
    Ok(reaches)
}

/// What a request to the provider at `at` is held to. One whose address the
/// project wrote is often on the network the server is on; a public one never
/// is.
pub(super) fn policy(at: &ProviderAt) -> Policy {
    if at.own() {
        Policy::STANDARD.outward(Outward::InternalAllowed)
    } else {
        Policy::STANDARD
    }
}
