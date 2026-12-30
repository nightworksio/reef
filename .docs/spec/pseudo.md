# The test language

What `reef pseudo` writes ([SPEC §4.7](../../SPEC.md)): the texts of the source,
marked, so that the running app shows what is wrong with it before anybody
translates.

| In the app | It is |
|---|---|
| `[Šáṽé çĥáñĝéš~~~~~]` | right |
| `Save changes` | a text that never went through a catalog |
| `[Šáṽé çĥáñ` | cut off: a language with longer words does not fit |
| `[Ýöü ĥáṽé~~~~] 3 [ɱéššáĝéš~~~~]` | a sentence put together from pieces, which no other language can put in its own order |

`reef pseudo [--config <file>] [--dry-run] [--remove]` writes, for every source
catalog, the catalog of the test language beside it, by the paths and in the
format a translation has: `lang/en_XA/shop.php` for `lang/en/shop.php`. Then set
the app's language to it. `--dry-run` says what it would write, and `--remove`
removes every file it wrote.

A file is made anew from its source, so a second run changes nothing, and a
changed source changes its own messages.

## Settings

```toml
[pseudo]
locale = "en-XA"
preset = "expanded"
formats = ["laravel-php", "laravel-json"]
```

| Setting | Preset | |
|---|---|---|
| `locale` | the source's language in the region `XA` | its tag |
| `preset` | `expanded` | `expanded`: accents, 40% longer, in brackets. `accented`: accents alone. `bracketed`: brackets alone |
| `accents` | as the preset | whether letters have accents |
| `longer` | as the preset | how much longer a text is, in percent, up to 200 |
| `brackets` | as the preset | what is before and after a text, `["[", "]"]` |
| `formats` | every one it can write | the catalogs it is written for |

## Its tag

`XA` is a region ISO 3166 leaves to its users for ever, so nobody has it as a
real one. Android and CLDR call their own test language `en-XA`. The language
before it is the source's, as the texts have its plurals: `nl-XA` for a project
written in Dutch.

Give it no tag you may translate into one day. If you do, run `reef pseudo
--remove` before that language goes into `locales`, or its files are read as the
translations.

- **i18next and vue-i18n** take any tag. i18next asks `Intl` for its plurals, and
  gets English's. A text that is left out falls back to `en`.
- **Laravel** takes any name, and Reef writes `en_XA`. It knows the plurals of a
  fixed list of tags only, and shows any other the first one for every count. So
  a plural is written by its counts, which it reads in every language: `{1} [Öñé
  ðáý~~~]|[0,*] [:count ðáýš~~]`.
- **Android** has the directory `values-en-rXA`. Leave `pseudoLocalesEnabled` off,
  or its own texts of that language stand beside these.
- **gettext** has `en_XA`, with the plural rule in the file. Set it with
  `LANGUAGE`, as the system has no such locale.
- **Apple's** catalogs are passed over: a String Catalog holds every language in
  one file, which is yours, and Reef does not write `.strings`. Xcode has test
  languages of its own, in the options of a scheme's Run.

A store listing is passed over too, as no app shows it.

## What of a text stays

Placeholders, tags, links, mail addresses and HTML entities, in each format's own
way, and the syntax of ICU and MessageFormat 2. So does a whole text that is a
value the app reads: a link, a path, a number, a date's pattern (`d-m-Y`).

What is written is read again. A message that would lose a placeholder, or whose
source does not read, is left out and named. The app shows it in the source
language.

## It is no translation

- `locales` may not name it, and a catalog of it is none of the project's: no
  command checks, counts, translates, serves or types it. A document of it is no
  source, and its files are not scanned.
- It has no states in `.reef/state` and no line in the memory.
- `reef init` takes no language in the region `XA` for one of the project's.

## Files it did not write

`.reef/pseudo.json` has the SHA-256 digest of each file it wrote. A file whose
bytes are others is somebody's, whatever it is called: then nothing at all is
written, and the files are named. `--remove` leaves such a file too, and says so.
A file whose source is gone, or that has the tag `[pseudo]` had before, is
removed by the next run.

A directory goes with the last file Reef removed from it, so that an app that
lists its languages by their directories does not find `en_XA`. One that holds
anything else, an empty directory too, stays, and so does a link.

If `.reef/pseudo.json` is lost, a file that is exactly what would be written is
taken back into it, and any other has to be removed by hand.

## In git

Leave it out: it is made from the source in a second, would be in every change
of a text, and is no use to who reads one. The first run says what to add to
`.gitignore`; Reef does not write that file, as it does not `.gitattributes`. Who
wants it on a server runs `reef pseudo` there as part of the build, or commits it
together with `.reef/pseudo.json`.
