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
| **Serverless** | Cloudflare Workers (Rust → wasm, as Herald does) | D1 / KV (+ git via the forge API) | the deployed editor, auth, review workflow, drafts, push webhooks that trigger a check/translate run |
| **Container** | a signed image, Compose/Kubernetes | SQLite on a volume or Postgres | everything above, plus screenshots (Playwright), long translate runs, MCP over HTTP |

Each layer serves everything the one before it does. `reef doctor --layer
<l>` names every feature `reef.toml` asks for that the layer cannot serve,
and the first layer that does. For example, context level 3 is not available
on Workers, because Playwright needs a container.

---

## 4. Technical design

### 4.1 Workspace

Rust, edition 2024, MSRV 1.95, built on Lunarlight. Crates:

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
| work | `scan`, `checks`, `engines`, `context`, `workflow`, `typed` |
| files | `config`, `formats`, `memory` |
| model | `model` |

`model`, `formats`, `checks` and `workflow` are **core** crates: they reach no
async runtime and build for wasm32, because the Worker runs them. What two
crates of a layer share, such as a port and its types, moves into a lower one,
and `cli` and the Worker put the pieces together.

Lunarlight components used: `secret`, `clock`, `rand`, `http`, `problem`,
`redact`, `egress`, `testkit`, `cassette`, `doctor`, `webhook` (forge push
hooks), plus four new ones Reef needs (§6): `store`, `messageformat`,
`locale`, `facts`.

### 4.2 `reef.toml`

```toml
[project]
source = "en"
locales = ["nl", "de", "fr", "pl", "ro", "uk"]   # BCP-47
truth = "files"            # files | store | hybrid   (§4.9)
layer = "actions"          # actions | serverless | container

[[catalog]]
format = "laravel-php"     # laravel-php | laravel-json | i18next | vue-i18n | icu-json
                           # | po | xliff | android | xcstrings | arb | markdown | fastlane
path = "Modules/*/Resources/lang/{locale}/*.php"

[[catalog]]
format = "laravel-php"
path = "packages/billing/lang/{locale}/*.php"
namespace = "invoices"     # as its service provider registers it

[[catalog]]
format = "vue-i18n"
path = "resources/js/locales/{locale}.json"
syntax = "icu"             # plain | icu | mf2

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
budget = { tokens = 400_000, per = "run" }
  [context.locale.uk]
  level = 3

[[engine]]
id = "claude"
kind = "llm"
provider = "anthropic"
model = "…"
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
de = ["deepl", "claude"]   # first proposes, second reviews/repairs

[workflow]
preset = "standard"        # missing → machine → reviewed → approved
  [workflow.ship]
  production = ["approved"]
  staging = ["machine", "reviewed", "approved"]

[checks]
placeholders = "error"
plurals = "error"
glossary = "error"
length = { default = "warn", max_ratio = 1.4 }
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
- In `[scan]`, `ignore_presets` are on unless the list is written, and so is
  `dynamic_presets`, the keys a framework looks up itself (Laravel's
  `validation.*`, `auth.failed`…). `mentions = false` stops a text in code that
  has the shape of a key from counting as a use of it (§4.4).
- `secret` is the name of an environment variable, never the key.
- Without a `[route]`, the first engine translates, or people do when there is
  none.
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
  suffixes, context suffixes), **vue-i18n** (nested and flat, pipe plurals,
  linked messages), **icu-json**.
- **po** (msgctxt, plural forms, translator comments, `#:` references updated
  from scan) and **xliff** 1.2 and 2.x (notes, states mapped to the workflow).
- **android** (`<string>`, `<plurals>`, `<string-array>`,
  `translatable="false"`, escaping), **xcstrings** (String Catalogs, with
  variations by plural and device; legacy `.strings`/`.stringsdict` read-only)
  and **arb** (with `@key` metadata as context).
- **Content**: **markdown/mdx** segmented by block, with front-matter fields
  you choose; **email templates** as Blade/MJML text segments.
- **fastlane**: `metadata/<locale>/*.txt` for App Store and Play listings,
  with per-field length budgets (title 30, subtitle 30, keywords 100, …) as
  checks.
- Formats are plugins behind a `Format` trait; built-in for v0.1. It reads a
  file into catalogs, one for each language in it, and answers the file's text
  with a list of changes made. All are made or none is. What a file holds that
  is no message, such as PHP that is worked out when it runs, it names, for a
  check to report.

### 4.4 Scan

- Source code is parsed in Rust through `lunarlight-facts` (php-rs-parser for
  PHP, oxc for TS/JS and the scripts and template of a Vue component, syn for
  Rust). A Blade template is Reef's own: it finds where the PHP is (`{{ }}`,
  `{!! !!}`, `@directive(…)`, `@php`, `<?php`, `:attr` on `<x-…>`) and has
  `lunarlight-facts` read each place as the PHP Blade compiles it to. So does
  the `<i18n>` block of a Vue component, whose JSON is read for the keys the
  component keeps itself.
