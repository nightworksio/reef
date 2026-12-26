//! Which shortcut a key press is.
//!
//! Every shortcut holds a key down beside its own, so that none is a
//! character somebody types, and none is one while an input method is
//! composing a word: the same keys then choose among its proposals.

/// The key held down with a shortcut's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum With {
    /// Alt, which a Mac calls Option.
    Alt,
    /// Ctrl, or Command as a Mac has it.
    Command,
}

/// A shortcut, and what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut<D> {
    /// The key held down.
    pub with: With,
    /// The key, by the name a browser gives it.
    pub key: &'static str,
    /// What it does.
    pub does: D,
}

/// The keys held down beside the one pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    /// Alt.
    pub alt: bool,
    /// Ctrl, or Command, or both.
    pub command: bool,
    /// Shift.
    pub shift: bool,
}

/// A key press, as a browser says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press<'k> {
    /// The key, by its name.
    pub key: &'k str,
    /// The keys held down with it.
    pub held: Held,
    /// Whether an input method is composing.
    pub composing: bool,
}

/// What `press` does, where it is one of `shortcuts`.
pub fn does<D: Copy>(shortcuts: &[Shortcut<D>], press: Press<'_>) -> Option<D> {
    let with = match press.held {
        Held {
            alt: true,
            command: false,
            shift: false,
        } => With::Alt,
        Held {
            alt: false,
            command: true,
            shift: false,
        } => With::Command,
        _ => return None,
    };
    let mut fits = shortcuts
        .iter()
        .filter(|one| one.with == with && one.key.eq_ignore_ascii_case(press.key));
    fits.next().map(|one| one.does).filter(|_| !press.composing)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORTCUTS: [Shortcut<&str>; 2] = [
        Shortcut {
            with: With::Command,
            key: "Enter",
            does: "save",
        },
        Shortcut {
            with: With::Alt,
            key: "ArrowDown",
            does: "next",
        },
    ];

    fn press(key: &str, alt: bool, command: bool, shift: bool) -> Press<'_> {
        Press {
            key,
            held: Held {
                alt,
                command,
                shift,
            },
            composing: false,
        }
    }

    #[test]
    fn a_shortcut_is_its_key_with_the_one_held_down_and_no_other() {
        let does = |press| does(&SHORTCUTS, press);
        assert_eq!(does(press("Enter", false, true, false)), Some("save"));
        assert_eq!(does(press("ArrowDown", true, false, false)), Some("next"));
        for none in [
            press("Enter", false, false, false),
            press("Enter", true, false, false),
            press("Enter", true, true, false),
            press("Enter", false, true, true),
            press("ArrowDown", false, true, false),
            press("ArrowUp", true, false, false),
        ] {
            assert_eq!(does(none), None, "{none:?}");
        }
    }

    #[test]
    fn nothing_is_a_shortcut_while_an_input_method_is_composing() {
        for shortcut in SHORTCUTS {
            let mut pressed = press(
                shortcut.key,
                shortcut.with == With::Alt,
                shortcut.with == With::Command,
                false,
            );
            assert_eq!(does(&SHORTCUTS, pressed), Some(shortcut.does));
            pressed.composing = true;
            assert_eq!(does(&SHORTCUTS, pressed), None);
        }
    }
}
