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

`model`, `formats`, `memory`, `checks`, `context`, `workflow` and `engines` are **core** crates: they
reach no async runtime and build for wasm32, because the Worker runs them. What two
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
format = "vue-i18n"
path = "resources/js/locales/{locale}.json"
syntax = "icu"             # plain | icu | mf2

[scan]
roots = ["Modules", "app", "resources"]
frameworks = ["laravel", "blade", "vue-i18n"]
hardcoded = { enabled = true, ignore = ["**/DevMode/**"] }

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
- `secret` is the name of an environment variable, never the key.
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
  byte-identical output.
- A new message is written in the file's own style, and in its order if its
  keys are sorted.
- The keys of a Laravel module start with its name (`tax::page.title`), or those
  of two modules would be the same.
- **laravel-php**: parsed with Mago (via `lunarlight-facts`). Nested arrays,
  `:placeholder` and `{0}`/`[2,*]` pluralisation (`trans_choice`) mapped to
  variants. New keys are written in the file's own style.
- **laravel-json**, **i18next** (namespaces, `_one`/`_other` plural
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
  with a list of changes made. All are made or none is.

### 4.4 Scan

- Source code is parsed in Rust through `lunarlight-facts` (Mago for PHP,
  oxc for TS/JS/Vue script blocks, syn for Rust). Template parsing for Blade and
  Vue SFC templates is Reef's own, on top of that.
- Recognises key usages per framework: Laravel (`__()`, `trans()`,
  `trans_choice()`, `@lang`, `Lang::get`), vue-i18n (`t()`, `$t`, `tc`,
  `<i18n-t>`, `v-t`), i18next (`t()`, `<Trans>`), Rust (`t!()` from
  rust-i18n, Fluent `fl!()`).
- Each usage records file:line, the enclosing component or function, the
  variables passed, and whether the key is **dynamic** (built from a
  variable). Dynamic keys are reported, and patterns can be declared so they
  count as used.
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
  - In plain text, tags must be kept as a multiset. A placeholder with a name
    or a number (`:name`, `{0}`, `%1$s`) must be there, and may be moved and
    repeated. A `printf` conversion without one (`%s`) takes its value by its
    place, so these must be there as often and in the same order. An empty
    text or a redaction marker blocks.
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
- **hybrid**: both are written. Sync is a per-key three-way merge on
  (base fingerprint, file value, store value). A real conflict goes to the
  editor's conflict queue and is never overwritten silently.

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
  Beatrax's 26 locales of Laravel lang files, Android/iOS samples, PO/XLIFF
  from open projects with compatible licences.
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
