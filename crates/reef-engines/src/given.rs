//! The keys a process gives the engines, and what it withholds from everything
//! they are sent, whatever host it runs on.

use std::collections::BTreeMap;

use lunarlight_redact::{Redactor, RuleError};
use lunarlight_secret::{EnvSecrets, Secret, Secrets as _};
use lunarlight_shown::Shown;
use reef_config::Config;

/// The secrets of the engines: the variables the engines of `config` name, as
/// `variable` answers each, and no other, so that a `reef.toml` cannot hand an
/// engine anything else the process holds.
///
/// Two things are checked. The variable's name: none that
/// [`reef_config::is_reserved`] says a CI runner, a forge or Reef keeps for
/// itself, which `reef-config` refuses as it reads `reef.toml` and this
/// refuses again. And the value: none that is one of `tokens`, holds one or
/// is a part of one, whatever its variable is called. What is not checked is
/// where a key goes: an engine sends it to the `url` its `reef.toml` gives, and
/// binding a key to its hosts waits on Lunarlight.
///
/// # Errors
///
/// An engine whose variable is reserved, or holds one of `tokens`.
pub fn given<'v>(
    config: &Config,
    variable: &dyn Fn(&str) -> Option<&'v str>,
    tokens: &[String],
) -> Result<EnvSecrets, String> {
    let mut named = BTreeMap::new();
    let engines = config.engines.iter();
    let wanted = engines.filter_map(|(id, engine)| Some((id, engine.variable.as_deref()?)));
    for (id, name) in wanted {
        if reef_config::is_reserved(name) {
            let (id, name) = (Shown(id), Shown(name));
            return Err(format!(
                "the engine `{id}` names `{name}` as its key, which the CI runner, GitHub or \
                 `reef serve` keeps for itself; give it a key of its own"
            ));
        }
        if let Some(value) = variable(name) {
            if tokens.iter().any(|token| overlaps(token, value)) {
                let (id, name) = (Shown(id), Shown(name));
                return Err(format!(
                    "the engine `{id}` is given the forge's token or the server's own secret, in \
                     `{name}`, which no engine is sent; give it a key of its own"
                ));
            }
            named.insert(name.to_owned(), value.to_owned());
        }
    }
    Ok(EnvSecrets::from_vars(named))
}

/// The fewest bytes of a secret that is looked for within another: a shorter
/// one is found in others by chance.
const WITHIN: usize = 8;

/// Whether `one` and `other` are the same secret, or either is a part of the
/// other: a database's password is a part of its address, and a key of a list
/// of them. Nothing at their ends tells two apart.
fn overlaps(one: &str, other: &str) -> bool {
    let (one, other) = (one.trim(), other.trim());
    let (short, long) = if one.len() <= other.len() {
        (one, other)
    } else {
        (other, one)
    };
    short == long || (short.len() >= WITHIN && long.contains(short))
}

/// What everything sent to an engine or a forge passes: the rules that ship,
/// every key of `secrets` an engine of `config` is given, and each of `tokens`,
/// so that none is sent anywhere it was not meant for.
///
/// # Errors
///
/// The rules do not build.
pub async fn redactor(
    config: &Config,
    secrets: &EnvSecrets,
    tokens: Vec<String>,
) -> Result<Redactor, RuleError> {
    let mut known: Vec<Secret<String>> = Vec::new();
    for engine in config.engines.values() {
        if let Some(variable) = &engine.variable
            && let Ok(key) = secrets.get(variable).await
        {
            known.push(key);
        }
    }
    known.extend(tokens.into_iter().map(Secret::new));
    Redactor::builder().known(known).build()
}

#[cfg(test)]
mod tests {
    use lunarlight_testkit::answered;

    use super::*;

    fn config(variable: &str) -> Config {
        let text = "[project]\nsource = \"en\"\n[[engine]]\nid = \"libre\"\nkind = \"deepl\"\n\
                    secret = \"LIBRE_KEY\"\n";
        let mut config = reef_config::read("reef.toml", text).unwrap();
        let engine = config.engines.get_mut("libre").unwrap();
        engine.variable = Some(variable.to_owned());
        config
    }

    /// Whether an engine is given `value` as its key by a process whose own
    /// secret is `token`.
    fn gives(value: &str, token: &str) -> bool {
        let tokens = [token.to_owned()];
        given(&config("LIBRE_KEY"), &|_| Some(value), &tokens).is_ok()
    }

    #[test]
    fn an_engine_is_given_the_variable_it_names_and_no_other() {
        let asked = std::cell::RefCell::new(Vec::new());
        let variable = |name: &str| {
            asked.borrow_mut().push(name.to_owned());
            Some("key-of-the-engine")
        };
        let secrets = given(&config("LIBRE_KEY"), &variable, &[]).unwrap();
        assert_eq!(asked.into_inner(), ["LIBRE_KEY"]);
        let got = |name: &str| answered(secrets.get(name)).unwrap();
        assert_eq!(got("LIBRE_KEY").unwrap().expose(), "key-of-the-engine");
        assert!(got("ANOTHER").is_err());
        let none = given(&config("LIBRE_KEY"), &|_| None, &[]).unwrap();
        assert!(answered(none.get("LIBRE_KEY")).unwrap().is_err());
    }

    #[test]
    fn no_engine_is_given_what_the_process_keeps_for_itself() {
        let own = |_: &str| Some("a-secret-of-its-own");
        let refused = given(&config("REEF_KEY"), &own, &[]).unwrap_err();
        assert!(
            refused.starts_with("the engine `libre` names `REEF_KEY` as its key, which"),
            "{refused}"
        );
        let tokens = ["a-secret-of-its-own".to_owned()];
        let refused = given(&config("LIBRE_KEY"), &own, &tokens);
        let refused = refused.unwrap_err();
        assert!(
            refused.starts_with("the engine `libre` is given the forge's token or the server's"),
            "{refused}"
        );
        assert!(!refused.contains("a-secret"), "{refused}");
    }

    #[test]
    fn a_part_of_a_secret_is_that_secret_where_it_is_no_chance() {
        // Whole, with the spaces around it, and as a part either way round.
        assert!(!gives("short", "short"));
        assert!(!gives(" short ", "short"));
        assert!(!gives("12345678", "of 12345678 a part"));
        assert!(!gives("of 12345678 a part", "12345678"));
        // One of seven is found in others by chance.
        assert!(gives("1234567", "of 1234567 a part"));
        assert!(gives("another-key", "a-secret-of-its-own"));
    }

    #[test]
    fn every_key_is_taken_out_of_what_is_sent() {
        let config = config("LIBRE_KEY");
        let secrets = given(&config, &|_| Some("key-of-the-engine"), &[]).unwrap();
        let tokens = vec!["token-of-the-forge".to_owned()];
        let redactor = answered(redactor(&config, &secrets, tokens))
            .unwrap()
            .unwrap();
        let said = redactor.text("key-of-the-engine and token-of-the-forge");
        assert!(
            !said.contains("key-of") && !said.contains("token-of"),
            "{said}"
        );
    }
}
