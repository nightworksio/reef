//! What a sign-in link is made with, as every host is told it: the key it is
//! signed with, those it replaced, and what its mail says.

use std::error::Error;

use lunarlight_crypto::SharedKey;
use lunarlight_secret::Secret;
use lunarlight_signin::{LINK_MARK, LinkMail, SignInRefusal};
use lunarlight_token::{Hash, Keys, Signing};

/// The setting that holds the key links are signed with.
pub const KEY: &str = "REEF_KEY";

/// The setting that holds the keys it replaced, whose links still open, with
/// commas between them.
pub const OLD_KEYS: &str = "REEF_OLD_KEYS";

/// What a key is, for whoever has to set one.
pub const KEY_IS: &str = "a random text of 32 characters or more that signs links, such as \
                          `openssl rand -hex 32` writes";

/// The fewest bytes of a key: what an HMAC of SHA-256 is as strong as.
const FEWEST: usize = 32;

/// The hex digits of a key's hash that name it.
const DIGITS: usize = 8;

/// What links are signed with, `current`, and what they are read under: it, and
/// each of `old`, which has commas between them. A key is named by its hash, so
/// that one replaced is found by its links.
///
/// # Errors
///
/// A key that is too short, by the name of its setting and never by its value.
pub fn keys(current: &str, old: &str) -> Result<(Signing, Keys), Box<dyn Error>> {
    let read = |name: &str, text: &str| -> Result<_, Box<dyn Error>> {
        if text.len() < FEWEST {
            let short = format!("{name} is shorter than {FEWEST} characters: {KEY_IS}");
            return Err(short.into());
        }
        let id: String = Hash::of(text).hex().chars().take(DIGITS).collect();
        let key = SharedKey::new(Secret::named(name, text.as_bytes().to_vec()));
        Ok((id, key?))
    };
    let (id, key) = read(KEY, current)?;
    let signing = Signing::hmac(&id, key.clone())?;
    let mut keys = Keys::new().hmac(&id, key)?;
    let old = old.split(',').map(str::trim);
    for text in old.filter(|text| !text.is_empty()) {
        let (id, key) = read(OLD_KEYS, text)?;
        keys = keys.hmac(&id, key)?;
    }
    Ok((signing, keys))
}

/// What a sign-in link's mail says.
///
/// # Errors
///
/// None: its words hold the link.
pub fn letter() -> Result<LinkMail, SignInRefusal> {
    let text = format!(
        "Follow this link to sign in to the translations:\n\n{LINK_MARK}\n\nIt works once, for \
         fifteen minutes. If you did not ask for it, leave it: nobody is signed in without it.\n"
    );
    LinkMail::new("Sign in to the translations", &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "0123456789abcdef0123456789abcdef";
    const OLD: &str = "fedcba9876543210fedcba9876543210";

    #[test]
    fn a_key_is_long_and_one_it_replaced_is_kept_beside_it() {
        let (signing, both) = keys(LONG, &format!(" {OLD} ,,")).unwrap();
        let ids: Vec<&str> = both.ids().collect();
        assert_eq!((ids.len(), ids.contains(&signing.id())), (2, true));
        assert_eq!(signing.id().len(), DIGITS);
        let (replaced, one) = keys(OLD, "").unwrap();
        assert_eq!(one.len(), 1);
        assert!(ids.contains(&replaced.id()));
    }

    #[test]
    fn a_short_key_is_named_and_never_shown() {
        let short = keys(&LONG[1..], "").unwrap_err();
        let what = "a random text of 32 characters or more that signs links, such as `openssl rand \
                    -hex 32` writes";
        assert_eq!(
            short.to_string(),
            format!("REEF_KEY is shorter than 32 characters: {what}")
        );
        let short = keys(LONG, "short").unwrap_err();
        assert_eq!(
            short.to_string(),
            format!("REEF_OLD_KEYS is shorter than 32 characters: {what}")
        );
    }

    #[test]
    fn the_mail_of_a_link_is_one_that_can_be_sent() {
        assert!(letter().is_ok());
    }
}
