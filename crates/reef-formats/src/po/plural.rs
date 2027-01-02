//! Which CLDR plural category each `msgstr[n]` of a PO file is.
//!
//! gettext numbers the forms of a message and says, in the header's
//! `Plural-Forms`, which number goes with a count. CLDR names them.
//! `lunarlight-messageformat` matches the two, and a form is named here where
//! every form of the file has a name of its own.

use lunarlight_messageformat::{Category, FormFinding, PluralForms};
use reef_model::{Locale, When};

/// For each language, its usual `Plural-Forms`.
const LANGUAGES: &str = include_str!("plurals.txt");

/// What a `When` says about a form that has no category of its own.
const FORM: &str = "msgstr";

/// The categories of a file's forms.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Plurals {
    /// The category of each form, when all of them have one.
    named: Option<Vec<Category>>,
    /// The categories that share another's form, as `many` shares `other`'s
    /// in a French file with two forms.
    shared: Vec<Category>,
}

impl Plurals {
    /// The forms of a file in `locale` whose header is `header`.
    pub(super) fn of(header: &str, locale: &Locale) -> Self {
        Self::named(header, locale).unwrap_or_default()
    }

    fn named(header: &str, locale: &Locale) -> Option<Self> {
        let forms = PluralForms::from_header(header).ok()?.unwrap_or_default();
        let mapping = forms.categories(locale);
        // gettext takes the first form for a count the expression has none
        // for. That is not what it was written to say, so it names no form.
        let broken = |finding: &FormFinding| {
            matches!(
                finding,
                FormFinding::Unevaluable { .. } | FormFinding::OutOfRange { .. }
            )
        };
        if mapping.findings().iter().any(broken) {
            return None;
        }
        let named: Vec<Category> = (0..forms.nplurals())
            .map(|form| mapping.category(form))
            .collect::<Option<_>>()?;
        let shared = mapping.forms().iter().flatten().copied();
        let shared = shared.filter(|category| !named.contains(category));
        Some(Self {
            shared: shared.collect(),
            named: Some(named),
        })
    }

    /// The condition of the form numbered `form`.
    pub(super) fn when(&self, form: usize) -> When {
        match self.named.as_ref().and_then(|named| named.get(form)) {
            Some(category) => When::Plural(category.name().to_owned()),
            None => When::Is {
                what: FORM.to_owned(),
                value: form.to_string(),
            },
        }
    }

    /// The form a variant goes in: `Ok(None)` for one whose category shares
    /// another's form, and an error for one the file has no form for.
    pub(super) fn form(&self, when: &[When]) -> Result<Option<usize>, ()> {
        match when {
            [When::Plural(name)] => {
                let named = self.named.as_ref().ok_or(())?;
                let category = Category::named(name).ok_or(())?;
                match named.iter().position(|named| *named == category) {
                    Some(form) => Ok(Some(form)),
                    None if self.shared.contains(&category) => Ok(None),
                    None => Err(()),
                }
            }
            // A message may have more forms than the header says the file has,
            // and each of those is read by its number too.
            [When::Is { what, value }] if what == FORM => {
                let form: usize = value.parse().map_err(|_| ())?;
                let named = self.named.as_ref().and_then(|named| named.get(form));
                named.map_or(Ok(Some(form)), |_| Err(()))
            }
            _ => Err(()),
        }
    }
}

