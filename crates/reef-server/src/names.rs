//! What people are called, beside the ids what they did is recorded by.
//!
//! An id is what a record keeps: one of somebody `reef.toml` names is their
//! name, and one an invite gave says nothing to anybody. What the invite calls
//! them is the sign-in's to know, so a host hands over how to ask it
//! ([`Names`]), and an answer that says who did something says their name too.

use std::collections::{BTreeMap, BTreeSet};
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;

use crate::Server;

/// What a host answers the names of several people by, given their ids. One
/// it knows no other name for than the id is left out.
pub type Names = Arc<dyn Fn(BTreeSet<String>) -> Naming + Send + Sync>;

/// The names being looked up.
pub type Naming = Pin<Box<dyn Future<Output = BTreeMap<String, String>> + Send>>;

/// Something somebody did, with what they are called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Called<T> {
    /// What they did, by their id.
    #[serde(flatten)]
    pub did: T,
    /// Their name, where it is another than their id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The names of whoever the records call `by`.
pub(crate) async fn names<'r>(
    server: &Server,
    by: impl Iterator<Item = &'r str>,
) -> BTreeMap<String, String> {
    let ids: BTreeSet<String> = by.map(|by| id(by).to_owned()).collect();
    match &server.names {
        Some(names) if !ids.is_empty() => names(ids).await,
        _ => BTreeMap::new(),
    }
}

/// The name in `names` of whoever a record calls `by`.
pub(crate) fn name(names: &BTreeMap<String, String>, by: &str) -> Option<String> {
    names.get(id(by)).cloned()
}

/// Each of `did`, with the name of whoever it is `by`.
pub(crate) async fn called<T>(server: &Server, did: Vec<T>, by: fn(&T) -> &str) -> Vec<Called<T>> {
    let names = names(server, did.iter().map(by)).await;
    let called = did.into_iter().map(|did| Called {
        name: name(&names, by(&did)),
        did,
    });
    called.collect()
}

/// The id of whoever a record calls `by`: a comment by their id alone, and a
/// move by `person:<id>`.
fn id(by: &str) -> &str {
    by.strip_prefix("person:").unwrap_or(by)
}
