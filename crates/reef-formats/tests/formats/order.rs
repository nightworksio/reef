//! Where a new translation goes: beside what it is beside in the source
//! language, in every format whose files have an order of their own.

use reef_formats::{Change, File, Order, places};
use reef_model::{
    CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant, When,
};

fn tag(tag: &str) -> Locale {
    tag.parse().expect("it is a tag")
}

fn message(key: &str, text: &str) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Plain, text),
        description: None,
        state: None,
        references: Vec::new(),
    }
}

/// The Dutch file of `format` at `path` that holds `text`, with each of `new`
/// written into it, where the source has the keys `order`.
fn put((format, path): (FormatId, &str), text: &str, order: &[&str], new: &[Entry]) -> String {
    let files = CatalogFiles {
        format,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        namespace: None,
        front_matter: vec![],
        states: None,
    };
    let project = Project {
        source: tag("en"),
        locales: vec![tag("nl")],
        catalogs: vec![],
        roots: vec![],
    };
    let place = &places(&project, &files, &[path.replace("{locale}", "nl")])[0];
    let file = File {
        files: &files,
        place,
        source: &project.source,
        text,
    };
    let order: Vec<Key> = order.iter().map(|key| Key::new(*key)).collect();
    let put = |locale: &Locale, entry: &Entry| Change::Put {
        locale: locale.clone(),
        entry: entry.clone(),
    };
    let changes = new.iter().flat_map(|entry| {
        // XLIFF keeps the source beside each translation.
        let source = (format == FormatId::Xliff).then(|| put(&project.source, entry));
        source.into_iter().chain([put(&tag("nl"), entry)])
    });
    let changes: Vec<Change> = changes.collect();
    let format = reef_formats::format(format).expect("it is a format");
    let written = format.write_in(&file, &changes, Order::of(&order));
    written.expect("it is written")
}

const PHP: (FormatId, &str) = (FormatId::LaravelPhp, "lang/{locale}/a.php");

/// A PHP file of `lines` with `new` written into it, each a key and its text.
fn php(lines: &[&str], order: &[&str], new: &[(&str, &str)]) -> Vec<String> {
    let text = format!("<?php\n\nreturn [\n{}\n];\n", lines.join("\n"));
    let new: Vec<Entry> = new.iter().map(|(key, text)| message(key, text)).collect();
    let written = put(PHP, &text, order, &new);
    let lines = written.strip_prefix("<?php\n\nreturn [\n");
    let lines = lines.and_then(|lines| lines.strip_suffix("\n];\n"));
    let lines = lines.expect("nothing around them is changed").lines();
    lines.map(str::to_owned).collect()
}

const ORDER: &[&str] = &["a.t", "a.p", "a.d", "a.b"];

#[test]
fn a_new_key_of_php_goes_after_the_one_before_it() {
    let (t, d, b) = ("    't' => 'T',", "    'd' => 'D',", "    'b' => 'B',");
    let p = "    'p' => 'P',";
    let new = &[("a.p", "P")][..];
    assert_eq!(php(&[t, d, b], ORDER, new), [t, p, d, b]);
    // What is written between two is about the latter.
    let about = ["", "    // Later.", "    /** The day. */"];
    let lines = [&[t][..], &about, &[d]].concat();
    let expected = [&[t, p][..], &about, &[d]].concat();
    assert_eq!(php(&lines, ORDER, new), expected);
    let own = "    't' => 'T', // of the page";
    assert_eq!(php(&[own, d], ORDER, new), [own, p, d]);
    // Where a comment goes on to the next line, it is that one's.
    let opened = "    't' => 'T', /* of";
    let (closed, d_too) = ("       the day */", "    'd' => 'D',");
    assert_eq!(
        php(&[opened, closed, d_too], ORDER, new),
        [opened, closed, p, d_too]
    );
    // The last may have no comma.
    assert_eq!(
        php(&[d, "    't' => 'T'"], ORDER, new),
        [d, t, "    'p' => 'P'"]
    );
    // The order of the source is kept in a file whose keys happen to be sorted.
    assert_eq!(
        php(
            &["    'a' => 'A',", b],
            &["a.b", "a.a", "a.aa"],
            &[("a.aa", "AA")]
        ),
        ["    'a' => 'A',", "    'aa' => 'AA',", b]
    );
    assert_eq!(
        php(&[b, d], &["a.d", "a.c", "a.b"], &[("a.c", "C")]),
        [b, d, "    'c' => 'C',"]
    );
}

