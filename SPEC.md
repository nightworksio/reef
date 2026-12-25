# Reef — specification

Status: **being built**; [TODO.md](TODO.md) says what exists. Private
(`github.com/nightworksio/reef`) until decided otherwise. Written 2026-12-04 from a planning session.
Where this and the code later differ, the code is what is, and this file is
updated in the same PR.

---

## 1. Product

### 1.1 The gap

Translating an app today means choosing among:

- **Hosted platforms** (Crowdin, Lokalise, Phrase, Locize): paid per seat or
  per word, and a vendor's database owns your strings.
- **Self-hosted platforms** (Tolgee, Weblate): open, but each is a server
  with its own database to run and maintain, and Tolgee's self-hosted
  business features are paid.
- **inlang + Paraglide**: git-based with nothing to host, which is the
  closest idea. But it is TypeScript-first, wants its own project format, and
  its editor needs translators to have a GitHub account.
- **AI-translate-my-JSON CLIs** (Lingo.dev, Languine, localeci, lin…): fine
  for JSON in a JS app. They mostly know one ecosystem, have no idea how a
  string is used, and treat a translation as done once a model wrote it.

None of them takes **the files you already have, in the languages you already
write, and makes every step configurable**: where the truth lives, which
engine translates, how much context it gets, which states a string goes through
and who may approve it, the way Herald makes every part of announcing
configurable.

### 1.2 What Reef is

Reef makes translating apps and web apps easy, in any stack:

- **In place.** Reef reads *and writes back* the catalog files you already
  have (Laravel PHP arrays and JSON, i18next/vue-i18n/ICU JSON, gettext PO,
  XLIFF, Android `strings.xml`, iOS `.xcstrings`, ARB), losslessly, keeping
  comments, order and formatting. No migration to a Reef format.
- **Code-aware.** It parses your PHP, TypeScript/Vue and Rust (in Rust, via
  `lunarlight-facts`) to find which keys are used, missing, unused or dynamic,
  and which user-facing strings are hard-coded. That usage is also *context*
  for whoever translates.
- **Any engine.** LLMs with your own key (Anthropic, OpenAI, Mistral, any
  OpenAI-compatible endpoint including local Ollama), DeepL, Google, Azure,
  LibreTranslate offline, or humans only. Mixed per locale.
- **Context in levels.** 0 none · 1 glossary + translation memory · 2 + code
  usage · **3 + screenshots** of the string in your running app. Set per
  project, locale and engine, with a budget per run. The default is 2.
- **Correct before it ships.** A gate for structure (missing/unused keys,
  placeholder and markup parity, ICU/MessageFormat 2 validity), plurals and
  locale rules (the CLDR categories each locale needs), glossary and style
  (terms, do-not-translate, formality, length budgets) and hard-coded strings.
- **Configurable workflow.** States per string, transitions and who may make
  them are yours to define. The default preset is
  `missing → machine → reviewed → approved`, and the gate decides per locale
  and environment which states may ship.
- **Truth where you want it.** Files in git, a database, or both with sync.
- **Herald's layers.** The same tool runs as a CLI/Action, serverless
  (Workers) or as a container, and `reef doctor` names what the current layer
  cannot serve.
- **An editor for non-developers**, local (`reef edit`) or deployed. Sign-in
  is configurable: magic link, invite link per locale, GitHub/GitLab/Forgejo,
  OIDC.
- **Extras**: typed key accessors (TS, PHP, Rust), app-store listing
  metadata, content files (Markdown/MDX, email templates), and an MCP server
  for coding agents.

### 1.3 Who it is for

NightWorks first: Beatrax (Laravel modules × 26 locales, plus its mobile app
and store metadata), Happklaar and OpinionsBox (Laravel + Vue + Capacitor),
Euclid's client sites. Then any team with an app in more than one language
that does not want a translation SaaS.

### 1.4 Non-goals

- **No runtime i18n library.** Your app keeps Laravel's `__()`, vue-i18n,
  i18next, Fluent or whatever it uses. Reef works on the files and the code
  around them; at most it generates typed accessors.
- Not a CAT tool for professional agencies (no vendor management, procurement
  or invoicing).
- Not a hosted service run by us.

---

## 2. Concepts

| Term | Meaning |
|---|---|
| **Project** | One app: its source locale, target locales, catalogs, code roots. Configured in `reef.toml`. |
| **Catalog** | What one translation file holds for one locale (and namespace/module). A file with several locales, such as an `.xcstrings`, is several catalogs. |
| **Key** | A message id, written as code asks for it. Namespaced where the format has namespaces (Laravel `auth.failed`, i18next `ns:key`). Unique within its catalog, not in the project. |
| **Message** | The text, written as plain text, ICU MessageFormat 1 or MessageFormat 2, with **variants** for the plurals and selects the catalog keeps apart. Those inside an ICU or MF2 text stay in it. |
| **Fingerprint** | A hash of the source message and of what its catalog says about it (a comment or a description). Context from code is not in it, so a refactoring outdates nothing. A translation is *outdated* when the source fingerprint moves. |
| **State** | Where a translation stands in the workflow (configurable). |
| **Usage** | Where a key is used in code: file:line, framework call, component, variables passed. |
| **Context** | What a translator or engine is given, by level (0–3). |
| **Memory (TM)** | Earlier source→target pairs, fuzzy-matched. |
| **Glossary** | Terms per locale: required translation, do-not-translate, forbidden. |
| **Style guide** | Per-locale guidance: formality (u/je, Sie/du), tone, punctuation, length budgets. |
| **Engine** | Something that proposes translations: LLM, MT API, LibreTranslate, or a human queue. |
| **Check** | A rule the gate runs, configured per locale, reporting in the `lunarlight-doctor` format. |

---

## 3. Layers (Herald's model)

| Layer | Runs as | Store | Adds |
|---|---|---|---|
| **CLI / Action** | the binary, locally or in GitHub Actions | git files | scan, check, translate, pseudo-locale, typed keys, import/export, `reef edit` (local editor, no auth), MCP over stdio |
| **Serverless** | Cloudflare Workers (Rust → wasm, as Herald does) | D1 or a Durable Object (+ git via the forge API) | the deployed editor, auth, review workflow, drafts, push webhooks that trigger a check/translate run |
| **Container** | a signed image, Compose/Kubernetes | SQLite on a volume or Postgres | everything above, plus screenshots (Playwright), long translate runs, MCP over HTTP |

Each layer serves everything the one before it does. `reef doctor --layer
<l>` names every feature `reef.toml` asks for that the layer cannot serve,
and the first layer that does. For example, context level 3 is not available
on Workers, because Playwright needs a container.

These are the settings that ask for something not every layer serves, as
`crates/reef-config/src/layers.rs` has them. A test holds this table to that
code, and another fails for a new setting until it is named there or among
those every layer serves.

