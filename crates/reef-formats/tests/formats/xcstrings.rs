use reef_formats::{Change, Error, File, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, State, Syntax, Variant,
    When,
};

use crate::golden;

fn catalog() -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Xcstrings,
        path: "**/*.xcstrings".to_owned(),
        source: None,
        syntax: Syntax::Plain,
        states: None,
        front_matter: vec![],
        namespace: None,
    }
}

fn tag(tag: &str) -> Locale {
    tag.parse().expect("it is a tag")
}

fn file<T>(text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: tag("en"),
        locales: vec![tag("nl")],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog();
    let places = places(&project, &files, &["App/Localizable.xcstrings".to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn read(text: &str) -> Result<Vec<Catalog>, Error> {
    let format = reef_formats::format(FormatId::Xcstrings).expect("it is a format");
    file(text, |file| format.read(file))
}

fn write(text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::Xcstrings).expect("it is a format");
    file(text, |file| format.write(file, changes))
}

fn entry(
    key: &str,
    variants: &[(Vec<When>, &str)],
    description: Option<&str>,
    state: Option<&str>,
) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message {
            syntax: Syntax::Plain,
            variants: variants
                .iter()
                .map(|(when, text)| Variant {
                    when: when.clone(),
                    text: (*text).to_owned(),
                })
                .collect(),
        },
        description: description.map(str::to_owned),
        state: state.map(State::new),
        references: Vec::new(),
    }
}

fn is(what: &str, value: &str) -> When {
    When::Is {
        what: what.to_owned(),
        value: value.to_owned(),
    }
}

fn plural(category: &str) -> When {
    When::Plural(category.to_owned())
}

fn put(locale: &str, entry: Entry) -> Change {
    Change::Put {
        locale: tag(locale),
        entry,
    }
}

fn remove(locale: &str, key: &str) -> Change {
    Change::Remove {
        locale: tag(locale),
        key: Key::new(key),
    }
}

const FILE: &str = r#"{
  "sourceLanguage" : "en",
  "strings" : {
    "%lld files" : {
      "comment" : "How many files.",
      "localizations" : {
        "nl" : {
          "variations" : {
            "device" : {
              "iphone" : {
                "variations" : {
                  "plural" : {
                    "one" : {
                      "stringUnit" : {
                        "state" : "translated",
                        "value" : "%lld bestand"
                      }
                    },
                    "other" : {
                      "stringUnit" : {
                        "state" : "needs_review",
                        "value" : "%lld bestanden"
                      }
                    }
                  }
                }
              },
              "other" : {
                "stringUnit" : {
                  "state" : "translated",
                  "value" : "Bestanden: %lld"
                }
              }
            }
          }
        }
      }
    },
    "%lld in %lld" : {
      "localizations" : {
        "en" : {
          "stringUnit" : {
            "state" : "new",
            "value" : "%#@a@ in %#@b@"
          },
          "substitutions" : {
            "a" : {
              "argNum" : 1,
              "formatSpecifier" : "lld",
              "variations" : {
                "plural" : {
                  "other" : {
                    "stringUnit" : {
                      "state" : "stale",
                      "value" : "%arg apps"
                    }
                  }
                }
              }
            }
          }
        }
      }
    },
    "App" : {
      "shouldTranslate" : false
    },
    "Hello" : {
      "extractionState" : "manual",
      "localizations" : {
        "de" : {
          "stringUnit" : {
            "state" : "translated",
            "value" : "Hallo"
          }
        },
        "nl" : {
          "stringUnit" : {
            "value" : "Hallo"
          }
        }
      }
    }
  },
  "version" : "1.0"
}
"#;

#[test]
fn real_files_are_kept() {
    golden::check(&catalog());
}

