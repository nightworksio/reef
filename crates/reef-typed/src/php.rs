//! A class with a constant for each key, and a `PHPStan` stub that holds
//! Laravel's helpers to those keys.

use lunarlight_codegen::{Casing, Language, Place, Quote, Style, Writer};
use reef_config::TypedPhp;

use crate::names::{Names, Naming};
use crate::{HEADER, Messages};

/// The two files [`php`] writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Php {
    /// The class, for `TypedPhp::out`.
    pub class: String,
    /// The stub, for `TypedPhp::stub`.
    pub stub: String,
}

/// The class and the stub of `messages`, as `settings` asks for them.
///
/// - The class is final, with a constant for each key, named in upper snake
///   case (`auth.failed` is `AUTH_FAILED`), whose value is the key and whose
///   doc comment is the message.
/// - The stub gives `__()` and `trans()` the class's constants as their
///   keys (`Keys::*`), so that `PHPStan` names a key that is not there, and
///   `trans_choice()` the keys that choose their text by a count. Laravel's
///   own types of what each answers are kept.
///
/// # Errors
///
/// Each key that gives no constant's name, or the same as another, and a
/// class whose name PHP keeps for itself.
pub fn php(messages: &Messages, settings: &TypedPhp) -> Result<Php, Vec<Naming>> {
    let (namespace, name) = settings
        .class
        .rsplit_once('\\')
        .map_or(("", settings.class.as_str()), |(namespace, name)| {
            (namespace, name)
        });
    let mut wrong = Vec::new();
    if Language::Php.is_reserved(name, Place::Type) {
        wrong.push(Naming::Reserved {
            language: Language::Php,
            name: name.to_owned(),
        });
    }
    let mut names = Names::new(Language::Php, Casing::ScreamingSnake, Place::Member);
    let constants: Vec<String> = messages
        .list
        .iter()
        .map(|typed| {
            let key = typed.key.as_str();
            names.name(key, format!("the key `{key}`"))
        })
        .collect();
    names.check(&mut wrong);
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let mut writer = Writer::new(Language::Php);
    writer.line("<?php").blank().comment(HEADER).blank();
    writer.line("declare(strict_types=1);").blank();
    if !namespace.is_empty() {
        writer.line(&format!("namespace {namespace};")).blank();
    }
    writer.doc("The key of each message, for `__()`, `trans()` and `trans_choice()`.");
    writer.line(&format!("final class {name}")).open("{");
    for (typed, constant) in messages.list.iter().zip(&constants) {
        let doc = typed.doc();
        if !doc.trim().is_empty() {
            writer.doc(&doc);
        }
        let key = literal(typed.key.as_str());
        writer.line(&format!("public const {constant} = {key};"));
    }
    writer.close("}");
    Ok(Php {
        class: writer.finish(),
        stub: stub(messages, &settings.class),
    })
}

/// The stub of Laravel's helpers, with the keys of `class` and the plurals of
/// `messages`.
fn stub(messages: &Messages, class: &str) -> String {
    let keys = format!("\\{class}::*");
    let counted: Vec<String> = messages
        .list
        .iter()
        .filter(|typed| typed.counted)
        .map(|typed| literal(typed.key.as_str()))
        .collect();
    let mut writer = Writer::new(Language::Php);
    writer.line("<?php").blank().comment(HEADER).blank();
    let replace = "@param array<string, mixed> $replace";
    let locale = "@param string|null $locale";
    writer.doc(&format!(
        "@param {keys}|null $key\n{replace}\n{locale}\n@return string|array<array-key, mixed>|null"
    ));
    writer.line("function __($key = null, $replace = [], $locale = null) {}");
    writer.blank();
    writer.doc(&format!(
        "@param {keys}|null $key\n{replace}\n{locale}\n\
         @return ($key is null ? \\Illuminate\\Contracts\\Translation\\Translator : \
         string|array<array-key, mixed>)"
    ));
    writer.line("function trans($key = null, $replace = [], $locale = null) {}");
    if !counted.is_empty() {
        writer.blank();
        writer.doc(&format!(
            "@param {} $key\n@param \\Countable|int|float|array<array-key, mixed> $number\n\
             {replace}\n{locale}\n@return string",
            counted.join("|")
        ));
        writer.line("function trans_choice($key, $number, array $replace = [], $locale = null) {}");
    }
    writer.finish()
}

/// `text` as a PHP string literal, in single quotes as PSR-12 code writes one.
fn literal(text: &str) -> String {
    Language::Php.literal(text, Style::default().prefer(Quote::Single))
}