#[test]
fn a_new_key_of_php_goes_before_the_next_where_none_is_before_it() {
    let (d, b) = ("    'd' => 'D',", "    'b' => 'B',");
    let (doc, p) = ("    /** The day. */", "    'p' => 'P',");
    let new = &[("a.p", "P")][..];
    assert_eq!(php(&[doc, d, b], ORDER, new), [p, doc, d, b]);
    assert_eq!(php(&[b, d], ORDER, new), [b, p, d]);
    // Several, each after the one before it.
    assert_eq!(
        php(&[d], ORDER, &[("a.t", "T"), ("a.p", "P"), ("a.b", "B")]),
        ["    't' => 'T',", p, d, b]
    );
    // One the source does not have, or that is beside nothing, goes last.
    assert_eq!(
        php(&[d, b], ORDER, &[("a.x", "X")]),
        [d, b, "    'x' => 'X',"]
    );
    assert_eq!(
        php(&["    'z' => 'Z',", "    'y' => 'Y',"], ORDER, new),
        ["    'z' => 'Z',", "    'y' => 'Y',", p]
    );
}

#[test]
fn a_new_key_of_php_goes_beside_those_of_its_group() {
    let order = ["a.m.t", "a.m.p", "a.m.d", "a.n.x", "a.mm", "a.o"];
    let group = [
        "    'm' => [",
        "        't' => 'T',",
        "        'd' => 'D',",
        "    ],",
    ];
    let last = "    'o' => 'O',";
    let lines = [&group[..], &[last]].concat();
    let mut expected = lines.clone();
    expected.insert(2, "        'p' => 'P',");
    assert_eq!(php(&lines, &order, &[("a.m.p", "P")]), expected);
    // A group of its own goes after the group before it, and a key after that.
    let mut expected = lines.clone();
    let own = [
        "    'n' => [",
        "        'x' => 'X',",
        "    ],",
        "    'mm' => 'MM',",
    ];
    expected.splice(4..4, own);
    assert_eq!(
        php(&lines, &order, &[("a.n.x", "X"), ("a.mm", "MM")]),
        expected
    );
    // The nearest before it is in another group, and is no place in this one.
    let other = ["    'n' => [", "        'x' => 'X',", "    ],"];
    let lines = [&other[..], &[group[0], group[2], group[3]]].concat();
    let mut expected = lines.clone();
    expected.insert(4, "        'p' => 'P',");
    let order = ["a.n.x", "a.m.p", "a.m.d"];
    assert_eq!(php(&lines, &order, &[("a.m.p", "P")]), expected);
    let order = ["a.m.t", "a.m.p", "a.m.d"];
    // Names with dots in them lead to one element.
    let (t, d) = ("    'm.t' => 'T',", "    'm.d' => 'D',");
    assert_eq!(
        php(&[t, d], &order, &[("a.m.p", "P")]),
        [t, "    'm.p' => 'P',", d]
    );
}

#[test]
fn a_new_key_of_php_on_one_line_goes_there_too() {
    let of = |text: &str, key: &str| put(PHP, text, ORDER, &[message(key, "New")]);
    let text = "<?php return ['t' => 'T', 'd' => 'D'];\n";
    assert_eq!(
        of(text, "a.p"),
        "<?php return ['t' => 'T', 'p' => 'New', 'd' => 'D'];\n"
    );
    let text = "<?php return ['d' => 'D', 'b' => 'B'];\n";
    assert_eq!(
        of(text, "a.p"),
        "<?php return ['p' => 'New', 'd' => 'D', 'b' => 'B'];\n"
    );
}

