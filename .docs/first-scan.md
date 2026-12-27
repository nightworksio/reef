# The first scan

`reef check` on three apps of our own (TODO R2.4), on 2026-12-27: what it said
that was not so, and what was changed because of that. The apps were only read.
Each was checked as `reef init` sets it up, and `[scan]` left as it wrote it.

| App | Holds | `reef init` |
|---|---|---|
| Beatrax | Laravel, 35 modules, 25 languages beside English | finds every catalog; the namespaces of three modules had to be set by hand |
| Happklaar | Laravel and Vue, Dutch beside English | finds every catalog, a module's own namespace and Android's strings |
| OpinionsBox | no translations yet | nothing to check |

Beatrax's modules hand their namespace to a trait of its own, which loads the
translations. `reef init` runs no code, so it cannot see that `EmailScan` is
`email-scan::`; it says that each is a guess, and of which catalogs.

## What failed, before and after

| | Beatrax before | Beatrax after | Happklaar before | Happklaar after |
|---|---|---|---|---|
| `syntax` | 140 | 0 | 0 | 0 |
| `plurals` | 215 | 0 | 0 | 0 |
| `placeholders` | 96 | 54 | 14 | 2 |
| All | 451 | 54 | 14 | 2 |

## What was not so, and was changed

| What it said | Why it was wrong | Now |
|---|---|---|
| A Turkish text lacks its plurals | Laravel shows Turkish one form for every count, so one text is all there is | in a language with one form, a text without `\|` is whole, for Laravel, vue-i18n and i18next. Android and gettext ask for a plural by itself, so there it is still said |
| `{0} …\|[1,1] …\|[2,*] …` lacks `one` and `other` | the counts leave no number for them | counts that cover every number from 1 need no category beside them |
| `o plată\|:count plăți` lacks `:count` in `one` | "a payment" says it | a text for one number alone may leave the count out: `=0`, and `one` where a language's `one` is 1 and no other, as it is in Romanian and not in French. A text with a placeholder the message has not is still told that it misses the count, as that may be it, written wrong |
| `:hoursh` is missing beside `:hoursгод` | `h` is a unit written against `:hours`, and is translated | Laravel's placeholders are compared as Laravel replaces them, by Lunarlight's `compare_laravel` |
| `:Attribute` is no placeholder beside `:attribute` | it is the same value with a capital | so it is, also where only a scan finds the placeholder, as in a Vue app's copy of Laravel's texts |
| A module's keys are used by no code, where a catalog of its own names its namespace beside `Modules/*/…` | its files were read twice, under two namespaces, and would have been translated twice | a file two catalogs lead to is of the one that says more of its path |

## What is not so, and still said

- **`:nm` is missing beside `:nmin`** (Beatrax, 54). The code passes `n`, and `m`
  and `min` are units. In letters of ASCII nothing in the texts says so: `:nmin`
  may as well be a value of its own. The code does say so, and the scan knows
  which values a call passes, so the check is to be told.
- **A key used in `@js(…)` within an attribute is used by no code** (Beatrax, 21
  of the 27 keys it is told of). `lunarlight-facts` does not read a directive there. It is asked
  for, and being built.
- **A key the code builds is used by no code**, as `'.snooze_'.$this->value`. That
  is what `dynamic` of `[scan]` is for. So it is for the texts an iPhone asks
  permission with, which the build of the app reads and no code of Laravel's.

## What was so

- Happklaar's mails of an invoice and of a credit note ask for
  `invoicing::email.…`, and the texts are at `invoicing::invoicing.email.…`, so
  Laravel would show the keys. The scan led to it only by calling the texts
  unused. No check says that code asks for a key that is not there: that is the
  gap that matters most of what this scan found.
- `validation.unique` of Happklaar says "this email address" for every
  `:attribute`. It is a choice there, and one that a check is right to name.
- Three voice commands of Happklaar have more variants in Dutch than in English,
  and are said to be orphans. A list has as many items as a language needs, so
  this may be too strict for lists.
