//! `stringsdict`: Apple's `.stringsdict` files, which Reef reads and does not
//! write.

use reef_model::{Catalog, Entry, Key, Locale, Message, Variant, When};

use lunarlight_xml::{Doctype, Element};

use crate::xcstrings::SUBSTITUTION;
use crate::{Change, Error, File, Format, Order, xml};

/// A property list of plural and device rules, which String Catalogs replace.
///
/// A message is told apart as it is in a String Catalog: its format is the
/// text without a condition, and each case of the variable `name` in it is a
/// variant of the substitution `name`, by plural category. A message that
/// varies by device or by width is told by `device` or `width`.
pub(crate) struct Stringsdict;

const FORMAT: &str = "NSStringLocalizedFormatKey";
const SPEC: &str = "NSStringFormatSpecTypeKey";
const PLURAL: &str = "NSStringPluralRuleType";
const DEVICE: &str = "NSStringDeviceSpecificRuleType";
const WIDTH: &str = "NSStringVariableWidthRuleType";

impl Format for Stringsdict {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let root = xml::root(file.text, Doctype::Named)?;
        if root.name() != "plist" {
            let what = "the root element is not `<plist>`";
            return Err(Error::at(file.text, root.outer().start, what));
        }
        let messages = root.children().find(|child| child.name() == "dict");
        let entries = messages
            .into_iter()
            .flat_map(dict)
            .filter_map(|(key, value)| {
                let variants = variants(value);
                (!variants.is_empty()).then(|| Entry {
                    key: Key::new(key),
                    message: Message {
                        syntax: file.files.syntax,
                        variants,
                    },
                    description: None,
                    state: None,
                    references: Vec::new(),
                })
            });
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            namespace: None,
            entries: entries.collect(),
        }])
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n</dict>\n</plist>\n".to_owned()
    }

    fn write_in(&self, _: &File<'_>, _: &[Change], _: Order<'_>) -> Result<String, Error> {
        Err(Error::ReadOnly)
    }
}

/// The texts of one message.
fn variants(message: &Element<'_>) -> Vec<Variant> {
    if message.name() != "dict" {
        return Vec::new();
    }
    let mut variants = Vec::new();
    let mut add = |when: Vec<When>, text: &Element<'_>| {
        if text.name() == "string" {
            variants.push(Variant {
                when,
                text: text.text(),
            });
        }
    };
    let is = |what: &str, value: &str| When::Is {
        what: what.to_owned(),
        value: value.to_owned(),
    };
    for (name, value) in dict(message) {
        let cases = || {
            dict(value)
                .into_iter()
                .filter(|(case, _)| !case.starts_with("NSString"))
        };
        match name.as_str() {
            FORMAT => add(Vec::new(), value),
            DEVICE => cases().for_each(|(device, text)| add(vec![is("device", &device)], text)),
            WIDTH => cases().for_each(|(width, text)| add(vec![is("width", &width)], text)),
            _ => {
                let rule = dict(value);
                let plural = rule
                    .iter()
                    .any(|(key, kind)| key == SPEC && kind.text() == PLURAL);
                if plural {
                    for (category, text) in cases() {
                        add(vec![is(SUBSTITUTION, &name), When::Plural(category)], text);
                    }
                }
            }
        }
    }
    variants
}

/// The names of a `<dict>` with their values, in order.
fn dict<'d, 't>(element: &'d Element<'t>) -> Vec<(String, &'d Element<'t>)> {
    let mut found = Vec::new();
    let mut key = None;
    for child in element.children() {
        if child.name() == "key" {
            key = Some(child.text());
        } else if let Some(key) = key.take() {
            found.push((key, child));
        }
    }
    found
}