| Setting | Asks for | First layer |
|---|---|---|
| `truth = "store"` or `"hybrid"` in `[project]` | a store that holds the truth | serverless |
| `auth` in `[editor]` | signing in to the deployed editor | serverless |
| `backend = "d1"` or `"durable-object"` in `[store]` | a store on Cloudflare | serverless |
| `backend = "sqlite"` or `"postgres"` in `[store]` | a SQLite or Postgres store | container |
| `level = 3` in `[context]` or `[context.locale.<tag>]` | screenshots of the running app | container |
| `backend = "workers-kv"` in `[store]` | Workers KV as a store of truth | none: it is refused |

`reef doctor` checks the layer `[project] layer` names, and `--layer` another.
Each gap is a failure at the line of its setting, with the first layer that
serves it and what to set instead. Workers KV is refused on every layer: it
cannot compare and set, so it never holds the truth. `--format` writes the report as `text`,
`json`, `github` (annotations), `markdown` or `sarif`, all by
`lunarlight-doctor`, and the exit code is 1 when anything failed.

---

## 4. Technical design

### 4.1 Workspace

Rust, edition 2024, MSRV 1.98, built on Lunarlight. Crates:

```
reef-model      Project, Catalog, Key, Message, Variant, Fingerprint, State, Usage, Context…
reef-config     reef.toml: parsing, validation, presets, doctor checks
reef-formats    lossless readers/writers, one module per format family
reef-scan       code usage + hard-coded strings, via lunarlight-facts
reef-checks     the gate's rules, configurable per locale
reef-memory     translation memory, glossary, style guides (TMX import/export)
reef-context    context levels, code snippets, screenshots, pseudo-locale
reef-engines    the Engine port and every engine
reef-workflow   configurable states, transitions, roles, ship rules
reef-store      sync between catalogs and lunarlight-store backends
reef-server     HTTP API (axum for CLI/container, workers-rs for Workers)
reef-auth       magic link, invite links, forge OAuth, OIDC; roles per locale
reef-editor     Leptos (CSR → wasm) single-page editor
reef-typed      typed key accessors for TS, PHP, Rust
reef-mcp        MCP server (stdio + HTTP)
reef-cli        the binary
reef-arch       architecture tests
```

A crate names only crates of a lower layer, never one of its own. `reef-arch`
fails the build otherwise, and its table (`crates/reef-arch/src/table.rs`) is
this list as code:

| Layer | Crates |
|---|---|
| binary | `cli` |
| surfaces | `store`, `server`, `auth`, `editor`, `mcp` |
| translate | `engines` |
| work | `scan`, `checks`, `context`, `workflow`, `typed` |
| files | `config`, `formats`, `memory` |
| model | `model` |

`model`, `formats`, `memory`, `checks`, `context`, `workflow`, `engines` and `store` are **core** crates: they
reach no async runtime and build for wasm32, because the Worker runs them. What two
crates of a layer share, such as a port and its types, moves into a lower one,
and `cli` and the Worker put the pieces together.

Lunarlight components used: `cassette`, `clock`, `crypto` (the digests of a
fingerprint and of a kept answer), `doctor`, `egress`, `egress-reqwest` (the
binary's client), `facts`, `files`, `files-std` (the binary's files), `forge`
(the branch and pull request of `reef translate`, and what a store publishes),
`glob` (where catalogs are, and what is scanned), `http`, `lines` (where a
mistake is), `llm`, `locale`, `markdown`, `messageformat`, `redact`, `secret`,
`shown`, `store`, `testkit` and `xml`. Those to come are `merge` (R4.3), `moth`
(R5.1), `webhook` (forge push hooks) and `codegen` (R6.1).

### 4.2 `reef.toml`

```toml
[project]
source = "en"
locales = ["nl", "de", "fr", "pl", "ro", "uk"]   # BCP-47
truth = "files"            # files | store | hybrid   (§4.9)
layer = "actions"          # actions | serverless | container

[[catalog]]
format = "laravel-php"     # laravel-php | laravel-json | i18next | vue-i18n | icu-json
                           # | po | xliff | android | xcstrings | arb | markdown | email
                           # | fastlane | strings | stringsdict (the last two read only)
path = "Modules/*/Resources/lang/{locale}/*.php"

[[catalog]]
format = "laravel-php"
path = "packages/billing/lang/{locale}/*.php"
namespace = "invoices"     # as its service provider registers it

[[catalog]]
format = "vue-i18n"
path = "resources/js/locales/{locale}.json"
syntax = "icu"             # plain | icu | mf2

[[catalog]]
format = "markdown"        # and email: a document is a catalog
path = "docs/**/*.md"      # the source's files
layout = "directory"       # directory: docs/{locale}/… · suffix: x.{locale}.md
front_matter = ["title", "description"]

[scan]
roots = ["Modules", "app", "resources"]
frameworks = ["laravel", "blade", "vue-i18n"]
hardcoded = { enabled = true, ignore = ["**/DevMode/**"] }
ignore = ["**/DevMode/**"]  # beside ignore_presets: vendor, node-modules, build, hidden, tests
dynamic = ["errors.*"]     # keys the code builds, which count as used
  [[scan.call]]            # what else takes a key, beside each framework's own
  framework = "laravel"
  name = "Copy::line"      # `__`, `Lang::get`, `i18n.t`, `t!`, `<Trans i18nKey>`
  key = 1                  # the argument that is the key

[context]
level = 2                  # 0 none · 1 glossary+TM · 2 + code usage · 3 + screenshots
preset = "standard"        # lean | standard | rich: how much one request carries
budget = { tokens = 400_000, per = "run" }
  [context.locale.uk]
  level = 3
  [context.engine.deepl]   # the most this engine is told, and what a request carries
  level = 1
  request = { chars = 2_000 }

[[engine]]
id = "claude"
kind = "llm"
provider = "anthropic"
model = "claude-sonnet-5-5"
secret = "ANTHROPIC_API_KEY"
[[engine]]
id = "deepl"
kind = "deepl"
secret = "DEEPL_KEY"
[[engine]]
id = "local"
kind = "libretranslate"
url = "http://localhost:5000"

[route]                    # which engine per locale; human = queue only
default = "claude"
nl = "human"
de = ["tm-exact", "deepl", "claude", "human"]   # memory, propose, review/repair, people

[workflow]
preset = "standard"        # missing → machine → reviewed → approved
  [workflow.ship]
  production = ["approved"]
  staging = ["machine", "reviewed", "approved"]

[checks]
placeholders = "error"
plurals = "error"
glossary = "error"
length = { default = "warn", max_ratio = 1.4, min_source = 50 }
hardcoded = "warn"

[glossary]
file = ".reef/glossary.toml"

[editor]
auth = ["magic-link", "invite", "github", "oidc"]
```

Everything but `project.source` has a default, so a small project is a few
lines: `source`, `locales` and a `[[catalog]]`. `reef init` detects frameworks
and catalogs and writes them in. It never overwrites a `reef.toml`.

- In a catalog's `path`, `{locale}` is the language as the format spells it,
  `*` any part of a name and `**` any directories. A file in a language the
  project does not have is passed over. Only a String Catalog has no
  `{locale}`. Where the source language is kept elsewhere, as Android's is, the
  catalog names that file as `source`.
