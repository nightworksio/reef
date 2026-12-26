use super::*;

pub(super) fn environment(of: &[(&str, &str)]) -> Environment {
    let pairs = of.iter();
    Environment {
        vars: pairs
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    }
}

fn config(more: &str) -> Config {
    reef_config::read("reef.toml", &format!("[project]\nsource = \"en\"\n{more}")).unwrap()
}

const LONG: &str = "0123456789abcdef0123456789abcdef";

fn said<T>(outcome: Result<T, Stopped>) -> String {
    outcome.map_or_else(|stopped| stopped.to_string(), |_| "nothing".to_owned())
}

#[test]
fn a_store_is_the_one_both_settings_name() {
    let named = |address: &str| Backend::from_address(Secret::new(address.to_owned())).unwrap();
    let (sqlite, memory) = (named("sqlite:reef.db"), Backend::Memory);
    let postgres = named("postgres://reef@db/reef");
    for (more, agrees) in [
        ("", [true, true, false]),
        ("[store]\nbackend = \"sqlite\"\n", [true, true, false]),
        ("[store]\nbackend = \"postgres\"\n", [false, false, true]),
        ("[store]\nbackend = \"d1\"\n", [false, false, false]),
    ] {
        let config = config(more);
        let found = [&sqlite, &memory, &postgres].map(|named| agreed(&config, named).is_ok());
        assert_eq!(found, agrees, "{more}");
    }
    let differs = said(agreed(&config(""), &postgres));
    assert!(differs.starts_with("`backend` in `[store]` and DATABASE_URL name different"));
}

#[test]
fn a_key_is_long_and_one_it_replaced_is_kept_beside_it() {
    let read = |of: &[(&str, &str)]| keys(&environment(of));
    let old = "fedcba9876543210fedcba9876543210";
    let spaced = format!(" {old} ,,");
    let (signing, both) = read(&[(KEY, LONG), (OLD_KEYS, &spaced)]).unwrap();
    let ids: Vec<&str> = both.ids().collect();
    assert_eq!((ids.len(), ids.contains(&signing.id())), (2, true));
    let (replaced, one) = read(&[(KEY, old)]).unwrap();
    assert_eq!(one.len(), 1);
    assert!(ids.contains(&replaced.id()));

    assert!(said(read(&[])).starts_with("REEF_KEY is not set: a random text of 32"));
    let short = said(read(&[(KEY, &LONG[1..])]));
    assert!(
        short.starts_with("REEF_KEY is shorter than 32 characters: "),
        "{short}"
    );
    assert!(!short.contains(&LONG[1..]));
    let short = said(read(&[(KEY, LONG), (OLD_KEYS, "short")]));
    assert!(
        short.starts_with("REEF_OLD_KEYS is shorter than 32"),
        "{short}"
    );
}

#[test]
fn a_project_is_named_or_the_one_of_its_store() {
    assert_eq!(space(&environment(&[])).project(), "default");
    assert_eq!(space(&environment(&[(PROJECT, "app")])).project(), "app");
}

#[test]
fn mail_is_set_up_only_where_a_link_is_mailed() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let nobody = sender(&config(""), &environment(&[])).unwrap();
    let notice = Notice::Taken {
        address: "ada@example.test".to_owned(),
    };
    assert_eq!(runtime.block_on(nobody.send(notice)), Err(Unsent));
    let links = config("[editor]\nauth = [\"magic-link\"]\n");
    let missing = said(sender(&links, &environment(&[])));
    assert!(
        missing.starts_with("REEF_MAIL_FROM is not set: "),
        "{missing}"
    );
}
