# Screenshots

A picture of each text where it stands in the running app
([SPEC §4.7](../../SPEC.md)): what a translator needs most for a short one,
such as `Open`, which is a button here and a state there.

1. `reef screenshots --mark` writes the source's own texts in the place of the
   [test language](pseudo.md), each with a number around it that no page shows.
2. Run the app, and set its language to the test language, `en-XA`.
3. `reef screenshots` visits each page with a browser of this machine, finds the
   texts by their numbers, and keeps a picture of each, with a box around it.
4. `reef pseudo --remove` takes the marked texts away.

The browser is looked for on the `PATH`. `--binary <file>` names one that is not
there, as on a Mac:

```sh
reef screenshots --binary "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
```

It says how many texts have a picture and names those that have none: a text no
page showed, or one the app never uses.

```toml
[screenshots]
base_url = "http://127.0.0.1:8000"
pages = ["/", "/login", "/invoices/1"]
steps = ".reef/steps.json"
```

| Setting | Preset | |
|---|---|---|
| `base_url` | none | where the app runs. A run without it stops |
| `pages` | `["/"]` | the pages, each a path of the app |
| `steps` | none | a file of what is done first, such as signing in |
| `browser` | `chrome` | `chrome`, `chromium`, `edge` or `firefox`, which has to be installed: none is downloaded |
| `viewport` | `1280x800` | the page's width and height, in pixels |
| `margin` | `48` | how many pixels of the page are around a text, 1024 at most |
| `send` | `false` | whether an engine is sent the pictures |

## Signing in

`steps` is a list, in JSON, of what is done once before the pages:

```json
[
  { "go": "http://127.0.0.1:8000/login" },
  { "fill": "#email", "with": "APP_EMAIL" },
  { "fill": "#password", "with": "APP_PASSWORD" },
  { "click": "button[type=submit]" },
  { "at": "http://127.0.0.1:8000/home" }
]
```

`with` names a variable of the environment, so no password is in the file. Sign
in as somebody with made-up data: what is on the page is in the pictures.

## What is kept

The pictures are in `.reef/screens`, each named by the digest of its bytes, with
`index.json`, which says which text has which. Commit them for a translator who
does not run the app, or leave them out.

The editor shows each beside its message ([editor](editor.md#beside-a-message)),
to everybody who is signed in, with a role or none.

- One picture of each text: the first that shows it whole, or else the first.
- A run that shot every page replaces them all. After one that did not, a text it
  did not find keeps the picture it had.

## What an engine is sent

Nothing, unless `send = true`. Everything else that goes to an engine passes the
redactor first, and nothing can redact a picture: a customer's name on the page
is in it. With `send`, and a context of `level = 3` for the language, an LLM is
sent the picture of each text beside it. A translation service takes none.

A model that reads no pictures refuses the request. Set its own level in
`[context.engine.<id>]` to 2.

## What a mark changes

A mark is 28 to 34 characters that are drawn as nothing. The page looks as it
does without, but for:

- An app that cuts a text at a number of characters cuts it sooner.
- A drop cap (`::first-letter`), and PHP's `ucfirst`, do nothing to it.
- In vue-i18n a mark ends before a link the text ends in, `@:key`, and a text
  that is such a link alone carries the mark of the text it links to.
- A text that is a value the app reads, such as a date's pattern, has no mark.

So never ship an app with marked texts in it.