/// The usual `Plural-Forms` of `locale`, as gettext writes it.
pub(super) fn usual(locale: &Locale) -> Option<&'static str> {
    let full = locale.as_str().to_lowercase();
    let language = locale.language().map(str::to_lowercase);
    let found = |tag: &str| {
        LANGUAGES
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once(';'))
            .find_map(|(tags, header)| tags.split(' ').any(|known| known == tag).then_some(header))
    };
    found(&full).or_else(|| found(language.as_deref()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plurals(header: &str, locale: &str) -> Plurals {
        Plurals::of(header, &locale.parse().expect("it is a tag"))
    }

    fn named(plurals: &Plurals) -> Vec<String> {
        let named = plurals.named.iter().flatten();
        let named: Vec<String> = named.map(|category| category.name().to_owned()).collect();
        for (form, name) in named.iter().enumerate() {
            assert_eq!(plurals.when(form), When::Plural(name.clone()));
        }
        named
    }

    #[test]
    fn each_form_has_its_category() {
        let russian = "Plural-Forms: nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && \
                       n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);\n";
        assert_eq!(named(&plurals(russian, "ru")), ["one", "few", "many"]);
        assert_eq!(named(&plurals(russian, "sr-Latn")), ["one", "few", "other"]);
        let english = "Language: en\nPlural-Forms: nplurals=2; plural=n != 1;";
        assert_eq!(named(&plurals(english, "en")), ["one", "other"]);
        let japanese = "Plural-Forms: nplurals=1; plural=0;";
        assert_eq!(named(&plurals(japanese, "ja")), ["other"]);
        let portugal = "Plural-Forms: nplurals=2; plural=(n != 1);";
        assert_eq!(named(&plurals(portugal, "pt-PT")), ["one", "other"]);
    }

    #[test]
    fn a_category_that_shares_a_form_is_left_out() {
        let french = plurals("Plural-Forms: nplurals=2; plural=(n > 1);", "fr");
        assert_eq!(named(&french), ["one", "other"]);
        let many = [When::Plural("many".to_owned())];
        assert_eq!(french.form(&many), Ok(None));
        assert_eq!(
            french.form(&[When::Plural("other".to_owned())]),
            Ok(Some(1))
        );
        assert_eq!(french.form(&[When::Plural("two".to_owned())]), Err(()));
        assert_eq!(french.form(&[]), Err(()));
        let modern = "Plural-Forms: nplurals=3; plural=(n == 0 || n == 1) ? 0 : n != 0 && \
                      n % 1000000 == 0 ? 1 : 2;";
        assert_eq!(named(&plurals(modern, "fr")), ["one", "many", "other"]);
    }

    #[test]
    fn forms_without_categories_are_numbered() {
        let form = |form: usize| When::Is {
            what: FORM.to_owned(),
            value: form.to_string(),
        };
        let unknown = "Plural-Forms: nplurals=2; plural=n != 1;";
        for plurals in [
            plurals(unknown, "tlh"),
            plurals("Plural-Forms: nplurals=2; plural=n != 1", "ru"),
            plurals("Plural-Forms: nplurals=2; plural=n != 1;", "ru"),
            plurals("Plural-Forms: nplurals=3; plural=n != 1;", "nl"),
            plurals("Plural-Forms: nplurals=2; plural=n == 1 ? 0 : 0;", "nl"),
            plurals(
                "Plural-Forms: nplurals=3; plural=n == 1 ? 0 : n == 2 ? 1 : 2;",
                "nl",
            ),
            plurals("Plural-Forms: nplurals=2; plural=n / 0;", "nl"),
            plurals("Plural-Forms: nplurals=2; plural=n;", "nl"),
            plurals("Plural-Forms: nplurals=7; plural=n != 1;", "nl"),
            plurals("Plural-Forms: nplurals=x; plural=n != 1;", "nl"),
            plurals("Plural-Forms: plural=n != 1;", "nl"),
            plurals("Plural-Forms: nplurals=2; plural=n + ;", "nl"),
            plurals("Plural-Forms: nplurals=2; other;", "nl"),
            // gettext looks for `nplurals=`, and finds none.
            plurals("Plural-Forms: nplurals = 2; plural=n != 1;", "nl"),
        ] {
            assert_eq!(plurals.when(1), form(1));
            assert_eq!(plurals.form(&[form(1)]), Ok(Some(1)));
            assert_eq!(plurals.form(&[When::Plural("one".to_owned())]), Err(()));
        }
        let english = plurals(unknown, "en");
        assert_eq!(english.form(&[form(1)]), Err(()));
        // One more than the header says there are.
        assert_eq!(english.when(2), form(2));
        assert_eq!(english.form(&[form(2)]), Ok(Some(2)));
        let wrong = When::Is {
            what: FORM.to_owned(),
            value: "x".to_owned(),
        };
        assert_eq!(plurals(unknown, "tlh").form(&[wrong]), Err(()));
        let other = When::Is {
            what: "gender".to_owned(),
            value: "1".to_owned(),
        };
        assert_eq!(plurals(unknown, "tlh").form(&[other]), Err(()));
        assert_eq!(named(&plurals("Language: nl", "nl")), ["one", "other"]);
    }

    #[test]
    fn every_usual_form_has_a_category_of_its_own() {
        for line in LANGUAGES.lines().filter(|line| !line.starts_with('#')) {
            let (tags, header) = line.split_once(';').expect("it has a header");
            for tag in tags.split(' ') {
                let locale: Locale = tag.parse().expect("it is a tag");
                assert_eq!(usual(&locale), Some(header), "{tag}");
                let forms = PluralForms::parse(header).expect("gettext reads it");
                let mapping = forms.categories(&locale);
                assert!(mapping.agrees(), "{tag}: {:?}", mapping.findings());
            }
        }
    }
}
