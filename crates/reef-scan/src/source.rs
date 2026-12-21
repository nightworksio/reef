//! What is looked up in the facts of a source many times.
//!
//! A source may have as many calls as texts and names, and looking through all
//! of one for each of another takes the square of its length. So each is put
//! in order once, and found from there.

use std::collections::BTreeMap;

use lunarlight_facts::{Call, Declaration, Facts, Literal, Location, Value};

/// The facts of a source, in the order they are looked up.
pub(crate) struct Source<'f> {
    pub(crate) facts: &'f Facts,
    /// Each call by its bytes. Of two with the same, the first.
    calls: BTreeMap<(usize, usize), &'f Call>,
    /// Each literal by where it starts, and by its place in the facts.
    strings: BTreeMap<(usize, usize), &'f Literal>,
}

impl<'f> Source<'f> {
    /// The source whose facts are `facts`.
    pub(crate) fn of(facts: &'f Facts) -> Self {
        let place = |at: &Location| (at.start, at.end);
        // The last of two with the same place is kept, so the first is put
        // there last.
        let calls = facts.calls.iter().rev();
        let strings = facts.strings.iter().enumerate();
        Self {
            facts,
            calls: calls.map(|call| (place(&call.at), call)).collect(),
            strings: strings
                .map(|(index, literal)| ((literal.at.start, index), literal))
                .collect(),
        }
    }

    /// The call that `value` is.
    pub(crate) fn call(&self, value: &Value) -> Option<&'f Call> {
        self.calls.get(&(value.at.start, value.at.end)).copied()
    }

    /// The literals that start inside `value`, in their order.
    pub(crate) fn literals(&self, value: &Value) -> impl Iterator<Item = &'f Literal> {
        let inside = (value.at.start, 0)..(value.at.end, 0);
        self.strings.range(inside).map(|(_, literal)| *literal)
    }

    /// The declarations `within` is in, from the innermost out.
    pub(crate) fn ancestors(
        &self,
        within: Option<usize>,
    ) -> impl Iterator<Item = &'f Declaration> + use<'f> {
        let declarations = &self.facts.declarations;
        let declaration = |within: Option<usize>| within.and_then(|at| declarations.get(at));
        std::iter::successors(declaration(within), move |inner| declaration(inner.within))
            .take(declarations.len())
    }
}

/// Things that hold for the code after them, in the function they are in and
/// every function inside it, each by a name.
#[derive(Debug)]
pub(crate) struct Nearest<K, T>(BTreeMap<(K, Option<usize>, usize), T>);

impl<K: Ord + Copy, T> Nearest<K, T> {
    /// Those of `each`: a name, the declaration it is in, where it starts, and
    /// what it is.
    pub(crate) fn of(each: impl Iterator<Item = (K, Option<usize>, usize, T)>) -> Self {
        Self(
            each.map(|(name, within, start, what)| ((name, within, start), what))
                .collect(),
        )
    }

    /// The one named `name` that holds for `call`: the last before it, in the
    /// innermost function that has one.
    pub(crate) fn before(&self, source: &Source<'_>, name: K, call: &Call) -> Option<&T> {
        let outside = source.ancestors(call.within).map(|outer| outer.within);
        let mut functions = std::iter::once(call.within).chain(outside);
        functions.find_map(|within| {
            let before = (name, within, 0)..=(name, within, call.at.start);
            self.0.range(before).next_back().map(|(_, what)| what)
        })
    }
}