- `namespace` is what Laravel puts before `::` in a `laravel-php` catalog's
  keys: the name its service provider gives `loadTranslationsFrom`. Without
  it, a module's is its directory's name in lower case, as nwidart registers
  it, and a package's in `lang/vendor/` is its directory's. `reef init` writes
  the one each provider registers, where the provider's code says it without
  being run (a text, `__DIR__`, Laravel's helpers for paths, `module_path`, a
  property of the provider). It writes a catalog of its own for every module
  whose namespace is not its directory's, or that it had to guess, and names
  the guesses, so that their `namespace` is set by hand.
- A document (`markdown`, `email`) may name its source's files and a
  `layout` in place of `{locale}`: `directory` (the preset) puts each
  language in a directory after the path's fixed directories
  (`docs/**/*.md` → `docs/{locale}/**/*.md`), and `suffix` before the
  extension (`x.md` → `x.{locale}.md`). `front_matter` names the fields of a
  Markdown document's front matter that are translated, `a.b` for a nested
  one; its preset is `title`, `description`, `summary`, `sidebar_label` and
  `linkTitle`.
- In `[scan]`, `ignore_presets` are on unless the list is written, and so is
  `dynamic_presets`, the keys a framework looks up itself (Laravel's
  `validation.*`, `auth.failed`…). `mentions = false` stops a text in code that
  has the shape of a key from counting as a use of it (§4.4).
- `secret` is the name of an environment variable, never the key, and never
  one a CI runner keeps for itself or a GitHub token goes by (every
  `GITHUB_*`, `ACTIONS_*` and `RUNNER_*`, and the `gh` CLI's `GH_*`, such
  as `GH_TOKEN`), so that no engine is sent the repository's token.
- Without a `[route]`, the first engine translates, or people do when there is
  none. A route may start with `tm-exact` and end with `human`; an engine id
  may be neither.
- An `[[engine]]` also takes `timeout` (seconds; 120 for an LLM, else 30).
  An LLM takes `max_tokens` (4096) and `batch`, the most messages in one
  request (8). DeepL and Google take `glossary`: `off`, `sync` (DeepL's
  preset: Reef keeps a glossary there made from `glossary.toml`) or the id
  of one made by hand, which is Google's only way. Google needs `project`
  and takes `location` (`global`); Azure takes `region`. A model id is never
  a default: it is written in `reef.toml`.
- A check is a severity, or a table with a `default` and a severity per
  `locale`: `plurals = { default = "error", locale = { nl = "warn" } }`. The
  checks are `missing`, `unused`, `orphans`, `outdated`, `placeholders`,
  `markup`, `syntax`, `plurals`, `glossary`, `formality`, `length` and
  `hardcoded`.

### 4.3 Formats (lossless)

- Every format is parsed into a **concrete syntax tree** that keeps trivia
  (comments, whitespace, quoting, key order), or by a parser that says where in
  the text each message is, so a write touches only the messages that changed.
  Golden tests prove it: reading and writing an unchanged file gives
  byte-identical output. The golden files in the repository are public. A
  project's own catalogs are held to the same tests where they are, with
  `just corpus <directory>`, and are never copied into Reef.
- A new message is written in the file's own style, and in its order if its
  keys are sorted.
- The keys of a Laravel module start with its namespace (`tax::page.title`), or
  those of two modules would be the same.
- **laravel-php**: parsed by `lunarlight-facts`, which says where each key and
  value is. A key is the file's name and the keys of the nested arrays that lead
  to a text (`auth.failed`), with a module's or a package's namespace before it
  (`tax::page.title`, from `Modules/Tax/Resources/lang/` or
  `lang/vendor/tax/`, or as the catalog's `namespace` says). A value that PHP works out when it runs (a call, a
  constant, texts joined with `.`) and a key written twice are kept as they are
  and named, never read as a message. A new key is written in the file's own
  quotes, indent, `=>` alignment, `[…]` or `array(…)` and trailing comma; a key
  that is taken out takes its lines and its doc comment with it.
- A Laravel text with a `|` has a variant for each part. A part with a count,
  `{0}` or `[2,*]`, is a count; any other is the plural that Laravel's
  `MessageSelector` gives its place in the language (`one`, `other` in Dutch;
  `one`, `few`, `many` in Polish). A part beyond them is one more `other`.
  `:placeholder` stays in the text as it is written.
- **laravel-json**: `lang/nl.json`, whose keys are the source texts, as they
  are, without a namespace. A value that is not a text is kept.
- **i18next** (namespaces, `_one`/`_other` plural
  suffixes), **vue-i18n** (nested and flat, pipe plurals, linked messages),
  **icu-json**. Nested keys are joined with dots, and an array's items are
  named by their place (`steps.0`).
  - An i18next file in a namespace's directory gives its keys that namespace
    (`common:save`). A suffix is a plural form only beside the form for
    `other`. A context suffix stays part of its key (`friend_male`), because
    a file cannot tell it from `clear_all` beside `clear`, and real files are
    full of those.
  - In vue-i18n's own syntax, `a | b` has a form for one and one for any other
    count, and `a | b | c` one for none too, as its default rule chooses.
    More forms need a project's own rule, so such a text is one. With
    `syntax = "icu"` the pipes stay in the text.
- **po**: a key is its `msgid`, after its `msgctxt` and a `\u{4}`. Plural
  forms are named by CLDR category, by matching the file's `Plural-Forms` to
  the language's usual one; a form that matches none is numbered. The code's
  comments (`#.`), or else the translators', are the description, `#:` lines
  the references a scan writes anew, and `fuzzy` the state. Obsolete `#~`
  entries are kept as they are. A file holds its source text as its keys, so
  it is one catalog; in the source language, a message without a `msgstr`
  says its `msgid`.
- **xliff** 1.2 and 2.x: a unit's key is its `resname` (1.2) or `name` (2), or
  else its `id`. A file in another language than the source is two catalogs,
  its sources and its targets. Notes are the description, and the target's
  state (1.2) or the segment's (2) is the state. Inline codes stay in the text
  as they are written. A DTD, every entity but XML's own, and elements
  nested more than 128 deep are refused.
- **android** (`<string>`, `<plurals>`, `<string-array>`,
  `translatable="false"`, escaping), **xcstrings** (String Catalogs, with
  variations by plural and device; legacy **strings** and **stringsdict**
  read-only) and **arb** (with `@key` metadata as context).
  - Android: a `<string>` is a message, `<plurals>` one with a variant per
    category, and a `<string-array>` one with a variant per item, told by
    `index`. Its text is what aapt makes of it: escapes and quotes read, space
    run together, markup such as `<b>` and `<xliff:g>` kept as written. What is
    `translatable="false"`, or stands for another resource (`@string/x`), is
    no message. A changed text keeps its string's style: quoted, CDATA, or
    `&lt;` for `Html.fromHtml`.
  - A String Catalog's variants are told by `plural`, `device` and, for a
    `%#@name@` substitution, `substitution` = `name`; a `.stringsdict` is
    read the same way. Its states map `new` to `missing` and `stale` to
    `outdated`, and its `comment` is the description. A key without a text in
    the source language has no source entry; Xcode shows the key itself.
    `shouldTranslate: false` is no message. A new substitution is refused, as
    Reef does not know its argument's number and format.
