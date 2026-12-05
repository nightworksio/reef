//! How the app stores name the languages of a listing, in fastlane's folders.

use crate::{Locale, spelled};

/// A store that fastlane keeps a listing for, each with its own names for
/// languages: `fastlane/metadata/<language>/` is the App Store's, and
/// `fastlane/metadata/android/<language>/` Google Play's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    /// Apple's App Store, by `deliver`.
    AppStore,
    /// Google Play, by `supply`.
    Play,
}

/// The App Store's folders that stand for other languages than their names
/// say, each with the languages a project may call it, the plainest first.
///
/// The store has `de-DE` and no `de`, so a project that is translated into
/// `de` lists it in `de-DE`. Where a language has two folders, as Portuguese
/// has `pt-BR` and `pt-PT`, neither stands for it alone.
const APP_STORE: &[(&str, &[&str])] = &[
    ("ar-SA", &["ar"]),
    ("de-DE", &["de"]),
    ("en-US", &["en"]),
    ("es-ES", &["es"]),
    ("fr-FR", &["fr"]),
    ("nl-NL", &["nl"]),
    ("no", &["nb"]),
    ("zh-Hans", &["zh-Hans", "zh-CN", "zh"]),
    ("zh-Hant", &["zh-Hant", "zh-TW", "zh-HK"]),
];

/// Google Play's, as [`APP_STORE`] has the App Store's.
const PLAY: &[(&str, &[&str])] = &[
    ("az-AZ", &["az"]),
    ("bn-BD", &["bn"]),
    ("cs-CZ", &["cs"]),
    ("da-DK", &["da"]),
    ("de-DE", &["de"]),
    ("el-GR", &["el"]),
    ("en-US", &["en"]),
    ("es-ES", &["es"]),
    ("eu-ES", &["eu"]),
    ("fi-FI", &["fi"]),
    ("fr-FR", &["fr"]),
    ("gl-ES", &["gl"]),
    ("hi-IN", &["hi"]),
    ("hu-HU", &["hu"]),
    ("hy-AM", &["hy"]),
    ("is-IS", &["is"]),
    ("it-IT", &["it"]),
    ("iw-IL", &["he"]),
    ("ja-JP", &["ja"]),
    ("ka-GE", &["ka"]),
    ("km-KH", &["km"]),
    ("kn-IN", &["kn"]),
    ("ko-KR", &["ko"]),
    ("ky-KG", &["ky"]),
    ("lo-LA", &["lo"]),
    ("mk-MK", &["mk"]),
    ("ml-IN", &["ml"]),
    ("mn-MN", &["mn"]),
    ("mr-IN", &["mr"]),
    ("my-MM", &["my"]),
    ("ne-NP", &["ne"]),
    ("nl-NL", &["nl"]),
    ("no-NO", &["nb", "no"]),
    ("pl-PL", &["pl"]),
    ("ru-RU", &["ru"]),
    ("si-LK", &["si"]),
    ("sv-SE", &["sv"]),
    ("ta-IN", &["ta"]),
    ("te-IN", &["te"]),
    ("tr-TR", &["tr"]),
    ("zh-CN", &["zh-CN", "zh-Hans", "zh"]),
    ("zh-TW", &["zh-TW", "zh-Hant"]),
];

impl Listing {
    /// The store whose listing a file under `fastlane/metadata/` is: Google
    /// Play's when a directory on its way is called `android`.
    #[must_use]
    pub fn of(path: &str) -> Self {
        if path.split('/').any(|part| part == "android") {
            Self::Play
        } else {
            Self::AppStore
        }
    }

    /// The folder this store keeps `locale` in.
    #[must_use]
    pub fn spell(self, locale: &Locale) -> String {
        let canonical = locale.canonical();
        self.folders()
            .iter()
            .find(|(_, means)| means.iter().any(|tag| is(tag, &canonical)))
            .map_or_else(|| locale.to_string(), |(folder, _)| (*folder).to_owned())
    }

    /// The languages a folder of this store stands for, the plainest first:
    /// `nl` and `nl-NL` for `nl-NL`. None for a folder that names no language,
    /// such as `default` or `review_information`.
    #[must_use]
    pub fn locales(self, folder: &str) -> Vec<Locale> {
        let Some(named) = spelled(folder) else {
            return Vec::new();
        };
        let means = self
            .folders()
            .iter()
            .find(|(name, _)| *name == folder)
            .map_or(&[][..], |(_, means)| *means);
        let mut locales: Vec<Locale> = means.iter().filter_map(|tag| tag.parse().ok()).collect();
        if !locales.contains(&named) {
            locales.push(named);
        }
        locales
    }

    fn folders(self) -> &'static [(&'static str, &'static [&'static str])] {
        match self {
            Self::AppStore => APP_STORE,
            Self::Play => PLAY,
        }
    }
}

/// Whether the tag written `tag` is `canonical`.
fn is(tag: &str, canonical: &Locale) -> bool {
    tag.parse::<Locale>()
        .is_ok_and(|tag| tag.canonical() == *canonical)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(text: &str) -> Locale {
        text.parse().expect("it is a tag")
    }

    #[test]
    fn a_store_is_known_by_its_directory() {
        assert_eq!(
            Listing::of("fastlane/metadata/android/en-US/title.txt"),
            Listing::Play
        );
        assert_eq!(
            Listing::of("fastlane/metadata/en-US/name.txt"),
            Listing::AppStore
        );
        assert_eq!(
            Listing::of("fastlane/metadata/androids/x"),
            Listing::AppStore
        );
    }

    #[test]
    fn a_language_is_kept_in_the_folder_its_store_names() {
        let spell = |listing: Listing, locale: &str| listing.spell(&tag(locale));
        assert_eq!(spell(Listing::AppStore, "nl"), "nl-NL");
        assert_eq!(spell(Listing::AppStore, "nb"), "no");
        assert_eq!(spell(Listing::AppStore, "zh-CN"), "zh-Hans");
        assert_eq!(spell(Listing::AppStore, "pt-BR"), "pt-BR");
        assert_eq!(spell(Listing::AppStore, "pt"), "pt");
        assert_eq!(spell(Listing::AppStore, "he"), "he");
        assert_eq!(spell(Listing::Play, "he"), "iw-IL");
        assert_eq!(spell(Listing::Play, "no"), "no-NO");
        assert_eq!(spell(Listing::Play, "zh-Hant"), "zh-TW");
        assert_eq!(spell(Listing::Play, "fil"), "fil");
    }

    #[test]
    fn a_folder_stands_for_its_languages() {
        let locales = |listing: Listing, folder: &str| -> Vec<String> {
            let locales = listing.locales(folder);
            locales.iter().map(ToString::to_string).collect()
        };
        assert_eq!(locales(Listing::AppStore, "nl-NL"), ["nl", "nl-NL"]);
        assert_eq!(locales(Listing::AppStore, "en-GB"), ["en-GB"]);
        assert_eq!(
            locales(Listing::AppStore, "zh-Hans"),
            ["zh-Hans", "zh-CN", "zh"]
        );
        assert_eq!(locales(Listing::Play, "iw-IL"), ["he", "iw-IL"]);
        assert_eq!(locales(Listing::Play, "nl-NL"), ["nl", "nl-NL"]);
        assert_eq!(
            locales(Listing::Play, "review_information"),
            Vec::<String>::new()
        );
    }
}