#[test]
fn a_new_name_of_json_goes_beside_the_one_it_is_beside() {
    let of = |format, path, text: &str, order: &[&str], new: &[(&str, &str)]| {
        let new: Vec<Entry> = new.iter().map(|(key, text)| message(key, text)).collect();
        put((format, path), text, order, &new)
    };
    let laravel = |text: &str, new: &[(&str, &str)]| {
        of(
            FormatId::LaravelJson,
            "lang/{locale}.json",
            text,
            &["T", "P", "D"],
            new,
        )
    };
    assert_eq!(
        laravel("{\n  \"T\": \"t\",\n\n  \"D\": \"d\"\n}\n", &[("P", "p")]),
        "{\n  \"T\": \"t\",\n  \"P\": \"p\",\n\n  \"D\": \"d\"\n}\n"
    );
    assert_eq!(
        laravel("{\"D\": \"d\"}", &[("T", "t"), ("P", "p")]),
        "{\"T\": \"t\",\"P\": \"p\",\"D\": \"d\"}"
    );
    for (format, path) in [
        (FormatId::IcuJson, "m/{locale}.json"),
        (FormatId::VueI18n, "m/{locale}.json"),
        (FormatId::I18next, "m/{locale}.json"),
    ] {
        let order = ["m.t", "m.p", "m.d", "n.x", "o"];
        let text = "{\"m\": {\"t\": \"T\",\"d\": \"D\"},\"o\": \"O\"}";
        assert_eq!(
            of(format, path, text, &order, &[("m.p", "P"), ("n.x", "X")]),
            "{\"m\": {\"t\": \"T\",\"p\": \"P\",\"d\": \"D\"},\"n\": {\"x\": \"X\"},\"o\": \"O\"}",
            "{format:?}"
        );
        // A message that is in no object on the way says nothing of the place.
        let text = "{\"o\": \"O\",\"m\": {\"z\": \"Z\",\"y\": \"Y\"}}";
        assert_eq!(
            of(format, path, text, &order, &[("m.p", "P")]),
            "{\"o\": \"O\",\"m\": {\"z\": \"Z\",\"y\": \"Y\",\"p\": \"P\"}}",
            "{format:?}"
        );
    }
    // In a namespace, by the name the file gives.
    let namespaced = [
        (FormatId::IcuJson, ["app.t", "app.p", "app.d"]),
        (FormatId::I18next, ["app:t", "app:p", "app:d"]),
    ];
    for (format, order) in namespaced {
        assert_eq!(
            of(
                format,
                "m/{locale}/app.json",
                "{\"t\": \"T\",\"d\": \"D\"}",
                &order,
                &[(order[1], "P")]
            ),
            "{\"t\": \"T\",\"p\": \"P\",\"d\": \"D\"}",
            "{format:?}"
        );
    }
}

fn plurals(key: &str) -> Entry {
    let variant = |category: &str| Variant {
        when: vec![When::Plural(category.to_owned())],
        text: category.to_owned(),
    };
    Entry {
        message: Message {
            syntax: Syntax::Plain,
            variants: vec![variant("one"), variant("other")],
        },
        ..message(key, "")
    }
}

#[test]
fn the_plural_forms_of_i18next_stay_together() {
    let i18next = (FormatId::I18next, "m/{locale}.json");
    let order = ["t", "p", "d"];
    let text = "{\"t_one\": \"1\",\"t_other\": \"n\",\"d_one\": \"1\",\"d_other\": \"n\"}";
    let p = "\"p_one\": \"one\",\"p_other\": \"other\",";
    assert_eq!(
        put(i18next, text, &order, &[plurals("p")]),
        text.replace("\"d_one\"", &format!("{p}\"d_one\""))
    );
    let text = "{\"x\": \"X\",\"d_one\": \"1\",\"d_other\": \"n\"}";
    assert_eq!(
        put(i18next, text, &order, &[plurals("p")]),
        text.replace("\"d_one\"", &format!("{p}\"d_one\""))
    );
}