- **Content**: a document is a catalog whose messages are its blocks, keyed
  by place; a translation starts as a copy of its source
  (`Format::start`), and its blocks are written in place. What is never
  translated (inline code, a link's address, a tag, a template's
  `{{ name }}`) is a placeholder `{1}`, `{2}`, … in the message and is put
  back from the file. A new text is laid out as the block was (one line, a
  sentence a line, or wrapped at its width, with each line's `>` and
  indentation), read again, and refused if it would not read back as itself
  or would change the blocks around it. A block is not added or taken out
  alone.
  - **markdown/mdx** (`lunarlight-markdown`: `CommonMark` + GFM, MDX for
    `.mdx`).
    Messages are headings, paragraphs and table cells, in lists, quotes,
    footnotes and JSX too, keyed `<section>.<n>` under the heading (`1`, or
    `#id` for `{#id}`/`[#id]`), and the front-matter fields named
    (YAML or TOML, written in the value's own quoting). Code, HTML and JSX
    blocks, imports and exports, definitions, VitePress/Docusaurus container
    lines (`::: tip`, but for their title) and `<<<` includes are kept.
  - **email**: MJML (`lunarlight-xml`), with `title` (`mj-title`),
    `preheader` (`mj-preview`), each block of `mj-text`, `mj-button` and the
    like, and each `mj-image` `alt`; and plain text, with `Subject:` and
    `Preheader:` lines and a message per paragraph. `{{ }}`, `{!! !!}`,
    `{% %}`, `{# #}`, `<% %>`, `*| |*` and Blade's `@directive (…)` are
    placeholders. HTML templates are not read yet.
- **fastlane**: `metadata/<locale>/*.txt` (App Store) and
  `metadata/android/<locale>/{title,short_description,full_description}.txt`
  and `changelogs/<n>.txt` (Play), a message per file, keyed by its name
  (`changelogs.100`); its line ends and byte-order mark are kept, and a web
  address is no message. A store's folder names (`nl-NL`, `pt-BR`,
  `zh-Hans`, `iw-IL`) map to the project's languages, and back. Each field's
  limit (`Format::limit`: name 30, subtitle 30, promotional text 170,
  keywords 100 bytes, description and release notes 4000; title 30, short
  description 80, full description 4000, changelog 500) is for the `length`
  check to hold.
- Formats are plugins behind a `Format` trait; built-in for v0.1. It reads a
  file into catalogs, one for each language in it, and answers the file's text
  with a list of changes made. All are made or none is. What a file holds that
  is no message, such as PHP that is worked out when it runs, it names, for a
  check to report.
- Every reader is fuzzed: damaged real files are read or refused, never end
  the process, and what is read is written back the same.

### 4.4 Scan

- Source code is parsed in Rust through `lunarlight-facts` (php-rs-parser for
  PHP and the PHP in a Blade template, oxc for TS/JS and the scripts and
  template of a Vue component, syn for Rust). It also says where a component's
  `<i18n>` blocks are, whose JSON Reef reads for the keys the component keeps
  itself.
