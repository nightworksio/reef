//! Copies of a text with damage done to them, which every fuzz test here reads:
//! how many and from where, the environment may say, as `just fuzz` does.

/// The number the environment has as `name`, or `otherwise`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test is told how long to run, and nothing secret"
)]
pub(crate) fn told(name: &str, otherwise: u64) -> u64 {
    std::env::var(name).map_or(otherwise, |number| number.parse().expect("a number"))
}

/// How many copies there are of each text, `few` where nobody says.
pub(crate) fn rounds(few: u64) -> u64 {
    told("REEF_FUZZ_ROUNDS", few)
}

/// A small, fixed source of numbers, so that a failure is found again.
pub(crate) struct Random(u64);

impl Random {
    /// From `seed`, where nobody says another.
    pub(crate) fn from(seed: u64) -> Self {
        Self(told("REEF_FUZZ_SEED", seed))
    }

    pub(crate) fn below(&mut self, bound: usize) -> usize {
        // xorshift64
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % bound.max(1) as u64).expect("it fits")
    }
}

/// `text` with up to four of `pieces` put in, or parts of it cut out or written
/// twice.
pub(crate) fn damage(text: &str, pieces: &[&str], random: &mut Random) -> String {
    let mut text = text.to_owned();
    for _ in 0..=random.below(4) {
        let starts: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain([text.len()])
            .collect();
        let at = starts[random.below(starts.len())];
        let end = starts
            .iter()
            .copied()
            .filter(|end| *end >= at)
            .nth(random.below(64))
            .unwrap_or(text.len());
        match random.below(3) {
            0 => text.replace_range(at..end, ""),
            1 => text.insert_str(at, pieces[random.below(pieces.len())]),
            _ => {
                let twice = text[at..end].to_owned();
                text.insert_str(at, &twice);
            }
        }
    }
    text
}