#[test]
fn each_language_is_a_catalog() {
    let catalog = |locale: &str, entries: Vec<Entry>| Catalog {
        path: "App/Localizable.xcstrings".to_owned(),
        locale: tag(locale),
        namespace: None,
        entries,
    };
    let files = entry(
        "%lld files",
        &[
            (vec![is("device", "iphone"), plural("one")], "%lld bestand"),
            (
                vec![is("device", "iphone"), plural("other")],
                "%lld bestanden",
            ),
            (vec![is("device", "other")], "Bestanden: %lld"),
        ],
        Some("How many files."),
        Some("translated"),
    );
    let apps = entry(
        "%lld in %lld",
        &[
            (vec![], "%#@a@ in %#@b@"),
            (vec![is("substitution", "a"), plural("other")], "%arg apps"),
        ],
        None,
        Some("missing"),
    );
    assert_eq!(
        read(FILE),
        Ok(vec![
            catalog("en", vec![apps]),
            catalog(
                "de",
                vec![entry(
                    "Hello",
                    &[(vec![], "Hallo")],
                    None,
                    Some("translated")
                )]
            ),
            catalog(
                "nl",
                vec![files, entry("Hello", &[(vec![], "Hallo")], None, None)]
            ),
        ])
    );
    let stale = read(&FILE.replace("\"new\"", "\"x\"")).expect("it is read");
    assert_eq!(stale[0].entries[0].state, Some(State::new("x")));
    let outdated = read(
        &FILE
            .replace("\"stale\"", "\"translated\"")
            .replace("\"new\"", "\"stale\""),
    );
    assert_eq!(
        outdated.expect("it is read")[0].entries[0].state,
        Some(State::new("outdated"))
    );
}

#[test]
fn a_file_without_strings_has_its_source_language() {
    let format = reef_formats::format(FormatId::Xcstrings).expect("it is a format");
    let empty = format.empty(&tag("nl"), &tag("de"));
    let catalogs = read(&empty).expect("it is read");
    assert_eq!(catalogs.len(), 1);
    assert_eq!(catalogs[0].locale, tag("nl"));
    let odd = r#"{"strings": {"a": 1, "b": {"localizations": {"nl": 1, "de": {"x": 1, "variations": {"plural": 1, "device": {"a": 1}}, "substitutions": {"s": 1}, "stringUnit": {"state": "new"}}}}}}"#;
    let catalogs = read(odd).expect("it is read");
    assert_eq!(catalogs.len(), 1);
    assert_eq!(catalogs[0].locale, tag("en"));
    assert_eq!(
        read(r#"{"strings": 1}"#).map(|catalogs| catalogs.len()),
        Ok(1)
    );
}

#[test]
fn a_language_that_is_none_is_an_error() {
    let text = "{\n\"strings\": {\"a\": {\"localizations\": {\n\"-\": {\"stringUnit\": {\"value\": \"x\"}}}}}}";
    assert_eq!(
        read(text),
        Err(Error::Syntax {
            line: 3,
            what: "`-` is not a language".to_owned()
        })
    );
    let source = "{\"sourceLanguage\": \"!\"}";
    assert_eq!(
        read(source),
        Err(Error::Syntax {
            line: 1,
            what: "`!` is not a language".to_owned()
        })
    );
}

#[test]
fn a_new_message_is_written_as_xcode_writes_it() {
    let format = reef_formats::format(FormatId::Xcstrings).expect("it is a format");
    let empty = format.empty(&tag("en"), &tag("nl"));
    let written = write(
        &empty,
        &[
            put(
                "nl",
                entry(
                    "Hi",
                    &[(vec![], "Hoi")],
                    Some("A greeting."),
                    Some("translated"),
                ),
            ),
            put(
                "de",
                entry(
                    "Hi",
                    &[(vec![], "Hallo")],
                    Some("A greeting."),
                    Some("translated"),
                ),
            ),
            put(
                "nl",
                entry(
                    "%d",
                    &[
                        (vec![plural("one")], "één"),
                        (vec![plural("other")], "veel"),
                    ],
                    None,
                    None,
                ),
            ),
        ],
    );
    assert_eq!(
        written,
        Ok(r#"{
  "sourceLanguage" : "en",
  "strings" : {
    "%d" : {
      "localizations" : {
        "nl" : {
          "variations" : {
            "plural" : {
              "one" : {
                "stringUnit" : {
                  "value" : "één"
                }
              },
              "other" : {
                "stringUnit" : {
                  "value" : "veel"
                }
              }
            }
          }
        }
      }
    },
    "Hi" : {
      "comment" : "A greeting.",
      "localizations" : {
        "de" : {
          "stringUnit" : {
            "state" : "translated",
            "value" : "Hallo"
          }
        },
        "nl" : {
          "stringUnit" : {
            "state" : "translated",
            "value" : "Hoi"
          }
        }
      }
    }
  },
  "version" : "1.0"
}
"#
        .to_owned())
    );
}