- Recognises key usages per framework, each a preset that `[[scan.call]]` adds
  to: Laravel (`__()`, `trans()`, `trans_choice()`, `Lang::get/choice/has`),
  Blade (`@lang`, `@choice`, and the PHP in a template), vue-i18n (`$t`, `t`,
  `tc`, `te`, `tm`, on `this` or `i18n.global` too, `v-t`, `<i18n-t keypath>`,
  `<i18n path>`), i18next (`t()`, `i18n.t`, `<Trans i18nKey>`, with the
  namespaces and `keyPrefix` of `useTranslation`, `withTranslation` and
  `getFixedT`, `ns:key`, `{ ns }` and `{ context }`), Rust (`t!()` and `tr!()`
  of rust-i18n, Fluent's `fl!()`). A name the code gives a framework's `t` is
  followed: `const { t: label } = useI18n()`.
- Each usage records the file, its bytes, line and column, the call, the
  enclosing component, function or view, the variables passed, a confidence,
  and the key: written out, a **pattern** where the code builds it
  (`'errors.' . $code`, `"errors.{$code}"`, `` `errors.${code}` `` and
  `sprintf('errors.%s', …)` are `errors.*`), or unknown. Patterns can be
  declared so that keys count as used, and each framework declares the keys it
  looks up itself.
- A text elsewhere in the code that has the shape of a key (`'core::days.'`
  in a constant, a key handed to a helper) is a **mention**. It counts as a
  use, and says nothing about a missing key.
- Usages are matched with the keys of the catalogs, namespaces included: a key
  is itself and every key under it (`__('auth')`), a pattern every key it
  matches, a component's `<i18n>` keys its own. What no usage, declaration or
  mention matches is unused; a key that is written out and matches nothing is
  missing (Laravel's text keys, `__('Save changes')`, are told apart).
- Ignore globs, with presets for vendor, node_modules, build output, hidden
  directories and tests. `just scan <directory> [reef.toml]` counts what a
  project uses, read where it is, set up as `reef init` would or by a
  `reef.toml` kept outside it.
- **Hard-coded strings**: text nodes in Blade and Vue templates and JSX, and
  string literals passed to known UI sinks (`->label()`, `title=`,
  `Notification::make()`, …). Heuristics are configurable, with ignore globs and
  an inline `reef-ignore` comment.

### 4.5 Checks (the gate)

Each check is configured per locale as `off | warn | error`: a word, or
`{ default, locale = { <tag> = … } }`. `placeholders`, `markup`, `syntax`,
`plurals` and `glossary` are errors where `reef.toml` does not say, the rest
warnings. Results are in the `lunarlight-doctor` format, with GitHub
annotations in the Action. `reef-checks` holds each text to its source, and
`reef translate` holds an engine's proposal to the same code: placeholders,
markup, syntax and plurals, and a length limit a place sets.

- **Structure**: missing translations, unused keys (no usage in code), orphan
  keys (in a target but not the source), outdated translations (source
  fingerprint moved), placeholder parity (`:name`, `{name}`, `%s`, `{{name}}`),
  markup parity (HTML tags, Markdown links), and message syntax validity
  (ICU MF1, MF2) via `lunarlight-messageformat`.
- **Plurals and locale rules**: every CLDR plural category the target locale
  needs is present (Polish one/few/many/other; Arabic all six), no categories
  it doesn't use, and number/date arguments that are valid for the locale.
- **Glossary and style**: required term translations, do-not-translate
  terms left intact, forbidden terms, formality markers per the style guide,
  and length budgets (absolute, or as a ratio to the source).
- **Hard-coded strings**: from scan.

What each check reads and says:

- `missing`, `orphans` and `outdated` are one finding per catalog and
  language, naming its keys. A key is outdated where its sidecar's state is
  the workflow's `source_changed`, as `reef translate --outdated` reads it.
  `missing` also names a text that is absent or empty; such a text fails an
  engine's proposal whatever `missing` is set to.
- A second text for a condition, or a text for a condition the language does
  not ask for, fails `plurals` where the condition is a plural or ordinal
  category and `syntax` where it is not, and never `missing`: which text the
  app shows is not known. Every text is held to the source text of its
  condition, such a one too.
- A catalog may split its counts its own way (Polish `{1}`, `[2,4]`, `[5,*]`
  for English `{1}`, `[2,*]`): its own counts are then taken, not the
  source's. Their coverage of the categories is not checked yet.
- `unused` holds the keys of the source language to the code that
  `frameworks` of `[scan]` reads. Without a framework it is skipped, and says
  why.
- A source text is held to its own syntax. Placeholders are read as the
  catalog's format writes them, so `:Name` is Laravel's `:name`. A plural is
  held to the categories the format's library chooses between, where it
  counts its own: Laravel gives Polish three places, `one`, `few` and `many`,
  where CLDR names four.
- `markup` compares tags. Markdown links wait for a reader of a message's
  links in `lunarlight-markdown`.
- `glossary`: a term's `use` is in the text, a `keep` term is there as it is,
  and no `forbid` word is.
- `formality` uses the words of the language's style guide. A language
  without a guide is not held to any.
- `length`: a text is no longer than its place's limit (an app store's
  field), in the unit the place counts, and no more than `max_ratio` times as
  long as its source (the style guide's, or `[checks]`'s), where the source
  has `min_source` characters or more (preset 50: text under fifty
  characters often grows by more than half, and says no more). Characters
  are Rust's `char`s until `lunarlight` counts what a reader sees as one.
- `hardcoded` is skipped, and says so, until R2.2 finds text written in code.
- A catalog that cannot be read fails the gate, whatever `[checks]` says:
  what the gate cannot read, it cannot say passes. A sidecar that cannot be
  read fails it too, and its catalog is held to every check but `outdated`.
  A key two branches moved apart in a sidecar is a warning.

### 4.6 Memory, glossary, style

- Stored in the repo by default, so they work in every layer:
  `.reef/memory/<src>-<tgt>.jsonl` (append-only, deduplicated on write),
  `.reef/glossary.toml`, `.reef/style/<locale>.md`. In the store-backed
  layers the same data lives in the store and is exported to these files on
  sync. `reef-memory` reads and writes no file itself: it is handed the text
  and a clock, and answers the lines to add, so the Worker runs it too.
- A memory line is one unit, with its fields always in this order:
  `source`, `target`, `syntax` (unless plain), `key`, `note`, `origin`
  (`human`, `human:<id>`, `engine:<id>`, `import:<tool>`), `state` and `at`
  (RFC 3339, to the second). A message with variants is an object of its texts
  by their conditions (`one`, `ordinal:few`, `=0`, `2..*`, `is:device=mac`,
  joined by `&`), in the catalog's order. A later line replaces an earlier one
  for the same source and key, or the same source and translation where there
  is no key; of two, the later `at` wins. So two branches that each added lines
  merge line by line (`merge=union`), and `compacted` writes one line per unit
  in the order of their sources.
- Fuzzy matching on normalised text (n-gram index plus Levenshtein ratio),
  with placeholders abstracted so `Hello :name` matches `Hello :user`. A text
  is read as text and slots: the placeholders of every catalog format (`:name`,
  `{name}`, `{{name}}`, printf, `@:key`), tags and numbers in a plain text, and
  the variable names, markup, tags and numbers of an ICU or MF2 text, read by
  `lunarlight-messageformat`. The score is the Levenshtein ratio of the
  skeletons, less a point for each kind of slot written otherwise and for case
  or spacing, so only the same text scores 100 and its `Display` says why. A
  suggestion is the remembered translation with the query's slots put back,
  and notes a placeholder it lacks or kept, and plural categories the target
  language needs and it has not. Variants are compared by their conditions.
  The preset: the three best of 70% or more.
- Glossary: `case` (the preset, `insensitive`) and `[[term]]` with `source`,
  `case`, `keep` (do not translate), `note` and `locale.<tag>`, either the
  translation to use or `{ use, forbid, note }`.
- Style guide: free text after optional TOML between lines of `+++`:
  `formality` (`any`, the preset, `formal` or `informal`), `tone`,
  `max_ratio`, `[markers]` (the words of each formality, preset for cs, de,
  es, fr, it, nl, pl, pt, ro, ru and uk) and `[[rule]]` with `avoid`, `prefer`
  and `note`.
- TMX 1.4b import/export, lossless for a memory through Reef's own `x-reef-*`
  properties (a message with variants is a `<tu>` per variant), and read from
  OmegaT, memoQ, Okapi and Trados (UTF-16) files with what they carry. A unit
  with a character XML cannot hold is left out of an export, and named;
  XLIFF/PO round-trips for human translators who work in their own tools.

### 4.7 Context levels

| Level | Adds | Cost |
|---|---|---|
| 0 | the message alone: its texts, each placeholder and tag to keep (with what an ICU or MF2 argument takes), and the plural categories the target language needs | — |
| 1 | key, catalog file, description, length limit, what its plurals and selects choose by, glossary terms, style guide, top-3 TM matches | small |
| 2 | code usage: snippet around each usage, component name, variable names; the messages beside it, first those the same files use, then those near it in its catalog, with their translations | medium |
| 3 | a screenshot of the string in the running app, highlighted | needs the container layer |

- `reef-context` reads no file. It is handed the catalogs, the memory, the
  glossary and the style guide, and the code through a `Code` port that a
  scan result and the files it names fill. Level 3 comes through a `Screens`
  port that the capture fills.
- **Per engine and locale**: the level is the locale's (`[context] level`,
  `[context.locale.<tag>] level`), and no more than an engine's
  `[context.engine.<id>] level`. A preset (`lean`, `standard`, `rich`) sets
  what one request carries; `request`, `suggestions`, `usages`, `lines` and
  `neighbours` set each part of it, in `[context]` or for one engine. An
  engine's own value comes first, then its preset, then `[context]`'s value
  and preset.

  | Preset | LLM request | MT request | TM | Usages | Lines each side | Neighbours |
  |---|---|---|---|---|---|---|
  | `lean` | 1 500 tokens | 1 000 chars | 1 | 1 | 2 | 2 |
  | `standard` | 4 000 tokens | 2 000 chars | 3 | 3 | 3 | 6 |
  | `rich` | 12 000 tokens | 5 000 chars | 5 | 5 | 6 | 12 |

