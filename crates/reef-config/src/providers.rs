//! The namespaces Laravel's service providers load catalogs under, as far as
//! their code says them without being run.

use lunarlight_facts::{Argument, Call, DeclarationKind, Facts, Kind, Position, Value, php};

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

/// The argument of `call` with this place and name.
fn argument<'c>(call: &'c Call, index: usize, name: &str) -> Option<&'c Value> {
    let named = call
        .arguments
        .iter()
        .find(|argument| argument.name.as_deref() == Some(name));
    let argument: &Argument = named.or_else(|| {
        call.arguments
            .get(index)
            .filter(|argument| argument.name.is_none())
    })?;
    (!argument.spread).then_some(&argument.value)
}

/// A provider's source, and what it says.
struct Code<'a> {
    facts: &'a Facts,
    source: &'a str,
    /// The directory the provider is in, which `__DIR__` is.
    directory: &'a str,
}

impl Code<'_> {
    /// The text `value` is, where the source alone says it.
    fn text(&self, value: &Value) -> Option<String> {
        match &value.kind {
            Kind::Text(text) => text.value().map(str::to_owned),
            Kind::Joined(values) => values.iter().map(|value| self.text(value)).collect(),
            Kind::Call => {
                let mut calls = self.facts.calls.iter();
                self.called(calls.find(|call| call.at.range() == value.at.range())?)
            }
            _ => match value.at.text(self.source)? {
                "__DIR__" => Some(self.directory.to_owned()),
                written => self.property(written.strip_prefix("$this->")?),
            },
        }
    }

    /// The text a call to one of Laravel's helpers for paths makes.
    fn called(&self, call: &Call) -> Option<String> {
        let name = call.name.as_deref()?.trim_start_matches('\\');
        let given = |index: usize| {
            call.arguments
                .get(index)
                .map(|argument| self.text(&argument.value))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_has_laravels_name_or_is_php_in_its_directory() {
        for file in [
            "app/Providers/AppServiceProvider.php",
            "src/TaxServiceProvider.php",
            "Modules/Core/Providers/LoadsResources.php",
        ] {
            assert!(is_provider(file), "{file}");
        }
        for file in [
            "app/Http/Kernel.php",
            "app/Providers/readme.md",
            "app/Providers/php",
            "Providers.php",
        ] {
            assert!(!is_provider(file), "{file}");
        }
    }

    #[test]
    fn a_directory_is_worked_out_as_laravels_helpers_do() {
        let directory = |written: &str| {
            let source = format!(
                "<?php class A {{ function boot() {{ $this->loadTranslationsFrom({written}, 'a'); }} }}"
            );
            let found = registered("src/Tax/Providers/TaxServiceProvider.php", &source);
            found.into_iter().next().map(|(directory, _)| directory)
        };
        for (written, expected) in [
            ("resource_path('lang')", Some("resources/lang")),
            ("resource_path()", Some("resources")),
            ("lang_path('a')", Some("lang/a")),
            ("app_path('a')", Some("app/a")),
            ("base_path('a')", Some("a")),
            ("\\base_path('a' . '/b')", Some("a/b")),
            ("__DIR__ . '/../lang'", Some("src/Tax/lang")),
            ("dirname(__DIR__) . '/lang'", Some("src/Tax/lang")),
            ("dirname(__DIR__, 2) . '/lang'", Some("src/lang")),
            ("dirname('a') . '/lang'", None),
            ("dirname('a')", Some("")),
            ("dirname('a', 2)", None),
            ("dirname('a/b', 3)", None),
            ("other_path('a')", None),
            ("'a' . $b", None),
        ] {
            assert_eq!(directory(written).as_deref(), expected, "{written}");
        }
    }
}
