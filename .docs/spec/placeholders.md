# Placeholders the code passes

`placeholders` holds a translation to the placeholders of its source. Laravel
replaces a name wherever it stands, so nothing in `:nm` says where the name
ends: it is the value `nm`, or the value `n` and an `m` for minutes. A
translation writes that unit in its own language, `:nmin`, and is right.

The code says which it is, as it passes `n`. So where `reef check` reads the
code, a text of Laravel's is compared by the names passed into it
(`messageformat`'s `compare_laravel_with`).

## Where they are known

Only where the scan saw all of them. It did where, for one key:

- every call that may ask for it is one of Laravel's own: `__`, `trans`,
  `trans_choice`, `Lang::get`, `Lang::choice`, `@lang` or `@choice`, or a helper
  of the app that `[[scan.call]]` names with its `values`, with the key written
  out;
- each writes out what it passes, `['n' => $n]`, or passes nothing;
- those that pass any pass the same names. `trans_choice` passes `count` too.

It did not, and the texts are compared as before, each name read to the end of
its word, where

- a call passes a variable, a list that takes another in, a name the code
  builds, or a function, which Laravel writes for a tag;
- another helper of the app takes the key, or the code has it elsewhere, as in
  a list it goes through;
- `dynamic` of `[scan]` names the key;
- the key is a sentence, and some call takes a key of which nothing is written.

A value that is not known could be one that a translation lacks, so nothing is
taken for right on part of them.

## A helper of the app

A helper that looks a text up is named in `reef.toml`, and `values` says which
of its arguments, from 0, holds what goes into the text:

```toml
[[scan.call]]
framework = "laravel"
name = "Copy::of"          # Copy::of('wait.left', ['hours' => $hours])
key = 0
values = 1
```

What it passes is then known as Laravel's own is. An argument given by its name
is not, as the helper calls it what it likes.

Without `values`, or where the code hands the key to something `reef.toml` does
not name, a placeholder may end before its letters do, and nothing says so:
`:hoursh` may be `:hours` and an `h`. Where it and one of the translation start
alike, what is wrong only if they do not is a warning that says how to settle it,
and no failure. One that is gone, or starts like none, fails as it always does.

## What does not ask the code

- `reef translate`: a text an engine writes keeps each placeholder as the source
  has it.
- The editor, whose checks are of the one text somebody types.
- `reef check` where `unused`, `unknown` and `hardcoded` are all off, which reads
  no code.
