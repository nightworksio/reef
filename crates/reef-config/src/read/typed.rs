//! Reading `[typed]`: each language's files and catalogs, with the presets.

use reef_model::{CatalogFiles, FormatId};

use super::{Reader, framework};
use crate::typed::{
    PHP_CLASS, PHP_FORMATS, RUST_FORMATS, TS_FORMATS, TS_FRAMEWORKS, Typed, TypedLanguage,
    TypedPhp, TypedRust, TypedTs, Written,
};

impl Reader<'_> {
    /// `[typed]`, with what it leaves out from the presets, which look at
    /// `catalogs`.
    pub(super) fn typed(&mut self, written: Written, catalogs: &[CatalogFiles]) -> Typed {
        let has = |formats: &[FormatId]| {
            catalogs
                .iter()
                .any(|catalog| formats.contains(&catalog.format))
        };
        let set = [
            (TypedLanguage::Ts, written.ts.is_some()),
            (TypedLanguage::Php, written.php.is_some()),
            (TypedLanguage::Rust, written.rust.is_some()),
        ];
        let ts = written.ts.unwrap_or_default();
        let ts_formats = self.formats("typed/ts/formats", ts.formats, &TS_FORMATS);
        let frameworks = match ts.frameworks {
            Some(frameworks) => {
                for (index, named) in frameworks.iter().enumerate() {
                    if !TS_FRAMEWORKS.iter().any(|(known, _)| known == named) {
                        self.wrong(
                            &format!("typed/ts/frameworks/{index}"),
                            format!("`{}` has no types a `.d.ts` augments", framework(*named)),
                            "write `vue-i18n` or `i18next`",
                        );
                    }
                }
                frameworks
            }
            None => TS_FRAMEWORKS
                .into_iter()
                .filter(|(_, format)| ts_formats.contains(format) && has(&[*format]))
                .map(|(named, _)| named)
                .collect(),
        };
        let namespace = ts.namespace.unwrap_or_else(|| "translation".to_owned());
        if namespace.is_empty() || namespace.contains(':') {
            self.wrong(
                "typed/ts/namespace",
                format!("`{namespace}` is no namespace of i18next"),
                "write the one i18next's `defaultNS` is, such as `translation`",
            );
        }
        let ts = TypedTs {
            out: self.out("typed/ts/out", ts.out, "types/reef.d.ts"),
            formats: ts_formats,
            frameworks,
            namespace,
        };
        let php = self.php(written.php);
        let rust = written.rust.unwrap_or_default();
        let rust = TypedRust {
            out: self.out("typed/rust/out", rust.out, "src/keys.rs"),
            formats: self.formats("typed/rust/formats", rust.formats, &RUST_FORMATS),
        };
        let languages = if set.iter().any(|(_, set)| *set) {
            set.into_iter()
                .filter(|(_, set)| *set)
                .map(|(language, _)| language)
                .collect()
        } else {
            [
                (TypedLanguage::Ts, has(&ts.formats)),
                (TypedLanguage::Php, has(&php.formats)),
            ]
            .into_iter()
            .filter(|(_, has)| *has)
            .map(|(language, _)| language)
            .collect()
        };
        Typed {
            languages,
            ts,
            php,
            rust,
        }
    }

    /// `[typed.php]`. The class's file is where Composer's PSR-4 looks for it in
    /// Laravel, where `App\` is `app/`.
    fn php(&mut self, written: Option<crate::typed::WrittenPhp>) -> TypedPhp {
        let written = written.unwrap_or_default();
        let class = written.class.unwrap_or_else(|| PHP_CLASS.to_owned());
        let class = class.strip_prefix('\\').unwrap_or(&class).to_owned();
        let named = |segment: &str| {
            segment
                .chars()
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
                && segment
                    .chars()
                    .all(|next| next.is_ascii_alphanumeric() || next == '_')
        };
        if !class.split('\\').all(named) {
            self.wrong(
                "typed/php/class",
                format!("`{class}` is no name of a PHP class"),
                "write the class with its namespace, as `class = 'App\\Lang\\Keys'`",
            );
        }
        let path = class.replace('\\', "/");
        let preset = match path.strip_prefix("App/") {
            Some(rest) => format!("app/{rest}.php"),
            None => format!("{path}.php"),
        };
        TypedPhp {
            out: self.out("typed/php/out", written.out, &preset),
            stub: self.out("typed/php/stub", written.stub, "stubs/reef.stub"),
            class,
            formats: self.formats("typed/php/formats", written.formats, &PHP_FORMATS),
        }
    }

    /// The file at `path`, or `preset` where none is written.
    fn out(&mut self, path: &str, written: Option<String>, preset: &str) -> String {
        let Some(out) = written else {
            return preset.to_owned();
        };
        if out.is_empty() || out.ends_with('/') || out.contains('*') {
            self.wrong(path, format!("`{out}` is no file"), "write the file's path");
        } else {
            self.below(path, &out);
        }
        out
    }

    /// The formats at `path`, or `preset` where none are written. A document's
    /// keys are places in it, which code does not look up.
    fn formats(
        &mut self,
        path: &str,
        written: Option<Vec<FormatId>>,
        preset: &[FormatId],
    ) -> Vec<FormatId> {
        let Some(formats) = written else {
            return preset.to_vec();
        };
        for (index, format) in formats.iter().enumerate() {
            if !RUST_FORMATS.contains(format) {
                self.wrong(
                    &format!("{path}/{index}"),
                    format!(
                        "the keys of `{}` are places in a file, which code does not look up",
                        format.name()
                    ),
                    "remove it",
                );
            }
        }
        formats
    }
}