#[test]
fn a_changed_message_changes_only_what_changed() {
    let hello = |state: Option<&str>, description: Option<&str>| {
        put(
            "de",
            entry("Hello", &[(vec![], "Hallo")], description, state),
        )
    };
    assert_eq!(
        write(FILE, &[hello(Some("translated"), None)]),
        Ok(FILE.to_owned())
    );
    assert_eq!(
        write(FILE, &[hello(Some("outdated"), None)]),
        Ok(FILE.replacen(
            "\"translated\",\n            \"value\" : \"Hallo\"",
            "\"stale\",\n            \"value\" : \"Hallo\"",
            1
        ))
    );
    assert_eq!(
        write(FILE, &[hello(Some("translated"), Some("Hi."))]),
        Ok(FILE.replace(
            "    \"Hello\" : {\n",
            "    \"Hello\" : {\n      \"comment\" : \"Hi.\",\n"
        ))
    );
    let files = |variants: &[(Vec<When>, &str)], description: Option<&str>| {
        put(
            "nl",
            entry("%lld files", variants, description, Some("translated")),
        )
    };
    let other = (vec![is("device", "other")], "Bestanden: %lld");
    let written = write(FILE, &[files(std::slice::from_ref(&other), None)]).expect("it is written");
    let read_back = read(&written).expect("it is read");
    assert_eq!(
        read_back[2].entries[0],
        entry(
            "%lld files",
            std::slice::from_ref(&other),
            None,
            Some("translated")
        )
    );
    assert!(!written.contains("How many files."));
    let mac = (vec![is("device", "mac")], "Op de Mac");
    let written = write(
        FILE,
        &[files(
            &[other.clone(), mac.clone()],
            Some("How many files."),
        )],
    )
    .expect("it is written");
    assert!(written.contains("\"mac\" : {\n                \"stringUnit\" : {\n                  \"state\" : \"translated\",\n                  \"value\" : \"Op de Mac\""));
    assert_eq!(
        read(&written).expect("it is read")[2].entries[0]
            .message
            .variants
            .len(),
        2
    );
    let apps = entry(
        "%lld in %lld",
        &[
            (vec![], "%#@a@ in %#@b@"),
            (vec![is("substitution", "a"), plural("one")], "%arg app"),
            (vec![is("substitution", "a"), plural("other")], "%arg apps"),
        ],
        None,
        Some("missing"),
    );
    let written = write(FILE, &[put("en", apps.clone())]).expect("it is written");
    assert_eq!(read(&written).expect("it is read")[0].entries[0], apps);
}

#[test]
fn each_substitution_keeps_a_state_of_its_own() {
    let file = r#"{
  "strings" : {
    "%lld in %lld" : {
      "localizations" : {
        "nl" : {
          "substitutions" : {
            "a" : {
              "stringUnit" : {
                "state" : "new",
                "value" : "%arg apps"
              }
            },
            "b" : {
              "stringUnit" : {
                "state" : "translated",
                "value" : "%arg mappen"
              }
            }
          }
        }
      }
    }
  }
}"#;
    let entry = |text: &str| {
        entry(
            "%lld in %lld",
            &[
                (vec![is("substitution", "a")], "%arg apps"),
                (vec![is("substitution", "b")], text),
            ],
            None,
            Some("missing"),
        )
    };
    let catalogs = read(file).expect("it is read");
    assert_eq!(catalogs[1].entries, [entry("%arg mappen")]);
    assert_eq!(
        write(file, &[put("nl", entry("%arg folders"))]),
        Ok(file.replace("mappen", "folders"))
    );
}

