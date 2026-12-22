//! The messages of the source catalogs, by key.
//!
//! Written by `reef typed` from the source catalogs. Edit them, not this file.

/// A message to show: its key, and what it is given.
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
}

/// Every key, in order.
pub static KEYS: [&str; 32] = [
    "Hello %s",
    "It's $5 */ ?> now",
    "Welcome back, :name!",
    "app.greeting",
    "app.title",
    "app.title.long",
    "app.title.short",
    "auth.apples",
    "auth.class",
    "auth.failed",
    "auth.throttle",
    "bad",
    "cart.items",
    "common:broken",
    "common:item",
    "common:place",
    "common:price",
    "common:save",
    "common:welcome",
    "empty",
    "files",
    "kind",
    "link",
    "nav.home",
    "odd",
    "score",
    "songs",
    "steps.0",
    "steps.1",
    "tax::page.rate",
    "tax::page.title",
    "when",
];

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn hello_s(arguments: ::std::vec::Vec<(&'static str, Argument)>) -> Message {
    Message { key: "Hello %s", arguments }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn it_s_5_now() -> Message {
    Message {
        key: "It's $5 */ ?> now",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn welcome_back_name(name: &str) -> Message {
    Message {
        key: "Welcome back, :name!",
        arguments: ::std::vec![
            ("name", Argument::Text(name.to_owned())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn app_greeting(argument_0: &str, name: &str) -> Message {
    Message {
        key: "app.greeting",
        arguments: ::std::vec![
            ("0", Argument::Text(argument_0.to_owned())),
            ("name", Argument::Text(name.to_owned())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn app_title() -> Message {
    Message {
        key: "app.title",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn app_title_long() -> Message {
    Message {
        key: "app.title.long",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn app_title_short() -> Message {
    Message {
        key: "app.title.short",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn auth_apples(count: impl ::std::convert::Into<f64>) -> Message {
    Message {
        key: "auth.apples",
        arguments: ::std::vec![
            ("count", Argument::Number(count.into())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn auth_class() -> Message {
    Message {
        key: "auth.class",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn auth_failed() -> Message {
    Message {
        key: "auth.failed",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn auth_throttle(seconds: &str) -> Message {
    Message {
        key: "auth.throttle",
        arguments: ::std::vec![
            ("seconds", Argument::Text(seconds.to_owned())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn bad(arguments: ::std::vec::Vec<(&'static str, Argument)>) -> Message {
    Message { key: "bad", arguments }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn cart_items(count: impl ::std::convert::Into<f64>) -> Message {
    Message {
        key: "cart.items",
        arguments: ::std::vec![
            ("count", Argument::Number(count.into())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn common_broken(arguments: ::std::vec::Vec<(&'static str, Argument)>) -> Message {
    Message { key: "common:broken", arguments }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn common_item(count: impl ::std::convert::Into<f64>) -> Message {
    Message {
        key: "common:item",
        arguments: ::std::vec![
            ("count", Argument::Number(count.into())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn common_place(count: impl ::std::convert::Into<f64>) -> Message {
    Message {
        key: "common:place",
        arguments: ::std::vec![
            ("count", Argument::Number(count.into())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn common_price(amount: impl ::std::convert::Into<f64>, day: ::std::time::SystemTime) -> Message {
    Message {
        key: "common:price",
        arguments: ::std::vec![
            ("amount", Argument::Number(amount.into())),
            ("day", Argument::Date(day)),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn common_save() -> Message {
    Message {
        key: "common:save",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn common_welcome(name: &str) -> Message {
    Message {
        key: "common:welcome",
        arguments: ::std::vec![
            ("name", Argument::Text(name.to_owned())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn empty() -> Message {
    Message {
        key: "empty",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn files(count: impl ::std::convert::Into<f64>) -> Message {
    Message {
        key: "files",
        arguments: ::std::vec![
            ("count", Argument::Number(count.into())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn kind(gender: &str, said: impl ::std::convert::Into<f64>) -> Message {
    Message {
        key: "kind",
        arguments: ::std::vec![
            ("gender", Argument::Text(gender.to_owned())),
            ("said", Argument::Number(said.into())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn link() -> Message {
    Message {
        key: "link",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn nav_home() -> Message {
    Message {
        key: "nav.home",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn odd(x: impl ::std::convert::Into<f64>, y: &str) -> Message {
    Message {
        key: "odd",
        arguments: ::std::vec![
            ("x", Argument::Number(x.into())),
            ("y", Argument::Text(y.to_owned())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn score(argument_1: impl ::std::convert::Into<f64>, argument_2: &str, argument_3: ::std::time::SystemTime) -> Message {
    Message {
        key: "score",
        arguments: ::std::vec![
            ("1", Argument::Number(argument_1.into())),
            ("2", Argument::Text(argument_2.to_owned())),
            ("3", Argument::Date(argument_3)),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn songs(argument_1: impl ::std::convert::Into<f64>, count: impl ::std::convert::Into<f64>) -> Message {
    Message {
        key: "songs",
        arguments: ::std::vec![
            ("1", Argument::Number(argument_1.into())),
            ("count", Argument::Number(count.into())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn steps_0() -> Message {
    Message {
        key: "steps.0",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn steps_1() -> Message {
    Message {
        key: "steps.1",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn tax_page_rate() -> Message {
    Message {
        key: "tax::page.rate",
        arguments: ::std::vec::Vec::new(),
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn tax_page_title(name: &str) -> Message {
    Message {
        key: "tax::page.title",
        arguments: ::std::vec![
            ("name", Argument::Text(name.to_owned())),
        ],
    }
}

/// A message of the catalogs, with what it is given.
#[must_use]
pub fn when(at: ::std::time::SystemTime, who: &str) -> Message {
    Message {
        key: "when",
        arguments: ::std::vec![
            ("at", Argument::Date(at)),
            ("who", Argument::Text(who.to_owned())),
        ],
    }
}
