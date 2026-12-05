//! Which CLDR plural category each `msgstr[n]` of a PO file is.
//!
//! gettext numbers the forms of a message and says, in the header's
//! `Plural-Forms`, which number goes with a count. CLDR names them. The two are
//! matched by counting: the forms of the language's usual `Plural-Forms`, in
//! `plurals.txt`, are named, and each count from 0 to 1000 (and a million)
//! falls in one of them and in one of the file's.

use reef_model::{Locale, When};

/// For each language, its usual `Plural-Forms` and the category of each form.
const LANGUAGES: &str = include_str!("plurals.txt");

/// The counts the forms are matched by.
fn counts() -> impl Iterator<Item = u64> {
    (0..=1000).chain([1_000_000])
}

/// What a `When` says about a form that has no category of its own.
const FORM: &str = "msgstr";

/// The categories of a file's forms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Plurals {
    /// The category of each form, when all of them have one.
    named: Option<Vec<String>>,
    /// The categories that share another's form, as `many` shares `other`'s
    /// in a French file with two forms.
    shared: Vec<String>,
}

impl Plurals {
    /// The forms of a file in `locale` whose header is `header`.
    pub(super) fn of(header: &str, locale: &Locale) -> Self {
        let shared = Vec::new();
        let named = (|| {
            let (count, expression) = forms(header)?;
            let (_, usual, names) = usual(locale)?;
            let usual = Expression::parse(usual)?;
            let mut found: Vec<Vec<&str>> = vec![Vec::new(); count];
            for n in counts() {
                let form = usize::try_from(expression.value(n)?).ok()?;
                let name = *names.get(usize::try_from(usual.value(n)?).ok()?)?;
                let names = found.get_mut(form)?;
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            Some(found)
        })();
        let Some(found) = named else {
            return Self {
                named: None,
                shared,
            };
        };
        // A form for several categories is `other`'s, if it is among them.
        let mut named = Vec::new();
        let mut shared = Vec::new();
        for names in &found {
            let name = match names.as_slice() {
                [name] => *name,
                _ if names.contains(&"other") => "other",
                _ => {
                    return Self {
                        named: None,
                        shared: Vec::new(),
                    };
                }
            };
            if named.contains(&name.to_owned()) {
                return Self {
                    named: None,
                    shared: Vec::new(),
                };
            }
            named.push(name.to_owned());
            shared.extend(
                names
                    .iter()
                    .filter(|other| **other != name)
                    .map(|other| (*other).to_owned()),
            );
        }
        Self {
            named: Some(named),
            shared,
        }
    }

    /// The condition of the form numbered `form`.
    pub(super) fn when(&self, form: usize) -> When {
        match self.named.as_ref().and_then(|named| named.get(form)) {
            Some(name) => When::Plural(name.clone()),
            None => When::Is {
                what: FORM.to_owned(),
                value: form.to_string(),
            },
        }
    }

    /// The form a variant goes in: `Ok(None)` for one whose category shares
    /// another's form, and an error for one the file has no form for.
    pub(super) fn form(&self, when: &[When]) -> Result<Option<usize>, ()> {
        match when {
            [When::Plural(name)] => {
                let named = self.named.as_ref().ok_or(())?;
                match named.iter().position(|named| named == name) {
                    Some(form) => Ok(Some(form)),
                    None if self.shared.contains(name) => Ok(None),
                    None => Err(()),
                }
            }
            [When::Is { what, value }] if what == FORM && self.named.is_none() => {
                value.parse().map(Some).map_err(|_| ())
            }
            _ => Err(()),
        }
    }
}

/// The usual `Plural-Forms` of `locale`, as gettext writes it, with its
/// expression and the category of each form.
pub(super) fn usual(locale: &Locale) -> Option<(&'static str, &'static str, Vec<&'static str>)> {
    let full = locale.as_str().to_lowercase();
    let language = locale.language().map(str::to_lowercase);
    let found = |tag: &str| {
        LANGUAGES
            .lines()
            .filter(|line| !line.starts_with('#'))
            .find_map(|line| {
                let tags = line.split(';').next()?;
                let header = line.get(tags.len() + 1..)?.rsplit_once(';')?.0;
                let names = line.rsplit(';').next()?;
                let expression = header.split_once("plural=")?.1.strip_suffix(';')?;
                tags.split(' ')
                    .any(|known| known == tag)
                    .then(|| (header, expression, names.split(' ').collect()))
            })
    };
    found(&full).or_else(|| found(language.as_deref()?))
}

/// What gettext takes a file without `Plural-Forms` to say.
const GERMANIC: &str = "nplurals=2; plural=n != 1;";

/// The number of forms a header's `Plural-Forms` says, and its expression.
fn forms(header: &str) -> Option<(usize, Expression)> {
    let line = header
        .lines()
        .find_map(|line| line.trim().strip_prefix("Plural-Forms:"))
        .unwrap_or(GERMANIC);
    let mut count = None;
    let mut expression = None;
    for part in line.split(';') {
        match part.split_once('=') {
            Some((name, value)) if name.trim() == "nplurals" => count = value.trim().parse().ok(),
            Some((name, _)) if name.trim() == "plural" => {
                expression = Expression::parse(part.split_once('=')?.1);
            }
            _ => {}
        }
    }
    Some((count.filter(|count| (1..=6).contains(count))?, expression?))
}

/// gettext's expression of `n`, in C.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Expression {
    N,
    Number(u64),
    Not(Box<Expression>),
    Binary(Box<Expression>, Operator, Box<Expression>),
    If(Box<Expression>, Box<Expression>, Box<Expression>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

/// The operators of each level, the loosest first.
const LEVELS: [&[(&str, Operator)]; 6] = [
    &[("||", Operator::Or)],
    &[("&&", Operator::And)],
    &[("==", Operator::Equal), ("!=", Operator::NotEqual)],
    &[
        ("<=", Operator::LessOrEqual),
        (">=", Operator::GreaterOrEqual),
        ("<", Operator::Less),
        (">", Operator::Greater),
    ],
    &[("+", Operator::Add), ("-", Operator::Subtract)],
    &[
        ("*", Operator::Multiply),
        ("/", Operator::Divide),
        ("%", Operator::Remainder),
    ],
];

/// How deep an expression may be: one from a file is a stranger's.
const DEEPEST: usize = 64;

impl Expression {
    /// The expression `text`, which may end with `;`.
    fn parse(text: &str) -> Option<Self> {
        let text: String = text.chars().filter(|char| !char.is_whitespace()).collect();
        let text = text.strip_suffix(';').unwrap_or(&text);
        let (expression, rest) = Self::condition(text, 0)?;
        rest.is_empty().then_some(expression)
    }

    /// `a ? b : c`, or what binds more tightly.
    fn condition(text: &str, depth: usize) -> Option<(Self, &str)> {
        let depth = (depth < DEEPEST).then_some(depth + 1)?;
        let (condition, rest) = Self::binary(text, 0, depth)?;
        let Some(rest) = rest.strip_prefix('?') else {
            return Some((condition, rest));
        };
        let (then, rest) = Self::condition(rest, depth)?;
        let (otherwise, rest) = Self::condition(rest.strip_prefix(':')?, depth)?;
        Some((
            Self::If(Box::new(condition), Box::new(then), Box::new(otherwise)),
            rest,
        ))
    }

    /// The operators of `level` and those that bind more tightly, from the
    /// left.
    fn binary(text: &str, level: usize, depth: usize) -> Option<(Self, &str)> {
        let Some(operators) = LEVELS.get(level) else {
            return Self::unary(text, depth);
        };
        let (mut left, mut rest) = Self::binary(text, level + 1, depth)?;
        while let Some((operator, after)) = operators
            .iter()
            .find_map(|(written, operator)| Some((*operator, rest.strip_prefix(written)?)))
        {
            let (right, after) = Self::binary(after, level + 1, depth)?;
            left = Self::Binary(Box::new(left), operator, Box::new(right));
            rest = after;
        }
        Some((left, rest))
    }

    /// `!a`, `(a)`, `n` or a number.
    fn unary(text: &str, depth: usize) -> Option<(Self, &str)> {
        if let Some(rest) = text.strip_prefix('!') {
            let depth = (depth < DEEPEST).then_some(depth + 1)?;
            let (inner, rest) = Self::unary(rest, depth)?;
            return Some((Self::Not(Box::new(inner)), rest));
        }
        if let Some(rest) = text.strip_prefix('(') {
            let (inner, rest) = Self::condition(rest, depth)?;
            return Some((inner, rest.strip_prefix(')')?));
        }
        if let Some(rest) = text.strip_prefix('n') {
            return Some((Self::N, rest));
        }
        let digits = text.len()
            - text
                .trim_start_matches(|char: char| char.is_ascii_digit())
                .len();
        let (number, rest) = text.split_at(digits);
        Some((Self::Number(number.parse().ok()?), rest))
    }

    /// Its value for `n`. None where C's would be undefined.
    fn value(&self, n: u64) -> Option<u64> {
        Some(match self {
            Self::N => n,
            Self::Number(number) => *number,
            Self::Not(inner) => u64::from(inner.value(n)? == 0),
            Self::If(test, then, otherwise) => {
                if test.value(n)? == 0 {
                    otherwise.value(n)?
                } else {
                    then.value(n)?
                }
            }
            Self::Binary(left, operator, right) => {
                let (left, right) = (left.value(n)?, right.value(n)?);
                match operator {
                    Operator::Or => u64::from(left != 0 || right != 0),
                    Operator::And => u64::from(left != 0 && right != 0),
                    Operator::Equal => u64::from(left == right),
                    Operator::NotEqual => u64::from(left != right),
                    Operator::Less => u64::from(left < right),
                    Operator::LessOrEqual => u64::from(left <= right),
                    Operator::Greater => u64::from(left > right),
                    Operator::GreaterOrEqual => u64::from(left >= right),
                    Operator::Add => left.checked_add(right)?,
                    Operator::Subtract => left.checked_sub(right)?,
                    Operator::Multiply => left.checked_mul(right)?,
                    Operator::Divide => left.checked_div(right)?,
                    Operator::Remainder => left.checked_rem(right)?,
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(expression: &str, n: u64) -> Option<u64> {
        Expression::parse(expression)?.value(n)
    }

    #[test]
    fn an_expression_is_read_as_c_reads_it() {
        assert_eq!(eval("n != 1", 1), Some(0));
        assert_eq!(eval("(n != 1);", 2), Some(1));
        assert_eq!(eval("n==1 ? 0 : n==2 ? 1 : 2", 2), Some(1));
        assert_eq!(eval("n==1 ? 0 : n==2 ? 1 : 2", 7), Some(2));
        assert_eq!(eval("1 + 2 * 3 - 4 / 2 % 3", 0), Some(5));
        assert_eq!(eval("n > 1 && n < 5 || !n", 0), Some(1));
        assert_eq!(eval("n > 1 && n < 5 || !n", 5), Some(0));
        assert_eq!(eval("n >= 2 && n <= 4", 4), Some(1));
        assert_eq!(eval("n >= 2 && n <= 4", 1), Some(0));
        assert_eq!(eval("n == 3", 3), Some(1));
        assert_eq!(eval("0", 3), Some(0));
    }

    #[test]
    fn what_c_leaves_undefined_has_no_value() {
        assert_eq!(eval("n / 0", 1), None);
        assert_eq!(eval("n % 0", 1), None);
        assert_eq!(eval("n - 2", 1), None);
        assert_eq!(eval("n + 18446744073709551615", 1), None);
        assert_eq!(eval("n * 18446744073709551615", 2), None);
        assert_eq!(eval("n / 0 ? 1 : 0", 1), None);
        assert_eq!(eval("n ? n / 0 : 0", 1), None);
        assert_eq!(eval("n ? 0 : n / 0", 0), None);
        assert_eq!(eval("!(n / 0)", 1), None);
        assert_eq!(eval("n / 0 + 1", 1), None);
        assert_eq!(eval("1 + n / 0", 1), None);
    }

    #[test]
    fn what_is_no_expression_is_none() {
        for wrong in [
            "",
            "n ?",
            "n ? 1",
            "(n",
            "x",
            "n )",
            "99999999999999999999",
            "n +",
        ] {
            assert_eq!(Expression::parse(wrong), None, "{wrong}");
        }
        let deep = "(".repeat(100) + "n" + &")".repeat(100);
        assert_eq!(Expression::parse(&deep), None);
        assert_eq!(Expression::parse(&"!".repeat(100)), None);
        let fine = "(".repeat(10) + "n" + &")".repeat(10);
        assert_eq!(Expression::parse(&fine), Some(Expression::N));
    }

    fn plurals(header: &str, locale: &str) -> Plurals {
        Plurals::of(header, &locale.parse().expect("it is a tag"))
    }

    fn named(plurals: &Plurals) -> Vec<String> {
        let named = plurals.named.clone().unwrap_or_default();
        for (form, name) in named.iter().enumerate() {
            assert_eq!(plurals.when(form), When::Plural(name.clone()));
        }
        named
    }

    #[test]
    fn each_form_has_its_category() {
        let russian = "Plural-Forms: nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && \
                       n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);\n";
        assert_eq!(named(&plurals(russian, "ru")), ["one", "few", "many"]);
        assert_eq!(named(&plurals(russian, "sr-Latn")), ["one", "few", "other"]);
        let english = "Language: en\nPlural-Forms: nplurals=2; plural=n != 1;";
        assert_eq!(named(&plurals(english, "en")), ["one", "other"]);
        let japanese = "Plural-Forms: nplurals=1; plural=0;";
        assert_eq!(named(&plurals(japanese, "ja")), ["other"]);
        let portugal = "Plural-Forms: nplurals=2; plural=(n != 1);";
        assert_eq!(named(&plurals(portugal, "pt-PT")), ["one", "other"]);
    }

    #[test]
    fn a_category_that_shares_a_form_is_left_out() {
        let french = plurals("Plural-Forms: nplurals=2; plural=(n > 1);", "fr");
        assert_eq!(named(&french), ["one", "other"]);
        let many = [When::Plural("many".to_owned())];
        assert_eq!(french.form(&many), Ok(None));
        assert_eq!(
            french.form(&[When::Plural("other".to_owned())]),
            Ok(Some(1))
        );
        assert_eq!(french.form(&[When::Plural("two".to_owned())]), Err(()));
        assert_eq!(french.form(&[]), Err(()));
        let modern = "Plural-Forms: nplurals=3; plural=(n == 0 || n == 1) ? 0 : n != 0 && \
                      n % 1000000 == 0 ? 1 : 2;";
        assert_eq!(named(&plurals(modern, "fr")), ["one", "many", "other"]);
    }

    #[test]
    fn forms_without_categories_are_numbered() {
        let form = |form: usize| When::Is {
            what: FORM.to_owned(),
            value: form.to_string(),
        };
        let unknown = "Plural-Forms: nplurals=2; plural=n != 1;";
        for plurals in [
            plurals(unknown, "tlh"),
            plurals("Plural-Forms: nplurals=2; plural=n != 1", "ru"),
            plurals("Plural-Forms: nplurals=2; plural=n != 1;", "ru"),
            plurals("Plural-Forms: nplurals=3; plural=n != 1;", "nl"),
            plurals("Plural-Forms: nplurals=2; plural=n == 1 ? 0 : 0;", "nl"),
            plurals(
                "Plural-Forms: nplurals=3; plural=n == 1 ? 0 : n == 2 ? 1 : 2;",
                "nl",
            ),
            plurals("Plural-Forms: nplurals=2; plural=n / 0;", "nl"),
            plurals("Plural-Forms: nplurals=2; plural=n;", "nl"),
            plurals("Plural-Forms: nplurals=7; plural=n != 1;", "nl"),
            plurals("Plural-Forms: nplurals=x; plural=n != 1;", "nl"),
            plurals("Plural-Forms: plural=n != 1;", "nl"),
            plurals("Plural-Forms: nplurals=2; plural=n + ;", "nl"),
            plurals("Plural-Forms: nplurals=2; other;", "nl"),
        ] {
            assert_eq!(plurals.when(1), form(1));
            assert_eq!(plurals.form(&[form(1)]), Ok(Some(1)));
            assert_eq!(plurals.form(&[When::Plural("one".to_owned())]), Err(()));
        }
        let english = plurals(unknown, "en");
        assert_eq!(english.form(&[form(1)]), Err(()));
        let wrong = When::Is {
            what: FORM.to_owned(),
            value: "x".to_owned(),
        };
        assert_eq!(plurals(unknown, "tlh").form(&[wrong]), Err(()));
        assert_eq!(named(&plurals("Language: nl", "nl")), ["one", "other"]);
    }

    #[test]
    fn every_usual_form_has_a_category_of_its_own() {
        for line in LANGUAGES.lines().filter(|line| !line.starts_with('#')) {
            let tag = line.split([' ', ';']).next().expect("it names a language");
            let (header, _, names) =
                usual(&tag.parse().expect("it is a tag")).expect("it is there");
            let plurals = plurals(&format!("Plural-Forms: {header}"), tag);
            assert_eq!(named(&plurals), names, "{tag}");
        }
    }
}
