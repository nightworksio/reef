//! The namespaces Laravel's service providers load catalogs under, as far as
//! their code says them without being run.

use std::ops::Range;

use lunarlight_facts::{Argument, Call, DeclarationKind, Facts, Position, php};

/// Whether `file` may be a service provider: one with Laravel's name for it,
/// or a PHP file in a `Providers` directory.
pub(crate) fn is_provider(file: &str) -> bool {
    let mut parts = file.rsplit('/');
    let name = parts.next().unwrap_or_default();
    name.ends_with("ServiceProvider.php")
        || (name
            .rsplit_once('.')
            .is_some_and(|(_, extension)| extension == "php")
            && parts.next() == Some("Providers"))
}

/// The directories `source`, the provider at `path`, loads catalogs from, from
/// the project's root, each with the namespace it gives them. A call whose
/// path or namespace is only known when the code runs is passed over.
pub(crate) fn registered(path: &str, source: &str) -> Vec<(String, String)> {
    let facts = php::read(source);
    let code = Code {
        facts: &facts,
        source,
        directory: path.rsplit_once('/').map_or("", |(directory, _)| directory),
    };
    let loads = facts
        .calls
        .iter()
        .filter(|call| call.name.as_deref() == Some("loadTranslationsFrom"));
    loads
        .filter_map(|call| {
            let directory = code.text(argument(call, 0, "path")?)?;
            let namespace = code.text(argument(call, 1, "namespace")?)?;
            Some((normal(&directory)?, namespace))
        })
        .collect()
}

/// The bytes of the argument of `call` with this place and name.
fn argument(call: &Call, index: usize, name: &str) -> Option<Range<usize>> {
    let named = call
        .arguments
        .iter()
        .find(|argument| argument.name.as_deref() == Some(name));
    let argument: &Argument = named.or_else(|| {
        call.arguments
            .get(index)
            .filter(|argument| argument.name.is_none())
    })?;
    (!argument.spread).then(|| argument.value.at.range())
}

/// A provider's source, and what it says.
struct Code<'a> {
    facts: &'a Facts,
    source: &'a str,
    /// The directory the provider is in, which `__DIR__` is.
    directory: &'a str,
}

impl Code<'_> {
    /// The text the code at `bytes` makes, where the source alone says it.
    fn text(&self, bytes: Range<usize>) -> Option<String> {
        let bytes = self.trimmed(bytes)?;
        let written = self.source.get(bytes.clone())?;
        let literals = &self.facts.strings;
        if let Some(literal) = literals.iter().find(|literal| literal.at.range() == bytes) {
            return literal.text.value().map(str::to_owned);
        }
        if let Some(call) = self
            .facts
            .calls
            .iter()
            .find(|call| call.at.range() == bytes)
        {
            return self.called(call);
        }
        if written == "__DIR__" {
            return Some(self.directory.to_owned());
        }
        if let Some(name) = written.strip_prefix("$this->") {
            return self.property(name);
        }
        let operands = self.operands(bytes.clone());
        if operands.len() > 1 {
            return operands.into_iter().map(|bytes| self.text(bytes)).collect();
        }
        let inside = written.strip_prefix('(')?.strip_suffix(')')?;
        self.text(bytes.start + 1..bytes.start + 1 + inside.len())
    }

    /// `bytes`, without the space around the code.
    fn trimmed(&self, bytes: Range<usize>) -> Option<Range<usize>> {
        let written = self.source.get(bytes.clone())?;
        let start = bytes.start + (written.len() - written.trim_start().len());
        Some(start..start + written.trim().len())
    }

    /// The parts of the code at `bytes` that `.` joins, outside the texts and
    /// the brackets in it.
    fn operands(&self, bytes: Range<usize>) -> Vec<Range<usize>> {
        let mut operands = Vec::new();
        let (mut start, mut at, mut depth) = (bytes.start, bytes.start, 0_usize);
        while at < bytes.end {
            let mut literals = self.facts.strings.iter().map(|literal| literal.at.range());
            if let Some(literal) = literals.find(|literal| literal.start == at) {
                at = literal.end;
                continue;
            }
            match self.source.as_bytes().get(at) {
                Some(b'(' | b'[') => depth += 1,
                Some(b')' | b']') => depth = depth.saturating_sub(1),
                Some(b'.') if depth == 0 => {
                    operands.push(start..at);
                    start = at + 1;
                }
                _ => {}
            }
            at += 1;
        }
        operands.push(start..bytes.end);
        operands
    }

    /// The text a call to one of Laravel's helpers for paths makes.
    fn called(&self, call: &Call) -> Option<String> {
        let name = call.name.as_deref()?.trim_start_matches('\\');
        let given = |index: usize| {
            call.arguments
                .get(index)
                .map(|argument| self.text(argument.value.at.range()))
        };
        let under = |root: &str| match given(0) {
            Some(path) => Some(format!("{root}/{}", path?)),
            None => Some(root.to_owned()),
        };
        match name {
            "dirname" => {
                let levels = match call.arguments.get(1) {
                    Some(levels) => levels.value.at.text(self.source)?.parse().ok()?,
                    None => 1,
                };
                let mut path = normal(&given(0)??)?;
                for _ in 0..levels {
                    // Above the project's root is no directory of it.
                    let parent = path.rsplit_once('/').map(|(parent, _)| parent.to_owned());
                    path = parent.or_else(|| (!path.is_empty()).then(String::new))?;
                }
                Some(path)
            }
            // nwidart's modules are in `Modules`, each in a directory of its
            // name.
            "module_path" => {
                let module = format!("{}/{}", self.modules(), given(0)??);
                match given(1) {
                    Some(path) => Some(format!("{module}/{}", path?)),
                    None => Some(module),
                }
            }
            "base_path" => under("."),
            "resource_path" => under("resources"),
            "lang_path" => under("lang"),
            "app_path" => under("app"),
            "realpath" => given(0)?,
            _ => None,
        }
    }

    /// The directory of nwidart's modules: the one the provider is in, or
    /// else `Modules`.
    fn modules(&self) -> &str {
        let at = self
            .directory
            .match_indices('/')
            .map(|(at, _)| at)
            .chain([self.directory.len()])
            .find(|&end| {
                let parent = self.directory.get(..end).unwrap_or_default();
                let name = parent.rsplit('/').next().unwrap_or_default();
                name.eq_ignore_ascii_case("modules")
            });
        at.and_then(|end| self.directory.get(..end))
            .unwrap_or("Modules")
    }

    /// The text a property of the provider is given where it is declared.
    fn property(&self, name: &str) -> Option<String> {
        let mut declarations = self.facts.declarations.iter().enumerate();
        let (index, _) = declarations.find(|(_, declaration)| {
            declaration.kind == DeclarationKind::Property
                && declaration.name.as_deref() == Some(name)
        })?;
        let value = self.facts.strings.iter().find(|literal| {
            literal.within == Some(index)
                && literal.position == Position::Assigned
                && !literal.partial
        })?;
        value.text.value().map(str::to_owned)
    }
}

/// `path` with `.` and `..` worked out, if it stays in the project.
pub(crate) fn normal(path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}