#[test]
fn a_new_message_of_arb_goes_after_what_is_said_of_the_one_before_it() {
    let arb = (FormatId::Arb, "l10n/app_{locale}.arb");
    let text = "{\"t\": \"T\",\"@t\": {},\"d\": \"D\",\"@x\": {}}";
    let order = ["t", "p", "d", "b"];
    assert_eq!(
        put(arb, text, &order, &[message("p", "P")]),
        "{\"t\": \"T\",\"@t\": {},\"p\": \"P\",\"d\": \"D\",\"@x\": {}}"
    );
    let described = Entry {
        description: Some("Of the page".to_owned()),
        ..message("p", "P")
    };
    assert_eq!(
        put(arb, text, &order, &[described.clone(), message("b", "B")]),
        "{\"t\": \"T\",\"@t\": {},\"p\": \"P\",\"@p\": {\"description\": \"Of the page\"},\
         \"d\": \"D\",\"b\": \"B\",\"@x\": {}}"
    );
    assert_eq!(
        put(arb, "{\"x\": \"X\",\"@x\": {}}", &order, &[described]),
        "{\"x\": \"X\",\"@x\": {},\"p\": \"P\",\"@p\": {\"description\": \"Of the page\"}}"
    );
}

#[test]
fn a_new_message_of_gettext_goes_beside_the_one_it_is_beside() {
    let po = (FormatId::Po, "po/{locale}.po");
    let head = "msgid \"\"\nmsgstr \"Language: nl\\n\"\n\n";
    let unit = |id: &str| format!("msgid \"{id}\"\nmsgstr \"{}\"\n", id.to_lowercase());
    let of = |units: &[String], new: &[&str]| {
        let text = format!("{head}{}", units.join("\n"));
        let new = new.iter().map(|key| message(key, &key.to_lowercase()));
        let order = ["T", "P", "D", "B"];
        let written = put(po, &text, &order, &new.collect::<Vec<_>>());
        written.strip_prefix(head).map(str::to_owned)
    };
    let all = |units: &[String]| Some(units.join("\n"));
    let commented = format!("# Of the day.\n{}", unit("D"));
    assert_eq!(
        of(&[unit("T"), commented.clone()], &["P"]),
        all(&[unit("T"), unit("P"), commented.clone()])
    );
    assert_eq!(
        of(&[commented.clone(), unit("X")], &["T", "P"]),
        all(&[unit("T"), unit("P"), commented, unit("X")])
    );
    assert_eq!(
        of(&[unit("X"), unit("T"), unit("D")], &["P"]),
        all(&[unit("X"), unit("T"), unit("P"), unit("D")])
    );
    // What is no longer used is no place.
    let old = "#~ msgid \"T\"\n#~ msgstr \"t\"\n".to_owned();
    assert_eq!(
        of(&[unit("X"), old.clone()], &["P"]),
        all(&[unit("X"), unit("P"), old])
    );
}

#[test]
fn a_new_unit_of_xliff_goes_beside_the_one_it_is_beside() {
    let xliff = (FormatId::Xliff, "messages.{locale}.xlf");
    let unit = |id: &str| {
        format!(
            "\n      <trans-unit id=\"{id}\">\n        <source>{id}</source>\n        \
             <target>{id}</target>\n      </trans-unit>"
        )
    };
    let whole = |units: &[&str]| {
        let units: String = units.iter().map(|id| unit(id)).collect();
        format!(
            "<?xml version=\"1.0\"?>\n<xliff version=\"1.2\" \
             xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  <file source-language=\"en\" \
             target-language=\"nl\" datatype=\"plaintext\" original=\"a\">\n    <body>{units}\n    \
             </body>\n  </file>\n</xliff>\n"
        )
    };
    let order = ["t", "p", "d"];
    let of = |has: &[&str], new: &[&str]| {
        let new: Vec<Entry> = new.iter().map(|key| message(key, key)).collect();
        put(xliff, &whole(has), &order, &new)
    };
    assert_eq!(of(&["t", "d"], &["p"]), whole(&["t", "p", "d"]));
    assert_eq!(of(&["x", "d"], &["t", "p"]), whole(&["x", "t", "p", "d"]));
    assert_eq!(of(&["x", "a"], &["p"]), whole(&["x", "a", "p"]));
}

