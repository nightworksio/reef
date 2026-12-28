//! The shortcuts of a message's page, and what each does.
//!
//! `lunarlight-shortcuts` says which of them a key press is. Every one holds
//! a key down beside its own, so that none is a character somebody types,
//! and none is one while an input method is composing a word: the same keys
//! then choose among its proposals.

use lunarlight_shortcuts::{Error, Keys, Platform, Scope, Shortcut, Shortcuts, Typing};

use crate::walk::Step;

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    /// The translation saved, or the comment sent where one is typed.
    Save,
    /// The message a step away.
    Go(Step),
    /// The best translation from beside the message, put into its fields.
    Take,
    /// What that replaced, put back.
    Undo,
}

/// The shortcuts at a keyboard of `platform`. Those of Command on a Mac are
/// there with Ctrl too, as the page has always answered both.
///
/// # Errors
///
/// None, but where two of them are written with the same keys.
pub fn shortcuts(platform: Platform) -> Result<Shortcuts<Does, ()>, Error> {
    // Each holds in a text, where most of them are for, and takes from the
    // browser what it does with the same keys there.
    let shortcut = |does, label, keys| {
        let shortcut = Shortcut::new(does, label, (), Keys::read(keys)?);
        Ok(shortcut.typing(Typing::Always).takes_over())
    };
    let listed = vec![
        shortcut(Does::Save, "Save", "Primary+Enter")?
            .or(Keys::read("Control+Enter")?)
            .or(Keys::read("Primary+s")?)
            .or(Keys::read("Control+s")?),
        shortcut(Does::Go(Step::Next), "Next", "Alt+ArrowDown")?.repeats(),
        shortcut(Does::Go(Step::Previous), "Previous", "Alt+ArrowUp")?.repeats(),
        shortcut(Does::Take, "Use the best translation", "Alt+Enter")?,
        shortcut(Does::Undo, "Undo", "Primary+z")?
            .or(Keys::read("Control+z")?)
            .repeats(),
    ];
    // None is a sequence, so no time is waited for the rest of one.
    Shortcuts::new(platform, 0, vec![Scope::over(())], listed)
}

#[cfg(test)]
mod tests {
    use lunarlight_shortcuts::{Answer, Input, Modifier, Press};

    use super::*;

    /// What `key`, pressed in a text with `held`, comes to on `platform`.
    fn answer(platform: Platform, held: &[Modifier], key: &str) -> Answer<Does> {
        pressed(platform, held, key, |press| press)
    }

    fn pressed(
        platform: Platform,
        held: &[Modifier],
        key: &str,
        with: impl Fn(Press) -> Press,
    ) -> Answer<Does> {
        let press = Press::new(key, "").typing(Some(Input::Text));
        let press = held.iter().fold(press, |press, held| press.holding(*held));
        shortcuts(platform).unwrap().press(&with(press), 0)
    }

    const WITH_ALT: [(&str, Does); 3] = [
        ("ArrowDown", Does::Go(Step::Next)),
        ("ArrowUp", Does::Go(Step::Previous)),
        ("Enter", Does::Take),
    ];

    /// The last as a keyboard whose letters are locked large writes it.
    const WITH_COMMAND: [(&str, Does); 4] = [
        ("Enter", Does::Save),
        ("s", Does::Save),
        ("z", Does::Undo),
        ("Z", Does::Undo),
    ];

    #[test]
    fn a_shortcut_is_its_key_with_the_one_held_down_and_no_other() {
        for platform in Platform::ALL {
            for (key, does) in WITH_ALT {
                let answer = |held: &[Modifier]| answer(platform, held, key);
                assert_eq!(answer(&[Modifier::Alt]), Answer::Act(does), "{key}");
                assert_eq!(answer(&[]), Answer::Passed, "{key}");
                for other in [Modifier::Shift, Modifier::Control, Modifier::Meta] {
                    assert_eq!(answer(&[Modifier::Alt, other]), Answer::Passed, "{key}");
                }
            }
            for (key, does) in WITH_COMMAND {
                let answer = |held: &[Modifier]| answer(platform, held, key);
                // Ctrl is one on a Mac too.
                for held in [platform.primary(), Modifier::Control] {
                    assert_eq!(answer(&[held]), Answer::Act(does), "{key}");
                    assert_eq!(answer(&[held, Modifier::Shift]), Answer::Passed, "{key}");
                }
                assert_eq!(answer(&[]), Answer::Passed, "{key}");
            }
        }
    }

    #[test]
    fn nothing_is_a_shortcut_while_an_input_method_is_composing() {
        for (composing, code) in [(true, 13), (false, 229)] {
            let answer = |held, key| {
                let with = |press: Press| press.composing(composing, code);
                pressed(Platform::Other, &[held], key, with)
            };
            for (key, _) in WITH_ALT {
                assert_eq!(answer(Modifier::Alt, key), Answer::Passed);
            }
            for (key, _) in WITH_COMMAND {
                assert_eq!(answer(Modifier::Control, key), Answer::Passed);
            }
        }
    }

    #[test]
    fn a_key_held_down_walks_on_and_saves_once() {
        let answer = |held, key| {
            let with = |press: Press| press.repeated(true);
            pressed(Platform::Other, &[held], key, with)
        };
        let next = Answer::Act(Does::Go(Step::Next));
        assert_eq!(answer(Modifier::Alt, "ArrowDown"), next);
        assert_eq!(answer(Modifier::Control, "z"), Answer::Act(Does::Undo));
        assert_eq!(answer(Modifier::Control, "Enter"), Answer::Kept);
    }
}
