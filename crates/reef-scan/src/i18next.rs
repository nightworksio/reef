//! What i18next puts before a key: a namespace, and a prefix.
//!
//! `useTranslation('ns', { keyPrefix: 'p' })`, `withTranslation('ns')` and
//! `getFixedT(lng, 'ns', 'p')` set them for the code after them, in the
//! function they are called in and every function inside it. A call says
//! its own with `{ ns: 'x' }`, `<Trans ns="x">` or a key that starts with
//! one, `x:key`, which takes no prefix. Where the code says which of them gave
//! it its `t`, as `const { t: shared } = useTranslation('shared')` does, it is
//! that one. Without a namespace, a key is the
//! default namespace's, `translation`, or that of a catalog without any.
//!
//! `<Trans>` looks its key up itself, in its `ns` or the default namespace,
//! so what the code around it set is not its own. Given `t={t}`, it would
//! be, which this does not follow.

use std::collections::BTreeMap;

use lunarlight_facts::{CallKind, Kind, Value};

use crate::read::{Found, text};
use crate::source::{Nearest, Source};
use crate::{Pattern, Written};

/// What a call sets for the code after it.
#[derive(Debug)]
pub(crate) struct Scope {
    namespaces: Vec<String>,
    prefix: Option<String>,
}

/// What every call of a source sets.
#[derive(Debug)]
pub(crate) struct Scopes {
    /// By where the call starts. Of two that start there, the first.
    each: BTreeMap<usize, Scope>,
    /// Where each starts, for the code after it.
    starts: Nearest<(), usize>,
}

/// The scopes that `source` sets.
pub(crate) fn scopes(source: &Source<'_>) -> Scopes {
    let mut each = BTreeMap::new();
    let mut starts = Vec::new();
    for call in &source.facts.calls {
        let argument = |at: usize| call.arguments.get(at).map(|given| &given.value);
        let (namespaces, prefix) = match (call.kind, call.name.as_deref()) {
            (CallKind::Function, Some("useTranslation" | "withTranslation")) => (
                argument(0),
                argument(1).and_then(|options| option(options, "keyPrefix")),
            ),
            (CallKind::Function | CallKind::Method, Some("getFixedT")) => {
                (argument(1), argument(2))
            }
            _ => continue,
        };
        starts.push(((), call.within, call.at.start, call.at.start));
        each.entry(call.at.start).or_insert_with(|| Scope {
            namespaces: namespaces.map(names).unwrap_or_default(),
            prefix: prefix.and_then(text).map(str::to_owned),
        });
    }
    Scopes {
        each,
        starts: Nearest::of(starts.into_iter()),
    }
}

/// The namespaces a value names: one, or a list of them.
fn names(value: &Value) -> Vec<String> {
    match &value.kind {
        Kind::Array(elements) => (elements.iter())
            .filter_map(|element| text(&element.value))
            .map(str::to_owned)
            .collect(),
        _ => text(value).map(str::to_owned).into_iter().collect(),
    }
}

/// The value of the option `name` in an object of options.
fn option<'v>(options: &'v Value, name: &str) -> Option<&'v Value> {
    let Kind::Array(elements) = &options.kind else {
        return None;
    };
    let mut named = elements
        .iter()
        .filter(|element| element.key.as_ref().and_then(text) == Some(name));
    named.next().map(|element| &element.value)
}

/// The keys of a catalog that `written`, the key of a call at its argument
/// `key`, may be.
pub(crate) fn targets(
    source: &Source<'_>,
    scopes: &Scopes,
    found: &Found<'_>,
    key: usize,
    written: &Written,
) -> Vec<Pattern> {
    let call = found.call;
    if *written == Written::Unknown {
        return Vec::new();
    }
    let pattern = written.pattern();
    let (namespaces, context) = if call.kind == CallKind::Element {
        let ns = call
            .arguments
            .iter()
            .find(|given| given.name.as_deref() == Some("ns"));
        (ns.map(|ns| names(&ns.value)), false)
    } else {
        let options = call.arguments.get(key + 1).map(|given| &given.value);
        let ns = options.and_then(|options| option(options, "ns"));
        let context = options.and_then(|options| option(options, "context"));
        (ns.map(names), context.is_some())
    };
    let mut targets = if pattern.prefix().contains(':') {
        vec![pattern]
    } else {
        let given = found.setup.and_then(|start| scopes.each.get(&start));
        let nearest = || scopes.each.get(scopes.starts.before(source, (), call)?);
        let scope = given.or_else(nearest);
        let scope = scope.filter(|_| call.kind != CallKind::Element);
        let prefix = scope.and_then(|scope| scope.prefix.as_deref());
        let pattern = match prefix {
            Some(prefix) => pattern.prefixed(&format!("{prefix}.")),
            None => pattern,
        };
        let inherited = scope.map(|scope| scope.namespaces.clone());
        let namespaces = namespaces.or(inherited).unwrap_or_default();
        if namespaces.is_empty() {
            vec![pattern.prefixed("translation:"), pattern]
        } else {
            let each = namespaces.iter();
            each.map(|namespace| pattern.prefixed(&format!("{namespace}:")))
                .collect()
        }
    };
    if context {
        let contexts: Vec<Pattern> = targets.iter().map(|target| target.then_any("_")).collect();
        targets.extend(contexts);
    }
    targets
}