- **Budget**: a payload is weighed as it is sent (an LLM's as the longer of
  its text and JSON renderings, an MT API's as its texts and context), with
  tokens estimated as one per four bytes of ASCII and one per other
  character. While it is over, the piece of lowest value goes first, one at a
  time: neighbours (farthest first), code snippets (the usage stays), the
  style guide's free text, TM matches (lowest score first), style rules,
  usages, the tone, the file. The message, its placeholders and forms, the
  key, the description, the length, the glossary and the formality are never
  dropped; a payload over the budget with those alone says so. The same input
  gives the same bytes, and the payload's hash is the context hash the engine
  cache keys on.

- **Screenshots** (level 3, container): Reef generates a **pseudo-locale**
  where every message is wrapped in invisible zero-width markers that encode
  its key. A configured Playwright flow (`[screenshots] base_url`, routes,
  optional login script) visits the app in that locale. Reef finds each marked
  string's bounding box in the DOM, captures a cropped, highlighted screenshot
  per key, and stores it in `.reef/screens/` (content-addressed, git-LFS
  optional) or in the store.
- The **pseudo-locale** is also a feature on its own (`reef pseudo`):
  accented and expanded text (+40%) for layout testing.
- Context is assembled per engine, as engine-neutral structured data that is
  rendered as text or JSON for an LLM. LLMs get text plus, at level 3, images.
  MT engines get only what their API takes: DeepL the key, description and
  neighbours as `context`, the glossary and the formality; Google the
  glossary; Azure and LibreTranslate the text alone.
- Everything sent to an outside engine passes `lunarlight-redact` first. Every
  text of a payload is a `Clean`, which only the redactor makes while the
  payload is assembled, and a payload cannot be built outside `reef-context`.
  A file is redacted whole before a snippet is cut from it, once per
  assembly, so a key that begins before the snippet or ends after it is
  found; the lines it took up are left empty, so the others keep their numbers.
  What was removed is reported by rule, without values, and whether the
  message itself lost something, so the caller can hand it to a person.

### 4.8 Engines

- **The port** (`reef-engines`, a core crate): `Engine::propose(&[Ask]) -> impl
  Future<Output = Proposed> + Send`: a `Result<Proposal, EngineError>` for each
  ask, and the tokens the call cost, whatever came of it. An `Ask` is a
  `reef-context` payload, which only the redactor can fill, and the earlier
  attempt to review, if any, whose texts and problems pass the redactor too: it
  may come from the cache, a file anyone can write in. A `Proposal` is plain
  text per condition (`one`, `=0`, `ordinal:other&device=mac`, or empty for a
  message without variants), an optional confidence and note, and the engine
  id. Engines are built from `reef.toml` with their keys read through
  `lunarlight-secret`, and only ever with an `Egress` client: the standard
  policy for `timeout`, which may also reach the internal network only for an
  engine at a `url` of `reef.toml` (Ollama, LibreTranslate). A `url` with a
  login in it is refused, and not shown. `reef doctor` names each engine
  without its key, and the variable to set.
- **Validation**: a proposal becomes a translation only through the checks.
  It must give a text for each condition the target needs: the source's,
  with plural and ordinal categories swapped for the target language's
  CLDR categories. Each text is checked against its source text:
  - In plain text, tags must be kept as a multiset. Placeholders are read as
    the catalog's format writes them, by `lunarlight-messageformat`, and
    compared by what they refer to: `$t(terms)` in i18next and `%#@files@` in
    a `.stringsdict` must be there, Laravel's `:Name` is `:name`, `%2$d %1$s`
    takes what `%s %d` takes, and one that does not read, such as `{name` in
    vue-i18n, blocks. An Android or Apple string is held to this only where
    its source has a placeholder: without one it is not formatted, and `50 %
    de` is text.
  - What the format does not write is scanned for as well, since a project
    may have set its library to other delimiters, and it is all there is for
    PO, XLIFF and documents, which hold the messages of any program. A
    placeholder with a name or a number (`:name`, `{0}`, `%1$s`) must be
    there, and may be moved and repeated. A `printf` conversion without one
    (`%s`) takes its value by its place, so these must be there as often and
    in the same order.
  - An empty text or a redaction marker blocks.
  - In ICU or MF2, the text must parse, every plural select must have the
    categories its language has, and arguments and markup must match the
    source through `lunarlight-messageformat`.
  - The length limit applies too.
  Each problem has the severity `[checks]` gives it for that locale, so what
  is `off` does not block and what is `warn` goes with the translation.
- **LLM** (anthropic Messages, openai Responses, mistral and
  openai-compatible Chat Completions, incl. Ollama), written and read by
  `lunarlight-llm`:
  - Messages are batched by `batch` and by the request budget. The prompt is
    `reef-context`'s text rendering per message and the conditions to answer.
  - The answer is constrained by a strict JSON schema in each API's own form:
    `output_config.format`, `text.format`, or `response_format`, and checked
    against it again when it is read.
  - A refusal, a cut-off answer, an error status and an unreadable answer are
    errors. An error quotes what the service said without anything that looks
    like a credential, and without the key that was sent.
  - A proposal that fails the checks is asked for once more, with the
    problems listed. After that it is a check failure (`Outcome::Failed`),
    never written.
- **MT APIs** never see a placeholder, tag or MF syntax as text:
  - What must be kept is cut out and sent as an element the API leaves
    alone, numbered: `<x id="0">` with `tag_handling=xml` and
    `ignore_tags=x` for DeepL, and
    `<span translate="no" class="notranslate" id="0">` as HTML for Google,
    Azure and LibreTranslate. A message with a character markup cannot hold,
    such as a control character, is not sent.
  - The elements are put back by number on return, and validated. An
    element that does not come back is a missing placeholder, which the
    checks find; nothing is guessed. An MT API never makes up a plural
    category the source lacks.
  - DeepL also gets context, formality (`prefer_more`/`prefer_less`) and a
    glossary. In `sync`, Reef makes one per language pair for the terms of
    all the messages asked for together, named after a hash of its entries,
    and uses the one of that name where DeepL has it. One that is no longer
    used stays there. DeepL is reached at `api-free` for a `:fx` key.
  - Google v3 gets a named glossary.
- **Human** sends nothing: it records the payload and the last proposal with
  its problems, for the editor's queue (R5).
- **Chains** (`[route]`), for a whole batch at once, one round per engine:
  - `tm-exact`, written first, answers from the memory where it has exactly
    this source with nothing to note and its translation passes the checks.
  - The first engine proposes. An LLM after it reviews and repairs the
    previous proposal against the checks. An MT API after a passing proposal
    is skipped, and proposes afresh otherwise.
  - An engine that errs, declines, leaves a message out, has no key or is
    over a request's budget is passed over, and `Done::errors` says why.
  - A message the redactor took something out of is sent to no engine, and
    can only go to `human`.
  - `human`, written last, queues the message.
- **Cache**: the key is a hash of the payload's hash (message, context and the
  plan that made it), the engine id, its version (API, model and the settings
  that change an answer, a digest of the instructions and the schema) and the
  draft it reviewed, so nothing is paid for twice. Messages of one run that
  would be asked the same are asked once. A cached proposal is checked again as
  it is taken. The store is a small `Cache` port: in memory, or JSONL lines
  (`.reef/cache/engines.jsonl`) that are only added to. The run's token budget
  (`[context] budget`) is reserved before each round at an estimate (the
  payload, the draft and an answer about as long as the message) and settled to
  what the service counted, of a refused or cut-off answer too. Because it is
  an estimate, the last round may go over. A job that cannot be afforded is
  `Stopped`, and the run ends cleanly.