#[test]
fn a_key_that_no_language_has_is_gone() {
    let written = write(
        FILE,
        &[
            remove("en", "%lld in %lld"),
            remove("en", "Hello"),
            remove("nl", "App"),
        ],
    );
    let without = FILE.replace(
        &FILE[FILE.find("    \"%lld in %lld\"").expect("it is there")
            ..FILE.find("    \"App\"").expect("it is there")],
        "",
    );
    assert_eq!(written, Ok(without));
    let written = write(FILE, &[remove("de", "Hello")]).expect("it is written");
    assert!(written.contains("\"Hello\""));
    assert!(!written.contains("\"de\""));
    // One that is not to be translated, and one that no language had, stay.
    let kept = r#"{"strings": {"a": {"shouldTranslate": false, "localizations": {"nl": {"stringUnit": {"value": "x"}}}}, "b": {}}}"#;
    assert_eq!(
        write(kept, &[remove("nl", "a"), remove("nl", "b")]),
        Ok(kept.to_owned())
    );
    assert_eq!(
        write(
            FILE,
            &[
                put("fr", entry("New", &[(vec![], "Nouveau")], None, None)),
                remove("fr", "New")
            ]
        ),
        Ok(FILE.to_owned())
    );
}

#[test]
fn what_the_file_cannot_hold_is_refused() {
    let refused = |change: Change| {
        write(FILE, &[change])
            .expect_err("it is refused")
            .to_string()
    };
    let text = |when: Vec<When>| entry("Hello", &[(when, "x")], None, None);
    for (change, error) in [
        (
            put("nl", entry("App", &[(vec![], "x")], None, None)),
            "`App` cannot be written: it is marked not to be translated",
        ),
        (
            put("nl", text(vec![is("substitution", "z")])),
            "`Hello` cannot be written: a new substitution needs the number and format of its argument",
        ),
        (
            put("nl", text(vec![When::Ordinal("one".to_owned())])),
            "`Hello` cannot be written: a String Catalog has no place for its variants",
        ),
        (
            put("nl", text(vec![is("plural", "one")])),
            "`Hello` cannot be written: a String Catalog has no place for its variants",
        ),
        (
            put(
                "nl",
                entry("Hello", &[(vec![], "x"), (vec![], "y")], None, None),
            ),
            "`Hello` cannot be written: two of its texts are for the same case",
        ),
        (
            put("nl", entry("Hello", &[], None, None)),
            "`Hello` cannot be written: a message needs a text",
        ),
    ] {
        assert_eq!(refused(change), error);
    }
    let crowded =
        r#"{"strings": {"a": {"comment": 1, "localizations": {"nl": {"stringUnit": 1}}}}}"#;
    let put_a =
        |description: Option<&str>| put("nl", entry("a", &[(vec![], "x")], description, None));
    assert_eq!(
        write(crowded, &[put_a(None)])
            .expect_err("it is refused")
            .to_string(),
        "`a` cannot be written: something else is where its text goes"
    );
    let crowded = r#"{"strings": {"a": {"comment": 1}}}"#;
    let written = write(crowded, &[put_a(None)]).expect("it is written");
    assert!(written.contains("\"comment\": 1"), "{written}");
    assert_eq!(
        write(crowded, &[put_a(Some("d"))])
            .expect_err("it is refused")
            .to_string(),
        "`a` cannot be written: something else is where its comment goes"
    );
    assert!(write("[]", &[]).is_err());
}

#[test]
fn a_file_without_strings_takes_them_and_gives_them_back() {
    let text = "{\n  \"sourceLanguage\" : \"en\"\n}";
    let new = entry("a", &[(vec![], "b")], None, None);
    let written = write(text, &[put("nl", new.clone())]).expect("it is written");
    assert_eq!(read(&written).expect("it is read")[1].entries, [new]);
    assert_eq!(write(&written, &[remove("nl", "a")]), Ok(text.to_owned()));
}
