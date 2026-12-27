# The first scan

`reef check` on three apps of our own (TODO R2.4), on 2026-12-27: what it said
that was not so, and what was changed because of that. The apps were only read.
Each was checked as `reef init` sets it up, and `[scan]` left as it wrote it.

| App | Holds | `reef init` |
|---|---|---|
| Beatrax | Laravel, 35 modules, 25 languages beside English | finds every catalog; the namespaces of three modules had to be set by hand |
| Happklaar | Laravel and Vue | sets up a `reef.toml` that `reef check` reads |
| OpinionsBox | no translations yet | nothing to check |

Beatrax's modules hand their namespace to a trait of its own, which loads the
translations. `reef init` runs no code, so it cannot see that `EmailScan` is
`email-scan::`; it says that each is a guess, and of which catalogs.

## What failed in Beatrax, before and after

| | Before | After |
|---|---|---|
| `syntax` | 140 | 0 |
| `plurals` | 215 | 0 |
| `placeholders` | 96 | 2 |
| All | 451 | 2 |

Happklaar is not public, so what was found in it is not told here, but for what
it taught of Reef.

## What was not so, and was changed

| What it said | Why it was wrong | Now |
|---|---|---|
| A Turkish text lacks its plurals | Laravel shows Turkish one form for every count, so one text is all there is | in a language with one form, a text without `\|` is whole, for Laravel, vue-i18n and i18next. Android and gettext ask for a plural by itself, so there it is still said |
| `{0} …\|[1,1] …\|[2,*] …` lacks `one` and `other` | the counts leave no number for them | counts that cover every number from 1 need no category beside them |
| `o plată\|:count plăți` lacks `:count` in `one` | "a payment" says it | a text for one number alone may leave the count out: `=0`, and `one` where a language's `one` is 1 and no other, as it is in Romanian and not in French. A text with a placeholder the message has not is still told that it misses the count, as that may be it, written wrong |
| `:hoursh` is missing beside `:hoursгод` | `h` is a unit written against `:hours`, and is translated | Laravel's placeholders are compared as Laravel replaces them, by Lunarlight's `compare_laravel` |
| `:Attribute` is no placeholder beside `:attribute` | it is the same value with a capital | so it is, also where only a scan finds the placeholder, as in a Vue app's copy of Laravel's texts |
| `:nm` is missing beside `:nmin` (Beatrax, 52) | the code passes `n`, and `m` and `min` are units | a text of Laravel's is compared by the names the code passes, where all are known: [placeholders](spec/placeholders.md) |
| A key used in `@js(…)` within an attribute is used by no code (Beatrax, 21 of the 27 keys it is told of) | a directive there was not read | `lunarlight-facts` reads one, which landed after this scan. Scanned again, Beatrax is told of 6 |
| A module's keys are used by no code, where a catalog of its own names its namespace beside `Modules/*/…` | its files were read twice, under two namespaces, and would have been translated twice | a file two catalogs lead to is of the one that says more of its path |

`reef init` also finds catalogs in a directory of any case now: a module of
nwidart's may keep them in `Lang`, which its service provider then loads.

## What is not so, and still said

- **`:hoursh` is missing beside `:hourssa`** (Beatrax, 2, of one text). A helper
  of the app takes its key too, and what that does with it is not known.
- **A key the code builds is used by no code**, as `'.snooze_'.$this->value`. That
  is what `dynamic` of `[scan]` is for. So it is for the texts an iPhone asks
  permission with, which the build of the app reads and no code of Laravel's.

## Text written in code

[`hardcoded`](spec/hardcoded.md) was built after this scan and tried on Beatrax
the same day, set up as `reef init` does. It said 45 things in 25 files, and not
one was a text to translate. It says none now.

| What it said | Why it was wrong | Now |
|---|---|---|
| `Beatrax`, `Gmail`, `Microsoft 365`, `Mijn ICS` | names | a name the project's own translations keep is none |
| `account:`, `esc`, `true`, `NULL`, `CSV`, `Ctrl+K`, `XXXX-XXXX` | what somebody types or presses, a value, a format | one word has to be written as a label is |
| `php artisan`, `SELECT * FROM users` | code, in an element of the class `font-mono` | what is in one is passed over |
| `const CACHE_NAME = …` | a service worker written as a Blade template | a template that is no page is passed over |
| `class="text-xl …">` | the rest of a tag whose name the page writes | a text with an attribute in it is none |

## What no check said

- **Code that asks for a key that is not there.** Laravel then shows the key to
  whoever uses the app. The scan knew of it, and `reef check` said only that
  the texts it should have asked for are used by no code. It was the gap that
  mattered most, and [`unknown`](spec/unknown.md) fills it.
- **A list with more items in one language than in another** is told that the
  items are orphans. A list of the words a voice command may be given in has
  as many as a language needs, so this may be too strict for lists.
