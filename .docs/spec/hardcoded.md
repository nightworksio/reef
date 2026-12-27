# Text written in code

A text the app shows and no catalog has is read in one language by everybody.
`hardcoded` of `[checks]` says where the code has one, at the file and the line.

```toml
[checks]
hardcoded = "warn"   # the preset; "error" fails the gate, "off" looks for none
```

It is told to be right far more often than wrong, as a check that is often
wrong is turned off. What may be a name, a value or a code is passed over, and
so some texts are missed.

## What is looked at

- **The text of a page**: of a Blade template, of the HTML in a PHP file, of a
  Vue template and of JSX, and a text its code writes there: `{{ 'Pay now' }}`.
- **An attribute a person reads**, on any element or component, also bound, as
  `:label="'Your name'"` on a component of Blade or Vue.
- **What is handed to a call that shows it.** In a list, each of its texts. Of
  a choice, each: `$paid ? 'Paid' : __('a.b')`.

What the code puts into a text is `…`: `Delete …`. What a call answers is not
looked at, so a text handed to `__`, `t` or any other call is none.

| Preset | |
|---|---|
| Attributes | `alt`, `title`, `placeholder`, `label`, `aria-label`, `aria-description`, `aria-placeholder`, `aria-roledescription`, `aria-valuetext`, `caption`, `description`, `heading`, `subheading`, `subtitle`, `hint`, `helper-text`, `tooltip`, `error-message`, `data-tooltip`, `data-bs-title`, `data-confirm`, `wire:confirm`; `value` of a button's `<input>`, `content` of `<meta>` for a description and Open Graph's title |
| Laravel | `->with()` and `->flash()` under `status`, `success`, `error` and the like, `->withErrors()`, `ValidationException::withMessages()`, `@section('title', …)` |
| Laravel's mails | `->subject()`, `->line()`, `->action()`, `->greeting()` and `->salutation()` of a `MailMessage`, the subject of a `Mailable` and an `Envelope`, in a file that imports one |
| Filament | `->label()`, `->placeholder()`, `->helperText()`, `->hint()`, `->title()`, `->body()`, `->description()`, `->heading()`, `->tooltip()`, `->options()`, those of a modal, an empty state and the navigation, `Section::make()`, `Tab::make()`, `Step::make()`, `Fieldset::make()`, `Stat::make()`, in a file that imports from `Filament\`. Not in a chain with `->translateLabel()` |
| JavaScript | `alert`, `confirm`, `prompt`, and `toast` with its `success`, `error`, `info`, `warning`, `message` and `loading` |

The whole list is in `crates/reef-scan/src/shows.rs`.

## What is passed over

- What `lunarlight-prose` takes for a token: a
  URL, a path, a key, class names, a number, a pattern.
- One word that is not written as a label is, with a capital first: `km`, `of`,
  `USD`, `NULL`, `Ctrl+K`. `Save` and `保存` are told.
- **A name alone**: a term the glossary has with `keep = true`, and one that
  the project's own translations keep. Where a message with `Beatrax` in it has
  `Beatrax` in its translations too, in three or more and in nine of ten, it is
  a name. A new project has no such translations: name the app in the glossary.
- What is in `<code>`, `<pre>`, `<kbd>`, `<samp>`, `<var>`, `<script>` and
  `<style>`, in an element with `translate="no"` or the class `font-mono`, and
  the name of an icon (`material-icons`, `<v-icon>`).
- What `<Trans>`, `<i18n-t>` and `v-t` show where a key has no text.
- A file in a directory named for a language of the project, as
  `mails/nl/paid.blade.php`: it is a translation itself.
- Comments, tests, and what else `[scan]` passes over.
- A log, an exception, a line on a console, and any other call that is not
  known to show its text.

And, as it is not certain or cannot be read yet:

- a text kept in a variable, a constant, a property or a list first, as
  Filament's `$navigationLabel`, and one a function of its own answers;
- Alpine's `:title="'Close'"` and `x-text` on an element, which are a script;
- HTML in `@verbatim`, and a tag whose name the page writes, `<{{ $tag }}>`;
- a Blade template with no element, which may be a script or a list for a
  machine, unless it extends, fills or uses a layout or a component;
- Rust, but for the calls a project names.

## Leaving one alone

A comment that starts with `reef-ignore`, in any language:

```blade
{{-- reef-ignore -- the name of a bank --}}
<p>
    Mijn ICS
</p>

<p>Mijn ICS</p> {{-- reef-ignore --}}
```

| | Leaves alone |
|---|---|
| `reef-ignore` on a line of its own | the next line, and the whole of the element, the call, the statement or the function that starts there |
| `reef-ignore` after code | that line |
| `reef-ignore-next-line` | as the first, wherever it stands. JSX needs this one: `{/* reef-ignore-next-line */}` |
| `reef-disable` … `reef-enable` | the lines between them |
| `reef-ignore-file` | the file |

A reason follows ` -- `. A word before it names the check, `reef-ignore
hardcoded -- a name`, and any other word names another, so a reason without its
` -- ` leaves nothing alone.

## Settings

```toml
[scan.hardcoded]
enabled = true                 # false looks for none, whatever [checks] says
ignore = ["**/DevMode/**"]     # files, beside those [scan] passes over
presets = true                 # false: only what is named here, and a page's text
attributes = ["data-hint"]     # what else is read; `dataHint` is the same
ignore_elements = ["x-code"]   # what else holds no text
min_letters = 2                # of a text, the fewest letters,
min_words = 1                  # the fewest words,
min_letter_share = 50          # and the least of it that is letters, in percent
lone_words = "capitalised"     # "any": also `km` and `USD`
learn_names = true             # false: a name is told unless the glossary keeps it
  [[scan.hardcoded.call]]      # what else shows a text
  name = "Banner::show"        # as [[scan.call]] writes one; `Banner` is `new Banner()` too
  text = 1                     # the argument that is the text, from 0
```

`<x-banner text>` as a `name` is the attribute of that element alone. A call
named here counts in every language.

## What a finding is

One for each file, at its first text, with ten of its texts, each with its lines
and cut at sixty characters, and how many more there are. An app that was never
translated has hundreds: one finding for each would bury the rest of the gate,
and GitHub shows ten annotations of a kind for a step. A file is also what
somebody takes on at a time.

Each text passes `lunarlight-redact` before it is cut and quoted, so a
credential in the code is in no report.

The code is read once, for `unused`, `unknown` and `hardcoded` together, and not
at all where all three are off.