- Tests replay `lunarlight-cassette` exchanges per engine, written from each
  API's documented shapes, and assert that no planted credential is in any
  request body.

### 4.9 Truth and sync

`truth` is set per project:

- **files**: the catalog files in git are the truth. The serverless and
  container layers hold drafts, reviews and the queue in the store, and turn
  accepted changes into commits, or into a PR per locale/batch (configurable),
  through the forge API.
- **store**: the database is the truth. Files are exported on `reef publish`
  or on a schedule, into a PR or a direct commit.
- **hybrid**: both are written. Sync is a per-key three-way merge, by
  `lunarlight-merge`, of the base, the file's value and the store's value. A
  message merges whole, plural forms and all, and is compared by its
  fingerprint. The store keeps the base itself and not only its fingerprint,
  so a conflict shows all three sides. A real conflict goes to the editor's
  conflict queue and is never overwritten silently.

On Workers the store is D1, or a Durable Object where it must be strongly
consistent. Workers KV cannot compare and set, so it never holds the truth:
`reef doctor` refuses it.

`[store] backend` is the layer's own unless it is set: none on `actions`, D1
on `serverless`, SQLite on `container`. A sheet's record of where its
translations stand is its sidecar's text, one record for each sheet, so a
write is one conditional write; a store that holds only small values, as a
Durable Object does, keeps it in pieces (`lunarlight_store::Pieced`).
`reef publish` reads each file on the branch, commits only those whose bytes
change, each at the revision it was read at, and, for a pull request, makes
`[publish] branch` from the base and opens one from it. A branch that is there
already is committed onto; keeping one pull request per branch up to date
waits for `lunarlight-forge`.

```toml
[store]
backend = "d1"             # files | sqlite | postgres | d1 | durable-object

[publish]
into = "pull"              # pull | commit
branch = "reef/translations"
base = "main"              # the repository's default branch unless set
title = "Update the translations"
```

Where each translation stands (its state, the fingerprint of the source it
translates, who moved it and when) is recorded in the store, or, in `files`
mode, in a **state sidecar** per catalog and locale:
`.reef/state/<locale>/<catalog path>.jsonl` (`[state] dir`), so that a
`CODEOWNERS` line can give a locale's records to its reviewers.

- A sidecar holds a line per key, a JSON object of `key`, `state`,
  `fingerprint`, `by` (`person:<id>`, `engine:<id>` or `reef`) and `at`,
  with a blank line between two, in key order. A write rewrites only the
  lines that changed, and a sidecar read and written unchanged is the same
  bytes. Nothing else is in it: a person is the id the editor's sign-in knows
  them by.
- Git merges two branches that moved different keys, because a blank line
  keeps their lines apart. With `.reef/state/** merge=union` in
  `.gitattributes`, which `reef init` suggests and never writes, a key both
  branches moved is kept twice, and Reef shows it as a conflict. Without it,
  git's markers stop Reef until the merge is resolved.
- Reconciling a catalog puts the record, the catalog and its source's
  fingerprints together. A translation without a record is recorded as its
  file says, where the file is believed, or else as `[workflow] untracked`.
  One whose source changed moves to `source_changed`. One recorded before its
  source was there takes the source's fingerprint once it is. The record of a
  key the catalog no longer has is pruned, and that is reported.
- PO and XLIFF write states of their own, mapped both ways by a table per
  format, which a catalog may replace (`states`). The record keeps the finer
  workflow state while the file says what that state is written as: PO says
  `reviewed` and `approved` both as not fuzzy. Where the file says something
  else, `[state.authority]` decides per format: `file` (the record follows the
  file, and says so; a move that may be older than a new source nobody was told
  of is then outdated), `sidecar` (the file is put right when the message is
  next written) or `both` (a conflict, for the queue). `both` is the preset
  for PO and XLIFF; a format that writes no state is held by the sidecar.
  `reef doctor` warns where `file` records a move made in the file as a
  coarser state, and where a file is read as a state its workflow lacks.
- The record is reached through a port, so that the store keeps the same
  data. A write names what it saw for each key, every record of one kept twice,
  and is refused whole when someone moved one since. A sidecar Reef cannot read
  is named with its line and left as it is, and no path climbs out of the
  project.

```toml
[state]
dir = ".reef/state"
  [state.authority]
  po = "file"              # file | sidecar | both
```

### 4.10 Workflow

- Configurable states, transitions and roles. Example:
  `[[workflow.state]] id = "reviewed"`,
  `[[workflow.transition]] from = "machine" to = "reviewed" role = "reviewer"`.
- Presets: `simple` (missing → done), `standard` (missing → machine →
  reviewed → approved), `strict` (adds a second review, `reviewed-twice`, and
  its two later steps are each made by someone other than who made the one
  before). A project's states and transitions add to the preset it names, and
  a transition replaces the preset's between the same two states. A project
  that names states and no preset has only its own.
- `missing` and `outdated` are in every workflow. A transition without a `role`
  is open to anyone, and to an engine. `someone_else = true` on a transition
  asks for a second pair of eyes.
- Roles: `translator`, `reviewer` (includes translator) and `admin` (includes
  reviewer) are in every project; `[[workflow.role]] id = "legal" includes =
  ["reviewer"]` adds one. Who holds which role in which locale is `reef-auth`'s.
- An engine's translation lands in `machine` (the preset's: `done` for
  `simple`, `machine` otherwise), only through a transition from `missing`
  without a role, and is never moved further by the engine.
- A source change moves every translation of that key to `source_changed`
  (`outdated` unless set), which keeps its old text as a suggestion.
- A translation found in its catalog without a record, written before Reef
  kept records or by hand, is recorded in `untracked` (`machine` unless set,
  or the last state of a workflow without one): nobody is known to have
  looked at it. A project that trusts what it had sets `untracked =
  "approved"`.
- `[workflow.locale.<tag>]` takes the same settings but roles: without a
  `preset` it adds to the project's workflow, with one it starts from that
  preset.
- `reef.toml` is refused, with the line and the fix, for a workflow a
  translation can get stuck in: a state nothing leads to, a transition from a
  state to itself, nothing leading on from `missing` or from `source_changed`,
  a `machine` no open transition leads to, and a role that is not there or
  lets no one make any transition.
- Ship rules per environment (`[workflow.ship]`). The gate fails a build
  that would ship a state the environment does not allow, or a state its
  workflow does not have. An environment the rules do not name ships every
  state.

### 4.11 Server, editor, auth

- **reef-server**: one HTTP API with handlers written against ports, served
  by axum (CLI `reef edit`/`reef serve`, container) and by workers-rs (Workers).
  Lunarlight has the split Herald made by hand: `lunarlight-moth` and its
  `tokio` and `workers` adapters.
