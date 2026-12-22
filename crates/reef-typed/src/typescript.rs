//! A `.d.ts` with what each message is given, which augments the types of
//! vue-i18n and of i18next.

use std::collections::BTreeMap;

use lunarlight_codegen::{Language, Style, Writer};
use reef_config::{Framework, TypedTs};
use reef_model::{FormatId, Syntax, When};

use crate::{HEADER, Kind, Messages, Typed};

/// The `.d.ts` of `messages`, as `settings` asks for it.
///
/// - `ReefMessages` has a member for each key, with what the message is
///   given: an object of its arguments by name, a `count` where the catalog
///   chooses its text by one, `Record<string, never>` where it takes nothing,
///   and `Record<string, unknown>` where that is not known. `ReefKey` is
///   each key.
/// - For vue-i18n, `DefineLocaleMessage` holds the keys of the vue-i18n and
///   ICU catalogs, nested at each `.`, as the source catalogs are.
/// - For i18next, `CustomTypeOptions` names the default namespace and holds
///   the keys of the i18next and ICU catalogs in their namespaces, each plural
///   form under its suffix (`_one`, `_ordinal_one`). A plain message's type is
///   its text, from which i18next's own types read what `t` is given.
///
/// A key that is also the start of another, `a` beside `a.b`, keeps the other
/// whole beside it: `"a.b"`.
#[must_use]
pub fn typescript(messages: &Messages, settings: &TypedTs) -> String {
    let vue = settings.frameworks.contains(&Framework::VueI18n);
    let i18next = settings.frameworks.contains(&Framework::I18next);
    let mut writer = Writer::new(Language::TypeScript);
    writer.comment(HEADER).blank();
    for (augmented, module) in [(i18next, "i18next"), (vue, "vue-i18n")] {
        if augmented {
            writer.line(&format!("import {};", literal(module)));
        }
    }
    if vue || i18next {
        writer.blank();
    }
    writer.doc("What each message is given, by its key.");
    writer.open("export interface ReefMessages {");
    for typed in &messages.list {
        documented(&mut writer, typed);
        let key = literal(typed.key.as_str());
        writer.line(&format!("{key}: {};", given(typed)));
    }
    writer.close("}").blank();
    writer.doc("The key of a message.");
    writer.line("export type ReefKey = keyof ReefMessages;");
    let of = |format: FormatId| {
        messages
            .list
            .iter()
            .filter(move |typed| [format, FormatId::IcuJson].contains(&typed.format))
    };
    if vue {
        writer.blank();
        writer.open(&format!("declare module {} {{", literal("vue-i18n")));
        writer.open("export interface DefineLocaleMessage {");
        let mut tree = BTreeMap::new();
        for typed in of(FormatId::VueI18n) {
            insert(&mut tree, typed.key.as_str(), typed);
        }
        write(&mut writer, &tree, false);
        writer.close("}").close("}");
    }
    if i18next {
        writer.blank();
        writer.open(&format!("declare module {} {{", literal("i18next")));
        writer.open("interface CustomTypeOptions {");
        writer.line(&format!("defaultNS: {};", literal(&settings.namespace)));
        writer.open("resources: {");
        let mut spaces: BTreeMap<&str, BTreeMap<String, Node<'_>>> = BTreeMap::new();
        for typed in of(FormatId::I18next) {
            let key = typed.key.as_str();
            let (space, key) = key.split_once(':').unwrap_or((&settings.namespace, key));
            insert(spaces.entry(space).or_default(), key, typed);
        }
        for (space, tree) in &spaces {
            writer.open(&format!("{}: {{", literal(space)));
            write(&mut writer, tree, true);
            writer.close("};");
        }
        writer.close("};").close("}").close("}");
    }
    writer.finish()
}

/// A key's part, and what is under it.
enum Node<'m> {
    /// A message.
    Leaf(&'m Typed),
    /// The parts that follow it.
    Branch(BTreeMap<String, Node<'m>>),
}

/// Puts `typed` at `path` in `level`, a level for each `.`. Where a message is
/// at a part of the path already, the rest is put beside it whole. The keys
/// come in their order, so a message comes before every key it starts.
fn insert<'m>(level: &mut BTreeMap<String, Node<'m>>, path: &str, typed: &'m Typed) {
    let Some((head, rest)) = path.split_once('.') else {
        level.entry(path.to_owned()).or_insert(Node::Leaf(typed));
        return;
    };
    if matches!(level.get(head), Some(Node::Leaf(_))) {
        level.entry(path.to_owned()).or_insert(Node::Leaf(typed));
    } else if let Node::Branch(next) = level
        .entry(head.to_owned())
        .or_insert_with(|| Node::Branch(BTreeMap::new()))
    {
        insert(next, rest, typed);
    }
}

/// Writes the members of `level`. For i18next, a plain message's type is its
/// text, and a plural's forms are each under their own suffix.
fn write(writer: &mut Writer, level: &BTreeMap<String, Node<'_>>, i18next: bool) {
    for (name, node) in level {
        match node {
            Node::Branch(next) => {
                writer.open(&format!("{}: {{", literal(name)));
                write(writer, next, i18next);
                writer.close("};");
            }
            Node::Leaf(typed) if i18next => {
                // A plain message's type is its text, which says it already.
                if typed.syntax != Syntax::Plain {
                    documented(writer, typed);
                }
                for (name, text) in forms(name, typed) {
                    let value = match typed.syntax {
                        Syntax::Plain => literal(text),
                        Syntax::Icu | Syntax::Mf2 => "string".to_owned(),
                    };
                    writer.line(&format!("{}: {value};", literal(&name)));
                }
            }
            Node::Leaf(typed) => {
                documented(writer, typed);
                writer.line(&format!("{}: string;", literal(name)));
            }
        }
    }
}

/// The keys i18next keeps a message's texts under: a plural form's under its
/// suffix, and any other message's under `name`, with its first text.
fn forms<'m>(name: &str, typed: &'m Typed) -> Vec<(String, &'m str)> {
    let suffixed: Option<Vec<(String, &str)>> = typed
        .variants
        .iter()
        .map(|variant| match variant.when.as_slice() {
            [When::Plural(category)] => Some((format!("{name}_{category}"), variant.text.as_str())),
            [When::Ordinal(category)] => {
                Some((format!("{name}_ordinal_{category}"), variant.text.as_str()))
            }
            _ => None,
        })
        .collect();
    match suffixed {
        Some(forms) if typed.counted => forms,
        _ => {
            let text = typed.variants.first().map_or("", |variant| &variant.text);
            vec![(name.to_owned(), text)]
        }
    }
}

/// Writes the doc comment of `typed`: what it says, where it says anything.
fn documented(writer: &mut Writer, typed: &Typed) {
    let doc = typed.doc();
    if !doc.trim().is_empty() {
        writer.doc(&doc);
    }
}

/// What `typed` is given, as a type.
fn given(typed: &Typed) -> String {
    let Some(arguments) = &typed.arguments else {
        return "Record<string, unknown>".to_owned();
    };
    if arguments.is_empty() {
        return "Record<string, never>".to_owned();
    }
    let members: Vec<String> = arguments
        .iter()
        .map(|(name, kind)| {
            let ty = match kind {
                Kind::Text => "string",
                Kind::Number => "number",
                Kind::Date => "Date | number",
                Kind::Any => "string | number",
            };
            format!("{}: {ty}", literal(name))
        })
        .collect();
    format!("{{ {} }}", members.join("; "))
}

/// `text` as a TypeScript string literal, in double quotes as Prettier writes
/// one.
fn literal(text: &str) -> String {
    Language::TypeScript.literal(text, Style::default())
}
