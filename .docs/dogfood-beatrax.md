# Reef on Beatrax

The trial of TODO R7.1, on 2026-12-30, on a fresh clone of
[beatrax-app/beatrax](https://github.com/beatrax-app/beatrax) at `8a3f597`: what
was set up, what Reef said, what was wrong with Reef and is mended, and what is
still to do. No engine was asked for a translation.
[The first scan](first-scan.md) is of the same app, three days earlier.

## What the app has

| Catalogs | Files | In Reef |
|---|---|---|
| `Modules/*/Resources/lang/{locale}/*.php`, 30 modules | 162 in English | yes |
| `Modules/Mobile/Resources/ios/lang/{locale}/*.php`, what iOS asks permission with | 1 in English, 3 messages | yes |
| `lang/{locale}/*.php`, Laravel's own texts, 274 messages | 4 in each of 25 languages, none in English | no: the English is in `vendor/` |
| `mobile-app/lang`, `mobile-app/Modules` | links to the trees above | not followed, and not needed |
| Store listings | one Markdown page | no: it is in English only by decision |

What Reef holds is 4,126 messages in 163 catalogs, each complete in 25
languages.

## What was set up

- `reef.toml`, with five `[[catalog]]`s. Three modules need a `namespace`
  (`dev`, `drift-alerts`, `email-scan`), as a trait of the app's own loads them.
- `[[scan.call]]` for the app's `Lang::arms`, `CopyLine::of`,
  `CopyLine::plural` and `CopyParam::line`; `dynamic` for the iOS texts and for
  `recurring::review.snooze_*`, which an enum builds.
- `missing` and `orphans` as errors, as the app's own tests have them, and a
  `max_ratio` of 1.8 in place of 1.4.
- A job in `ci.yml` that runs the Action with `command: check`, pinned by its
  SHA, with `continue-on-error`
  ([beatrax-app/beatrax#905](https://github.com/beatrax-app/beatrax/pull/905)).

## What the gate said

| | As `reef init` has it, with the namespaces | With the app's `reef.toml` | The same, with Reef mended |
|---|---|---|---|
| `placeholders`, failures | 2 | 2 | 0 |
| `length`, warnings | 661 | 3 | 3 |
| `unused`, warnings | 2, of 6 keys | 0 | 0 |
| `missing`, `orphans`, `unknown`, `plurals`, `markup`, `syntax`, `hardcoded` | 0 | 0 | 0 |

**None was a mistake in the app.** The two failures were of one Turkish text:
`:hourssa` is `:hours` and the unit `sa`, as English has `:hoursh`. The three
long texts are whole sentences, two in Greek and one in Hungarian.

The checks were tried too, on a copy with mistakes put in: a key left out, a
file left out, a placeholder lost, a plural form lost, an orphan, unknown keys
in PHP and in Blade, and a sentence written in a template. Each was told.

## Lossless

- 96,372 translations in 4,022 files were each written again as the text they
  were, from a memory made of the files. Every one of the 4,075 translated
  files was byte for byte what it had been. The other 6,778 were not tried:
  1,562 have plurals the test did not name, 4,425 have an English text with more
  than one translation, and 791 the memory had a note on.
- One message was taken out of each of 135 Dutch files and put back by the
  mended Reef. All were written, and 132 files were then what they had been. In
  the other three the line is on the other side of a comment: a comment stays
  with the line after it.
- `reef pseudo` wrote 163 catalogs with all 4,126 messages, and `--remove` took
  the files and their directories away.

## What was wrong with Reef, and is mended

All seven in [nightworksio/reef#63](https://github.com/nightworksio/reef/pull/63).

| What happened | Now |
|---|---|
| A catalog without a source was passed over in silence. With a mistake in every `path`, `reef check` said `[ok]`, "0 messages in 0 catalogs" | it fails, at its line of `reef.toml`, and `reef doctor` says it too |
| `tm-exact` did not look at the key, so where one English text has two translations, each key got the same one | the translation the memory has of that very key comes first |
| A term with `keep = true` could not be declined: `Beatraxiin` was said to lack `Beatrax`, 336 times in ten languages | it may take an ending |
| `reef translate` did not hold a proposal to the glossary, and wrote what `reef check` then failed | a proposal is held to the glossary and the style guide |
| What a project's own helper passes was not known, so `:hourssa` failed | `values` of a `[[scan.call]]` says which argument has the values |
| `reef pseudo --remove` left its directories, empty, which an app that lists its languages by them then finds | it removes those it emptied |
| A new key went last in its group | it goes where the source has it |

## What is not there, or could be better

- `reef translate --dry-run` counts messages. It says no tokens, and not which
  messages the redactor would keep from an engine.
- SPEC §4.13 names `reef scan`, `reef status` and `reef export`, and the binary
  has none of them.
- The memory starts empty, and no command fills it from the translations the
  files have.
- A finding of a text names its file and no line, so its annotation is not
  beside the text.
- A `[[scan.call]]` names one argument that is a key, and `Lang::arms` takes any
  number of them.
- `'recurring::review'`, handed to a helper within `Lang::get(…)`, is taken for
  the name of a view, and the keys under it for unused.

## Still to do

- [ ] One language translated by a machine at level 2 and reviewed in
      `reef edit`. It was put off on 2026-12-30: nothing is missing, so as the
      app stands `reef translate` has nothing to ask for.
- [ ] `lang/`: its catalog can name Laravel's English as its `source`, in
      `vendor/laravel/framework/src/Illuminate/Translation/lang/en/`, in a job
      that installs the app's dependencies first.
- [ ] The store listings: first a decision to translate them, then a file for
      each field, as fastlane has them. Reef has no format for the Microsoft
      Store.
