//! Templates of Blade and Vue, made at random many times over: a scan never
//! ends the process, and every place it names is in the text.
//!
//! The rounds are few, so the suite stays quick. `just fuzz` runs for as long as
//! it is told, by other rounds and seeds (`REEF_FUZZ_ROUNDS`, `REEF_FUZZ_SEED`).

use reef_config::{Framework, Hardcoded, Scan};
use reef_scan::Settings;

/// What a template is made of.
const PIECES: [&str; 49] = [
    "{{",
    "}}",
    "{!!",
    "!!}",
    "{{--",
    "--}}",
    "@{{",
    "@@",
    "@lang(",
    "// ",
    "/*",
    "*/",
    "@php",
    "@endphp",
    "@verbatim",
    "@endverbatim",
    "@foreach(",
    "@for(",
    "@if",
    "(",
    ")",
    "'",
    "\"",
    "\\",
    "<?php",
    "<?=",
    "?>",
    "<x-a",
    ":b=",
    "::c=",
    ">",
    "/>",
    "<template>",
    "</template>",
    "<i18n>",
    "</i18n>",
    "<!--",
    "-->",
    "__('a.b')",
    "$t('c')",
    "v-t=",
    "<code>",
    "</code>",
    " title=",
    "{{-- reef-ignore --}}\n",
    "<!-- reef-disable -->",
    "Some text",
    "é",
    "\n",
];

/// A small, fixed source of numbers, so that a failure is found again.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(bound).unwrap()).unwrap()
    }
}

#[test]
fn a_template_made_at_random_is_read_without_harm() {
    let rounds = std::env::var("REEF_FUZZ_ROUNDS")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(300);
    let seed = std::env::var("REEF_FUZZ_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(0x5eed);
    let mut random = Random(seed);
    let frameworks = [Framework::Laravel, Framework::Blade, Framework::VueI18n];
    let settings = Settings::of(&frameworks, &Scan::default());
    let settings = settings.looking_for(&Hardcoded::default(), &[]);
    for _ in 0..rounds {
        let length = random.below(30);
        let text: String = (0..length)
            .map(|_| PIECES[random.below(PIECES.len())])
            .collect();
        for path in ["a.blade.php", "A.vue"] {
            let scanned = reef_scan::scan(&settings, path, &text).unwrap();
            let places = scanned.usages.iter().map(|usage| usage.at);
            let places = places.chain(scanned.problems.iter().map(|problem| problem.at));
            for at in places.chain(scanned.mentions.iter().map(|mention| mention.at)) {
                assert!(at.end <= text.len() && at.start <= at.end, "{text:?}");
                assert!(at.text(&text).is_some(), "{text:?}");
            }
            for phrase in &scanned.phrases {
                let line = text.split('\n').nth(phrase.line - 1);
                assert!(line.is_some_and(|line| !line.is_empty()), "{text:?}");
            }
        }
    }
}
