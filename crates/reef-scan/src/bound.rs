//! Names the code gives what a framework set up for it:
//! `const { t: label } = useI18n()`.
//!
//! A call of `label` is then a call of `t`. In i18next it also takes the
//! namespace and prefix of the very call that gave it, so that two `t`s in one
//! component are told apart.

use std::collections::BTreeSet;

use lunarlight_facts::{Binding, Call, CallKind, DeclarationKind, Facts, Kind, Step};

use crate::source::{Nearest, Source};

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

/// The names a source gives what a framework set up, and what each is: another
/// value may hide it.
pub(crate) struct Bounds<'f>(Nearest<&'f str, Option<Bound<'f>>>);

impl<'f> Bounds<'f> {
    /// Those of `source`.
    pub(crate) fn of(source: &Source<'f>) -> Self {
        let bindings = source.facts.bindings.iter();
        let given: Vec<_> = bindings
            .map(|binding| (binding, given(source, binding)))
            .collect();
        let ours: BTreeSet<&str> = (given.iter())
            .filter(|(_, bound)| bound.is_some())
            .map(|(binding, _)| binding.name.as_str())
            .collect();
        let bindings = (given.iter()).filter(|(binding, _)| ours.contains(binding.name.as_str()));
        Self(Nearest::of(bindings.map(|(binding, bound)| {
            let within = scope(source.facts, binding);
            (binding.name.as_str(), within, binding.at.start, *bound)
        })))
    }

    /// What `call` calls, where it calls a name a framework gave.
    pub(crate) fn of_call(&self, source: &Source<'_>, call: &Call) -> Option<Bound<'f>> {
        let name = call.name.as_deref()?;
        if call.kind != CallKind::Function {
            return None;
        }
        *self.0.before(source, name, call)?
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
fn given<'f>(source: &Source<'f>, binding: &'f Binding) -> Option<Bound<'f>> {
    let value = binding.value.as_ref()?;
    if value.kind != Kind::Call {
        return None;
    }
    let setup = source.call(value)?;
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
