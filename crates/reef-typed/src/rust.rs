//! A Rust module with a function for each key.

use lunarlight_codegen::{Casing, Language, Place, Style, Writer};

use crate::names::{Names, Naming};
use crate::{HEADER, Kind, Messages, Typed};

/// What the module says of itself and of the two types it declares.
const PRELUDE: &str = r"/// A message to show: its key, and what it is given.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// Its key, as the catalogs write it.
    pub key: &'static str,
    /// Each argument, by the name the message gives it.
    pub arguments: ::std::vec::Vec<(&'static str, Argument)>,
}

/// What an argument is.
#[derive(Debug, Clone, PartialEq)]
pub enum Argument {
    /// A text.
    Text(::std::string::String),
    /// A number: a count that chooses a plural, or one formatted as a number.
    Number(f64),
    /// A moment, formatted as a date or a time.
    Date(::std::time::SystemTime),
}";

/// The module of `messages`: `Message`, a key and its arguments, which the
/// app's own library formats; `KEYS`, every key; and a function for each key,
/// named in snake case (`auth.failed` is `auth_failed`), that takes the
/// message's arguments, a placeholder by its place as `argument_1`. A text
/// is a `&str`, a number anything that is an `f64` (a count among them) and a
/// moment a `SystemTime`. A message whose arguments are not known takes them
/// as `Message` holds them.
///
/// # Errors
///
/// Each key that gives no function's name, or the same as another, and the
/// same of the arguments of one message.
pub fn rust(messages: &Messages) -> Result<String, Vec<Naming>> {
    let mut wrong = Vec::new();
    let mut functions = Names::new(Language::Rust, Casing::Snake, Place::Function);
    let mut written = Vec::with_capacity(messages.list.len());
    for typed in &messages.list {
        let key = typed.key.as_str();
        let name = functions.name(key, format!("the key `{key}`"));
        let mut parameters = Names::new(Language::Rust, Casing::Snake, Place::Variable);
        let arguments: Vec<(String, String, Kind)> = typed
            .arguments
            .iter()
            .flatten()
            .map(|(argument, kind)| {
                let what = format!("the argument `{argument}` of `{key}`");
                // A placeholder by its place is a parameter by its number.
                let named = if argument.starts_with(|first: char| first.is_ascii_digit()) {
                    format!("argument {argument}")
                } else {
                    argument.clone()
                };
                (parameters.name(&named, what), argument.clone(), *kind)
            })
            .collect();
        parameters.check(&mut wrong);
        written.push((typed, name, arguments));
    }
    functions.check(&mut wrong);
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let mut writer = Writer::new(Language::Rust);
    writer.module_doc(&format!(
        "The messages of the source catalogs, by key.\n\n{HEADER}"
    ));
    writer
        .comment("The docs are the catalogs' texts, which are prose and not Markdown.")
        .line("#![allow(clippy::doc_markdown)]");
    writer.blank().line(PRELUDE).blank();
    let keys: Vec<String> = messages
        .list
        .iter()
        .map(|typed| literal(typed.key.as_str()))
        .collect();
    writer.doc("Every key, in order.");
    writer.open(&format!("pub static KEYS: [&str; {}] = [", keys.len()));
    for key in &keys {
        writer.line(&format!("{key},"));
    }
    writer.close("];");
    for (typed, name, arguments) in written {
        writer.blank();
        function(&mut writer, typed, &name, &arguments);
    }
    Ok(writer.finish())
}

/// Writes the function `name` of `typed`, which takes `arguments`: each with
/// its parameter's name, its own and what it is.
fn function(writer: &mut Writer, typed: &Typed, name: &str, arguments: &[(String, String, Kind)]) {
    let doc = typed.doc();
    if doc.trim().is_empty() {
        writer.doc(&format!("The message `{}`.", typed.key));
    } else {
        writer.doc(&doc);
    }
    writer.line("#[must_use]");
    let key = literal(typed.key.as_str());
    if typed.arguments.is_none() {
        let given = "arguments: ::std::vec::Vec<(&'static str, Argument)>";
        writer.open(&format!("pub fn {name}({given}) -> Message {{"));
        writer.line(&format!("Message {{ key: {key}, arguments }}"));
        writer.close("}");
        return;
    }
    let parameters: Vec<String> = arguments
        .iter()
        .map(|(parameter, _, kind)| {
            let ty = match kind {
                Kind::Text | Kind::Any => "&str",
                Kind::Number => "impl ::std::convert::Into<f64>",
                Kind::Date => "::std::time::SystemTime",
            };
            format!("{parameter}: {ty}")
        })
        .collect();
    writer.open(&format!(
        "pub fn {name}({}) -> Message {{",
        parameters.join(", ")
    ));
    writer.open("Message {");
    writer.line(&format!("key: {key},"));
    if arguments.is_empty() {
        writer.line("arguments: ::std::vec::Vec::new(),");
    } else {
        writer.open("arguments: ::std::vec![");
        for (parameter, argument, kind) in arguments {
            let value = match kind {
                Kind::Text | Kind::Any => format!("Text({parameter}.to_owned())"),
                Kind::Number => format!("Number({parameter}.into())"),
                Kind::Date => format!("Date({parameter})"),
            };
            writer.line(&format!("({}, Argument::{value}),", literal(argument)));
        }
        writer.close("],");
    }
    writer.close("}").close("}");
}

/// `text` as a Rust string literal.
fn literal(text: &str) -> String {
    Language::Rust.literal(text, Style::default())
}
