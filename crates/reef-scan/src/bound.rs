//! Names the code gives what a framework set up for it:
//! `const { t: label } = useI18n()`.
//!
//! A call of `label` is then a call of `t`. In i18next it also takes the
//! namespace and prefix of the very call that gave it, so that two `t`s in one
//! component are told apart.

use lunarlight_facts::{Binding, Call, CallKind, DeclarationKind, Facts, Kind, Step};

use crate::read::ancestors;

/// The functions that answer what looks a key up.
const SETUPS: [&str; 3] = ["useI18n", "useTranslation", "getFixedT"];

/// What a name was given by a framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bound<'f> {
    /// What the framework calls it: `t`.
    pub(crate) name: &'f str,
    /// Where the call starts that gave it.
    pub(crate) setup: usize,
}

/// The names a source gives what a framework set up.
pub(crate) struct Bounds<'f> {
    facts: &'f Facts,
    /// Each binding of one of those names, and what it is, where a
    /// framework gave it.
    bindings: Vec<(&'f Binding, Option<Bound<'f>>)>,
}

impl<'f> Bounds<'f> {
    /// Those of `facts`.
    pub(crate) fn of(facts: &'f Facts) -> Self {
        let given: Vec<_> = (facts.bindings.iter())
            .map(|binding| (binding, given(facts, binding)))
            .collect();
        let ours = |name: &str| {
            let mut given = given.iter();
            given.any(|(binding, bound)| bound.is_some() && binding.name == name)
        };
        let bindings = given.iter().filter(|(binding, _)| ours(&binding.name));
        Self {
            facts,
            bindings: bindings.copied().collect(),
        }
    }

    /// What `call` calls, where it calls a name a framework gave: the last
    /// one before it in the innermost function that has the name, which may
    /// be another value that hides it.
    pub(crate) fn of_call(&self, call: &Call) -> Option<Bound<'f>> {
        let name = call.name.as_ref()?;
        if call.kind != CallKind::Function || self.bindings.is_empty() {
            return None;
        }
        let outside = ancestors(self.facts, call.within).map(|outer| outer.within);
        let mut functions = std::iter::once(call.within).chain(outside);
        functions.find_map(|within| {
            let mut named = (self.bindings.iter()).filter(|(binding, _)| {
                binding.name == *name
                    && scope(self.facts, binding) == within
                    && binding.at.start <= call.at.start
            });
            named.next_back().map(|(_, bound)| *bound)
        })?
    }
}

/// The declaration whose code sees the name `binding` gives. A variable of a
/// module is a declaration too, and the module sees its name.
fn scope(facts: &Facts, binding: &Binding) -> Option<usize> {
    let mut within = binding.within;
    while let Some(declaration) = within.and_then(|at| facts.declarations.get(at)) {
        let variable = [DeclarationKind::Variable, DeclarationKind::Constant];
        if !variable.contains(&declaration.kind) {
            break;
        }
        within = declaration.within;
    }
    within
}

/// What `binding` gives its name, where its value is what a framework
/// answers.
fn given<'f>(facts: &'f Facts, binding: &'f Binding) -> Option<Bound<'f>> {
    let value = binding.value.as_ref()?;
    if value.kind != Kind::Call {
        return None;
    }
    let mut calls = facts.calls.iter();
    let setup = calls.find(|call| call.at.range() == value.at.range())?;
    let name = setup.name.as_deref().filter(|name| SETUPS.contains(name))?;
    let name = match (name, binding.path.as_slice()) {
        // `const t = i18n.getFixedT('en')`, and `const [t] = useTranslation()`.
        ("getFixedT", []) | ("useTranslation", [Step::Index(0)]) => "t",
        ("useI18n" | "useTranslation", [Step::Property(name)]) => name,
        _ => return None,
    };
    Some(Bound {
        name,
        setup: setup.at.start,
    })
}
