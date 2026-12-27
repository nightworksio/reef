//! Reading `[pseudo]`: the test language, with its presets.

use lunarlight_messageformat as mf;
use reef_model::{FormatId, Locale, Project};

use super::Reader;
use crate::pseudo::{FORMATS, Pseudo, REGION, Written};

impl Reader<'_> {
    /// `[pseudo]`, with what it leaves out from the presets, for `project`,
    /// none of whose languages is the test language.
    pub(super) fn pseudo(&mut self, written: Written, project: &Project) -> Pseudo {
        let locale = written.locale.map(|language| language.0);
        let locale = locale.unwrap_or_else(|| preset(&project.source));
        let writes = self.writes(
            written.preset,
            written.accents,
            written.longer,
            written.brackets,
        );
        let pseudo = Pseudo {
            locale,
            writes,
            formats: self.written_in(written.formats),
        };
        let tag = &pseudo.locale;
        if pseudo.is(&project.source) {
            self.wrong(
                "pseudo/locale",
                format!("`{tag}` is the source, which `reef pseudo` would write over"),
                "write a tag the project does not use, such as `en-XA`",
            );
        }
        for (index, locale) in project.locales.iter().enumerate() {
            if pseudo.is(locale) {
                self.wrong(
                    &format!("project/locales/{index}"),
                    format!(
                        "`{locale}` is the test language `reef pseudo` writes, and no translation"
                    ),
                    "remove it; where it is a language of yours, give the test language another \
                     tag, with `locale` in `[pseudo]`",
                );
            }
        }
        pseudo
    }

    /// How a text is written: as the preset, but for each part that is set.
    fn writes(
        &mut self,
        preset: Option<String>,
        accents: Option<bool>,
        longer: Option<u16>,
        brackets: Option<[String; 2]>,
    ) -> mf::Pseudo {
        let named = preset.as_deref().map(mf::PseudoPreset::named);
        if named == Some(None) {
            self.wrong(
                "pseudo/preset",
                format!("there is no preset `{}`", preset.unwrap_or_default()),
                "write `expanded`, `accented` or `bracketed`",
            );
        }
        let preset = mf::Pseudo::preset(named.flatten().unwrap_or(mf::PseudoPreset::Expanded));
        let [open, close] =
            brackets.unwrap_or_else(|| [preset.open().to_owned(), preset.close().to_owned()]);
        let written = mf::Pseudo::new(
            accents.unwrap_or(preset.accents()),
            longer.unwrap_or(preset.share()),
            &open,
            &close,
        );
        written.unwrap_or_else(|error| {
            let (path, fix) = if error == mf::PseudoError::ShareOutOfBounds {
                (
                    "pseudo/longer",
                    "write how much longer in percent, as `longer = 40`",
                )
            } else {
                (
                    "pseudo/brackets",
                    "write what goes before and after a text, as `[\"[\", \"]\"]`",
                )
            };
            self.wrong(path, error.to_string(), fix);
            preset
        })
    }

    /// The formats it is written in, or every one it can be.
    fn written_in(&mut self, written: Option<Vec<FormatId>>) -> Vec<FormatId> {
        let formats = written.unwrap_or_else(|| FORMATS.to_vec());
        for (index, format) in formats.iter().enumerate() {
            if !FORMATS.contains(format) {
                let name = format.name();
                self.wrong(
                    &format!("pseudo/formats/{index}"),
                    format!("no test language is written in `{name}`"),
                    "remove it",
                );
            }
        }
        formats
    }
}

/// The test language of a project whose texts are written in `source`: that
/// language, whose plurals the texts have, in the region of nobody.
fn preset(source: &Locale) -> Locale {
    let script = source.script().map(|script| format!("-{script}"));
    let language = source.language().unwrap_or("en");
    let tag = format!("{language}{}-{REGION}", script.unwrap_or_default());
    // A language and a script that were read are read again.
    tag.parse().unwrap_or_else(|_| source.clone())
}
