//! The words that address the reader formally and informally, per language.
//!
//! They are the preset of a style guide's `[markers]`, and they are a
//! heuristic: German `Sie` at the start of a sentence may be "they", and
//! French `vous` is also plural. A word written with a capital is found only
//! as it is written, and one in lower case in any case.

/// The formal and the informal words of `language`, a language subtag. A
/// language not listed has none, and a style guide names them itself.
pub(crate) fn preset(language: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match language {
        "cs" => (
            &["Vy", "Vás", "Vám", "Váš", "Vaše"],
            &["ty", "tebe", "tobě", "tvůj", "tvoje"],
        ),
        "de" => (
            &[
                "Sie", "Ihnen", "Ihr", "Ihre", "Ihrem", "Ihren", "Ihrer", "Ihres",
            ],
            &[
                "du", "dich", "dir", "dein", "deine", "deinem", "deinen", "deiner", "deines",
            ],
        ),
        "es" => (&["usted", "ustedes"], &["tú", "ti", "contigo", "tus"]),
        "fr" => (&["vous", "votre", "vos"], &["tu", "toi", "ton", "tes"]),
        "it" => (
            &["Lei", "Suo", "Sua", "Suoi", "Sue"],
            &["tu", "ti", "tuo", "tua", "tuoi", "tue"],
        ),
        "nl" => (&["u", "uw"], &["je", "jij", "jou", "jouw"]),
        "pl" => (
            &["Pan", "Pani", "Pana", "Panu", "Panią", "Państwo"],
            &["ty", "ciebie", "cię", "tobie", "twój", "twoja", "twoje"],
        ),
        "pt" => (
            &["o senhor", "a senhora"],
            &["tu", "teu", "tua", "teus", "tuas"],
        ),
        "ro" => (&["dumneavoastră", "dvs."], &["tu", "tău", "tine"]),
        "ru" => (
            &["Вы", "Вас", "Вам", "Ваш", "Ваша", "Ваше"],
            &["ты", "тебя", "тебе", "твой", "твоя", "твоё"],
        ),
        "uk" => (
            &["Ви", "Вас", "Вам", "Ваш", "Ваша", "Ваше"],
            &["ти", "тебе", "тобі", "твій", "твоя", "твоє"],
        ),
        _ => (&[], &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_language_has_words_of_both_kinds() {
        for language in [
            "cs", "de", "es", "fr", "it", "nl", "pl", "pt", "ro", "ru", "uk",
        ] {
            let (formal, informal) = preset(language);
            assert!(!formal.is_empty() && !informal.is_empty(), "{language}");
        }
        assert_eq!(preset("ja"), (&[][..], &[][..]));
    }
}
