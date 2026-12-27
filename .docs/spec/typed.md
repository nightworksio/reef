# Typed keys

What `reef typed` writes ([SPEC §4.12](../../SPEC.md)), so that a missing key
or a wrong argument fails the build.

`reef typed [--lang ts|php|rust] [--check]` writes the keys of
the source catalogs and what each message is given, as types. An argument is what a
placeholder names, as `lunarlight-messageformat` reads the message's syntax
or its format's (`:name`, `{{name}}`, `{name}`, `%1$d`), and is taken as a
text, a number (a plural's count, `%d`, `{n, number}`), a moment (`{d,
date}`, `%tR`) or either text or number where it is written as it is. A
message the catalog chooses by a count (Laravel's `|`, i18next's `_one`) is
given a `count`. A format that does not say how it writes a placeholder (PO,
XLIFF) leaves its arguments open, and so does a text that does not read,
which `reef typed` names. The code is written with `lunarlight-codegen`, the
same for the same catalogs, byte for byte, and `--check` fails where a file
is not as it would be written.

## Settings

```toml
[typed.php]
class = 'App\Lang\Keys'
```

`[typed.ts]`, `[typed.php]` and `[typed.rust]` say what `reef typed` writes,
and each sets `out`, its file, and `formats`, the catalogs whose keys it
holds (TypeScript's preset: `i18next`, `vue-i18n` and `icu-json`; PHP's:
`laravel-php` and `laravel-json`; Rust's: every format but documents and
store listings). TypeScript takes `frameworks`, `vue-i18n` and `i18next`,
whose types are augmented (those whose catalogs the project has), and
`namespace`, i18next's `defaultNS` (`translation`); its preset `out` is
`types/reef.d.ts`. PHP takes `class` (`App\Lang\Keys`), whose file is
where Composer finds it in Laravel (`app/Lang/Keys.php`), and `stub`
(`stubs/reef.stub`). Rust's `out` is `src/keys.rs`. Without a `[typed.*]`,
`reef typed` writes TypeScript and PHP where the project has their catalogs,
and Rust only when asked for.

## What each language gets

- TypeScript: a `.d.ts` with `ReefMessages`, each key's arguments, and
  `ReefKey`; for vue-i18n, `DefineLocaleMessage` with the keys nested at
  each `.`; for i18next, `CustomTypeOptions` with `defaultNS` and the
  resources by namespace, each plural form under its suffix and a plain
  message's type its text, from which i18next's own types read what `t` is
  given.
- PHP: a final class with a constant for each key (`AUTH_FAILED =
  'auth.failed'`), and a PHPStan stub that holds `__()` and `trans()` to the
  class's constants (`Keys::*`) and `trans_choice()` to the keys chosen by a
  count. PHPStan cannot tie a key to the shape of `$replace`.
- Rust: a module with `Message` (a key and its arguments, for the app's own
  library to format), `KEYS`, and a function for each key that takes the
  message's arguments: `auth_failed()`, `cart_items(count)`.

## What holds for each

- Two keys that give one name (`a.b` and `a_b`), or a key that gives none,
  are named, and nothing of that language is written.
- A catalog's text and keys are a stranger's: each is written as a string
  literal, and none in a comment, where rustdoc would run a code block,
  PHPStan read a tag and an editor show HTML. A doc comment is a fixed
  sentence until `lunarlight-codegen` writes such a text inert.
- Every catalog is read and every file written through `lunarlight-files`,
  below the project's root and through no link.
