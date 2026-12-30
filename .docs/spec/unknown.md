# Unknown keys

Code that asks for a key no catalog has shows whoever uses the app the key:
`auth.failed` where a sentence should be. `unknown` of `[checks]` says so, at the
file and the line that ask.

```toml
[checks]
unknown = "error"                                  # the preset
unknown = "warn"                                   # it never fails the gate
unknown = { default = "error", unsure = "error" }  # it always does
unknown = { default = "error", unsure = "off" }    # only what is certain is said
```

## What is certain, and what is not

A key is certain to be missing where a call of the framework's writes it out in
full and nothing else explains it. What may be right is `unsure`: a warning, and
never more serious than `unknown` itself unless `reef.toml` says so.

| Code | |
|---|---|
| `__('auth.typo')` | certain |
| `__('auth.' . $why)`, and no key starts with `auth.` | unsure: the code builds the key |
| `__('Save changes')`, `__('Dashboard')` | unsure: Laravel shows the key where there is no text, which may be what is meant |
| `__('package::a.b')`, and no key of the project has that namespace | unsure: it may be a package's. Where it is a module's, its catalog lacks its `namespace` |
| `t('a.b', 'Save')`, `t('a.b', { defaultValue: 'Save' })`, `<Trans i18nKey="a.b">Save</Trans>` | unsure: the code says what is shown in its place, in one language |
| `t('a.b')` in a file that names no framework | unsure: `t` may be another's |
| any, where a catalog could not be read, or has no file of the source language | unsure: the key may be in there |

What is certain is a finding for each key and file. What is not is one for each
file, so that an app whose keys are its texts is not told of each.

## What is not looked for

- A key of which nothing is written out: `__($key)`.
- A call that asks whether there is a text: `Lang::has`, `te`.
- The keys a framework has texts of its own for, such as Laravel's
  `validation.required`.
- What `dynamic` of `[scan]` names. That is where a key goes that is kept
  elsewhere, as a package's: `dynamic = ["filament::*"]`.
- Code the scan passes over, as tests are ([SPEC](../../SPEC.md) §4.4).