- **reef-editor**: Leptos, compiled client-side to wasm, embedded in the
  binary and the Worker. Views: a queue per locale and state; a string view
  with source, variants (a plural editor by CLDR category), live checks,
  engine suggestions, TM matches, glossary hits, code usage and the
  screenshot; comments; history; a conflict queue; and bulk actions (approve,
  re-translate, mark outdated).
- **reef-auth** (configurable list):
  - magic link by email, with SMTP or an HTTP mail API configured;
  - invite link scoped to project + locales + role + expiry, signed and
    revocable;
  - GitHub, GitLab and Forgejo OAuth;
  - OIDC.

  Roles per locale: translator, reviewer, admin. `reef edit` on localhost
  has no auth.

### 4.12 Extras

- **Typed keys** (`reef typed --lang ts|php|rust`): accessors generated from
  the source catalogs, with parameters typed from MessageFormat arguments, so
  a missing key or a wrong argument fails the build. TS: a `.d.ts` that
  augments vue-i18n/i18next types. PHP: a generated class of constants plus a
  PHPStan extension stub. Rust: a module of functions.
- **App-store metadata**: the fastlane format, with store length budgets as
  checks.
- **Content files**: Markdown/MDX and email templates, segmented, through
  the same TM, engines and workflow.
- **MCP** (`reef mcp`, stdio, and HTTP on the container layer): tools to
  search keys, show usage and context, add a key with source text, translate,
  run checks, and explain a failure. Coding agents add strings properly instead
  of hard-coding them.

### 4.13 CLI

`reef init`, `reef doctor [--layer]`, `reef scan`, `reef check`,
`reef translate [--locale] [--engine] [--level]`, `reef status`,
`reef pseudo`, `reef screenshots`, `reef edit`, `reef serve`, `reef sync`,
`reef publish`, `reef export|import --format xliff|po|tmx`, `reef typed`,
`reef mcp`. Plus a GitHub Action (composite, like Herald's) running `check`
and, optionally, `translate` into a PR.

`reef translate` asks each message that has no translation (and, with
`--outdated`, each whose source changed since) of its route, validates
what comes back, and writes what passed: into its catalog, touching no other
message, with its state in the sidecar and the pair in the memory. A
proposal that fails a check is reported and never written; one for people
waits for them. `reef_engines::project` does the work, on the files port, so
the Worker can run it too. Options, with their presets:

- `--config <file>`: `reef.toml`, from the project's root.
- `--locale de,nl` (repeatable): every language of `locales`.
- `--engine <id>`: the route of `[route]`. `tm-exact` and `human` name the
  memory and people.
- `--level 0-3`: the level of `[context]`. Level 2 or more scans the code.
- `--outdated`: off; only missing translations are asked for.
- `--dry-run`: off; says what would be asked, and asks and writes nothing.
- `--into files|branch|pull`: `files`, in place. `branch` and `pull` commit
  through `lunarlight-forge` to a new branch (`--branch`, preset
  `reef/translate-<12 of GITHUB_SHA>`) made at the checked-out commit, and
  `pull` opens a pull request into `--base` (preset `GITHUB_REF_NAME`). Each
  file is compared with what the branch holds first, and the request's text
  passes the redactor. `--pull-request`, as the Action writes it, is
  `--into pull`.
- An engine's key is never a forge's or a runner's token: its variable is
  not one `reef_config::is_reserved` names, and its value is none of
  `GITHUB_TOKEN`, `GH_TOKEN`, `GH_ENTERPRISE_TOKEN`,
  `GITHUB_ENTERPRISE_TOKEN`, `ACTIONS_ID_TOKEN_REQUEST_TOKEN`,
  `ACTIONS_RUNTIME_TOKEN` or the token a branch is made with, each of which
  is also redacted. Engines see only the variables they name.
- A file changed since it was read is left as it is, and named.

The report is `lunarlight-doctor`'s: lines, and annotations in the Action.
The exit code is 1 where a translation failed or was not kept.

`reef check [--config <file>] [--locale de,nl] [--format
text|json|github|markdown|sarif]` reads the catalogs, their sidecars, the
glossary, the style guides and, for `unused`, the code, and asks nothing of
any service. Its report goes to the standard output in the format asked for
(`text` the preset), each of which escapes what it quotes from a catalog for
its reader: `github` writes `%`, CR and LF as `%25`, `%0D` and `%0A`, so no
key or text starts a workflow command. The exit code is 1 where a check set
to `error` failed, 0 otherwise, and 2, with why on the standard error, where
the check could not start. The Action runs it with `--format=github` and its
`locales` input.

---

## 5. Quality bar

Lunarlight's rules apply: no `unsafe`, no `unwrap` in `src`, no `#[allow]`,
architecture tests, nextest, deny, typos. In addition:

- **Lossless round-trip** golden corpus per format, from real files:
  Laravel, Android/iOS samples, PO/XLIFF from open projects with compatible
  licences. A private project's catalogs are run with `just corpus
  <directory>`, from where they are.
- Fuzz every format reader and the Blade/Vue template scanners.
- Property tests for the three-way merge: `lunarlight-merge` holds the laws
  for any value (merge(a, a, a) = a; it never loses a non-conflicting
  change), and Reef those of a catalog (a catalog merged with itself is the
  same bytes; a change to one key, in the file or in the store, survives a
  sync).
- Engine tests replay recorded cassettes; no live API in CI.
- The editor is tested end to end with Playwright against `reef edit`.

## 6. What goes into Lunarlight

Four components, proposed in `LUNARLIGHT-ADDITIONS.md` next to this file. All
four have landed:

| Component | Why there and not in Reef |
|---|---|
| `lunarlight-store` | Herald already has store ports and a dozen backends (SQLite, Postgres, D1, KV, DynamoDB, git-branch…) with conformance suites. Reef needs the same, and so might others. |
| `lunarlight-messageformat` | ICU MF1 + MessageFormat 2 parse/validate/format with CLDR plural rules. Beatrax and Euclid can use it at runtime through the PHP extension and wasm, not only Reef. |
| `lunarlight-locale` | BCP-47 parsing, negotiation, fallback chains, `Accept-Language`. Useful in every web app. |
| `lunarlight-facts` | Source-code facts from Mago, oxc and syn. Kepler v0.2 needs it to describe APIs, Reef needs it to scan keys; parse once, share. |

## 7. Decisions (from the planning session)

- Its own project, private for now; shared engines go to Lunarlight.
- Every source of truth is possible (files, store, hybrid), with Herald-style
  configurability and layers.
- Every engine kind, mixed per locale, chainable.
- Context in configurable levels 0–3, default 2, with budgets.
- Configurable workflow states, with presets.
- Editor both local and deployed; auth configurable (magic link, invite,
  forge OAuth, OIDC).
- First formats: Laravel PHP + JSON, JS JSON (i18next/vue-i18n/ICU), PO +
  XLIFF, mobile (Android, xcstrings, ARB).
- All four check families. Extras: typed keys, store metadata, content
  files, MCP.
- Stores: git files, SQLite, Postgres, D1 or a Durable Object.
- Editor UI in Leptos.