- Recognises key usages per framework, each a preset that `[[scan.call]]` adds
  to: Laravel (`__()`, `trans()`, `trans_choice()`, `Lang::get/choice/has`),
  Blade (`@lang`, `@choice`, and the PHP in a template), vue-i18n (`$t`, `t`,
  `tc`, `te`, `tm`, on `this` or `i18n.global` too, `v-t`, `<i18n-t keypath>`,
  `<i18n path>`), i18next (`t()`, `i18n.t`, `<Trans i18nKey>`, with the
  namespaces and `keyPrefix` of `useTranslation`, `withTranslation` and
  `getFixedT`, `ns:key`, `{ ns }` and `{ context }`), Rust (`t!()` and `tr!()`
  of rust-i18n, Fluent's `fl!()`).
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

Each check is configured per locale as `off | warn | error`. Results are in
the `lunarlight-doctor` format, with GitHub annotations in the Action.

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

### 4.6 Memory, glossary, style

- Stored in the repo by default, so they work in every layer:
  `.reef/memory/<src>-<tgt>.jsonl` (append-only, deduplicated on write),
  `.reef/glossary.toml`, `.reef/style/<locale>.md`. In the store-backed
  layers the same data lives in the store and is exported to these files on
  sync.
- Fuzzy matching on normalised text (n-gram index plus Levenshtein ratio),
  with placeholders abstracted so `Hello :name` matches `Hello :user`.
- TMX import/export; XLIFF/PO round-trips for human translators who work in
  their own tools.

### 4.7 Context levels

| Level | Adds | Cost |
|---|---|---|
| 0 | nothing (source text only) | — |
| 1 | glossary hits, style guide, top-3 TM matches | small |
| 2 | code usage: snippet around each usage, component name, variable names, sibling strings in the same view | medium |
| 3 | a screenshot of the string in the running app, highlighted | needs the container layer |

- **Screenshots** (level 3, container): Reef generates a **pseudo-locale**
  where every message is wrapped in invisible zero-width markers that encode
  its key. A configured Playwright flow (`[screenshots] base_url`, routes,
  optional login script) visits the app in that locale. Reef finds each marked
  string's bounding box in the DOM, captures a cropped, highlighted screenshot
  per key, and stores it in `.reef/screens/` (content-addressed, git-LFS
  optional) or in the store.
- The **pseudo-locale** is also a feature on its own (`reef pseudo`):
  accented and expanded text (+40%) for layout testing.
- Context is assembled per engine. LLMs get text plus, at level 3, images. MT
  engines get only what their API takes, which is glossaries where supported
  (DeepL).
- Everything sent to an outside engine passes `lunarlight-redact` first.

### 4.8 Engines

- `Engine` port: `propose(batch) -> Future<Vec<Proposal>>`, where a proposal
  carries text per variant, a confidence and the engine id.
- **LLM** (anthropic, openai, mistral, openai-compatible incl. Ollama):
  batched prompts built from context, structured JSON output, and validation
  through `lunarlight-messageformat` (placeholders, plural categories, syntax).
  An invalid answer is retried once with the error; after that it becomes a
  check failure, never written as if it were fine.
- **MT APIs**: DeepL (with glossaries, formality), Google, Azure.
  **LibreTranslate**: offline. **Human**: puts the string in the editor
  queue for that locale.
- **Chains**: `de = ["deepl", "claude"]` means the first proposes and the
  second reviews or repairs against the checks.
- **Cache** by (fingerprint, context hash, engine, glossary version), so
  nothing is paid for twice. Each run has a token/character budget, and it
  stops cleanly when the budget runs out.
- All HTTP goes through `lunarlight-egress`. Tests replay recorded
  `lunarlight-cassette` exchanges per engine.

### 4.9 Truth and sync

`truth` is set per project:

- **files**: the catalog files in git are the truth. The serverless and
  container layers hold drafts, reviews and the queue in the store, and turn
  accepted changes into commits, or into a PR per locale/batch (configurable),
  through the forge API.
- **store**: the database is the truth. Files are exported on `reef publish`
  or on a schedule, into a PR or a direct commit.
- **hybrid**: both are written. Sync is a per-key three-way merge on
  (base fingerprint, file value, store value). A real conflict goes to the
  editor's conflict queue and is never overwritten silently.

Workflow state lives in a sidecar per locale, `.reef/state/<locale>.json`
(catalog → key → state, fingerprint, by, at), in `files` mode, and in the
store otherwise. Most catalog formats cannot hold state themselves. XLIFF and
PO states are mapped both ways where the format has them.

### 4.10 Workflow

- Configurable states, transitions and roles. Example:
  `[[workflow.state]] id = "reviewed"`,
  `[[workflow.transition]] from = "machine" to = "reviewed" role = "reviewer"`.
- Presets: `simple` (missing → done), `standard` (missing → machine →
  reviewed → approved), `strict` (adds a second review, `reviewed-twice`).
  A project's states and transitions add to the preset it names, and a
  transition replaces the preset's between the same two states. A project that
  names states and no preset has only its own.
- `missing` and `outdated` are in every workflow. A transition without a `role`
  is open to anyone, and to an engine.
- A source change moves every translation of that key to `outdated`,
  which keeps its old text as a suggestion.
- Ship rules per environment (`[workflow.ship]`). The gate fails a build
  that would ship a state the environment does not allow.

### 4.11 Server, editor, auth

- **reef-server**: one HTTP API with handlers written against ports, served
  by axum (CLI `reef edit`/`reef serve`, container) and by workers-rs (Workers).
  Herald's `herald-server` + `herald-wasm` split is the model.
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

---

## 5. Quality bar

Lunarlight's rules apply: no `unsafe`, no `unwrap` in `src`, no `#[allow]`,
architecture tests, nextest, deny, typos. In addition:

- **Lossless round-trip** golden corpus per format, from real files:
  Laravel, Android/iOS samples, PO/XLIFF from open projects with compatible
  licences. A private project's catalogs are run with `just corpus
  <directory>`, from where they are.
- Fuzz every format reader and the Blade/Vue template scanners.
- Property tests for the three-way merge (merge(a, a, a) = a; it never loses
  a non-conflicting change).
- Engine tests replay recorded cassettes; no live API in CI.
- The editor is tested end to end with Playwright against `reef edit`.

## 6. What goes into Lunarlight

Four new components, proposed in `LUNARLIGHT-ADDITIONS.md` next to this
file:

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
- Stores: git files, SQLite, Postgres, D1/KV.
- Editor UI in Leptos.