#[test]
fn a_new_resource_of_android_goes_beside_the_one_it_is_beside() {
    let android = (FormatId::Android, "res/values-{locale}/strings.xml");
    let line = |key: &str| format!("    <string name=\"{key}\">{key}</string>");
    let whole = |lines: &[String]| format!("<resources>\n{}\n</resources>\n", lines.join("\n"));
    let order = ["t", "p", "d", "b"];
    let of = |lines: &[String], new: &[&str]| {
        let new: Vec<Entry> = new.iter().map(|key| message(key, key)).collect();
        put(android, &whole(lines), &order, &new)
    };
    let [title, paid, due, bill, own_one] = ["t", "p", "d", "b", "x"].map(line);
    let about = "    <!-- Of the day. -->".to_owned();
    assert_eq!(
        of(&[title.clone(), about.clone(), due.clone()], &["p"]),
        whole(&[title.clone(), paid.clone(), about, due.clone()])
    );
    let own = format!("{title} <!-- Of the page. -->");
    assert_eq!(
        of(&[own.clone(), due.clone()], &["p", "b"]),
        whole(&[own, paid.clone(), due.clone(), bill])
    );
    // One that begins there and ends further down is about what comes next.
    let begun = format!("{title} <!-- Of");
    let ended = "         the day. -->".to_owned();
    assert_eq!(
        of(&[begun, ended.clone(), due.clone()], &["p"]),
        whole(&[title.clone(), format!("{paid} <!-- Of"), ended, due.clone()])
    );
    assert_eq!(
        of(&[own_one.clone(), due.clone()], &["t", "p"]),
        whole(&[own_one.clone(), title, paid.clone(), due])
    );
    assert_eq!(
        of(std::slice::from_ref(&own_one), &["p"]),
        whole(&[own_one, paid])
    );
}

#[test]
fn a_new_resource_is_put_beside_none_that_is_taken_out() {
    let files = CatalogFiles {
        format: FormatId::Android,
        path: "res/values-{locale}/strings.xml".to_owned(),
        source: None,
        syntax: Syntax::Plain,
        namespace: None,
        front_matter: vec![],
        states: None,
    };
    let project = Project {
        source: tag("en"),
        locales: vec![tag("nl")],
        catalogs: vec![],
        roots: vec![],
    };
    let place = &places(&project, &files, &["res/values-nl/strings.xml".to_owned()])[0];
    let line = |key: &str| format!("    <string name=\"{key}\">{key}</string>\n");
    let whole = |keys: &[&str]| {
        let lines: String = keys.iter().map(|key| line(key)).collect();
        format!("<resources>\n{lines}</resources>\n")
    };
    let changes = [
        Change::Remove {
            locale: tag("nl"),
            key: Key::new("t"),
        },
        Change::Put {
            locale: tag("nl"),
            entry: message("p", "p"),
        },
    ];
    let file = File {
        files: &files,
        place,
        source: &project.source,
        text: &whole(&["a", "t", "d"]),
    };
    let order = ["a", "t", "p", "d"].map(Key::new);
    let format = reef_formats::format(FormatId::Android).expect("it is a format");
    assert_eq!(
        format.write_in(&file, &changes, Order::of(&order)),
        Ok(whole(&["a", "p", "d"]))
    );
}
