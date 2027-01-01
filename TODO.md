# Reef — TODO

The one working list. Each package names its agent (`agents/`, installed into
`.claude/agents/`), its sources and when it is done. Read `SPEC.md` and
`AGENTS.md` first. One package per PR, each in its own worktree; tick the box
in the same PR. Source paths are relative to `~/Development`.

**Depends on Lunarlight**, by path dependencies on `../lunarlight`. Look there
before writing anything another project would need too; if a component lacks
something, change it there first. Don't write a private copy.

---

## R0 — Skeleton (agent: `reef-architect`)

- [x] **R0.1** Workspace per SPEC §4.1, hygiene files from `nightworksio/herald`,
      a `justfile`, `LICENSE` = all rights reserved (private).
- [x] **R0.2** `reef-arch` tests: layering (model ← config/formats/memory ←
      scan/checks/engines/context/workflow ← store/server/auth ← cli), no runtime in
      model/formats/checks/workflow (they build for wasm32, because the Worker
      runs them), and the Lunarlight code rules.
- [x] **R0.3** CI incl. wasm32 builds and a Workers build of `reef-server`
      (as Herald's serverless target). ADRs: 0001 lossless formats, 0002 layers,
      0003 truth modes, 0004 nothing unredacted to an outside engine.

## R1 — Model, config, formats (agents: `reef-architect`, then `reef-formats`)

- [x] **R1.1** `reef-model` + `reef-config` (SPEC §2, §4.2) with presets,
      `deny_unknown_fields`, errors that name the line and the fix, and
      `reef init` detection.
- [x] **R1.2** CST + lossless writer framework, with the golden-test harness
      (read → write unchanged = same bytes).
- [x] **R1.3** `laravel-php` (via `lunarlight-facts`) + `laravel-json`.
      Golden corpus: every lang file in `beatrax-app/beatrax` (`lang/` and
      `Modules/*/Resources/lang/`), with `just corpus`, never copied.
- [x] **R1.4** `i18next`, `vue-i18n`, `icu-json`.
- [x] **R1.5** `po` + `xliff` (1.2, 2.x), with state mapping.
- [x] **R1.6** `android`, `xcstrings` (+ read-only `.strings`/`.stringsdict`), `arb`.
- [x] **R1.7** `markdown`/`mdx`, email templates, `fastlane` metadata.
      Fuzz every reader.

## R2 — Scan and checks (agent: `reef-scan`)

- [x] **R2.1** Key usages via `lunarlight-facts` for Laravel, vue-i18n,
      i18next and Rust; Blade and Vue SFC template scanning; dynamic keys and
      declared patterns.
- [x] **R2.2** Hard-coded string detection with configurable heuristics,
      ignore globs and `reef-ignore`: [hardcoded](.docs/spec/hardcoded.md).
- [x] **R2.3** `reef-checks`: structure, plurals/locale rules (via
      `lunarlight-messageformat` + CLDR), glossary/style, hard-coded, all per
      locale, in the doctor format; `reef check` + GitHub annotations.
      Built: `reef-checks`, whose text rules `reef translate` validates with
      too; every check, per locale; `reef check` in each doctor format, and in
      the Action with its `locales`.
- [x] **R2.4** Run scan + check on Beatrax, Happklaar and OpinionsBox (read
      only). Report in `.docs/first-scan.md`: false positives, and what was
      tuned because of them.

## R3 — Memory, context, engines (agent: `reef-engines`)

- [x] **R3.1** `reef-memory`: TM jsonl, glossary, style guides, fuzzy match
      with placeholder abstraction, TMX import/export.
- [x] **R3.2** Context levels 0–2, assembled per engine, with budgets and
      redaction.
- [x] **R3.3** Engines: LLM (anthropic, openai, mistral, openai-compatible
      incl. Ollama) with structured output and validate-then-retry-once; DeepL
      (glossaries, formality); Google; Azure; LibreTranslate; human queue.
      Chains. The cache. Cassette tests per engine.
- [x] **R3.4** Pseudo-locale (`reef pseudo`) and level-3 screenshots
      (`reef screenshots`): marked texts, a box around each in its picture,
      storage by digest, and the picture to an LLM where the project says so.
- [x] **R3.5** `reef translate` end to end, writing back in place, into a
      branch or PR in the Action. A later run goes on from the pull request it
      opened.

## R4 — Workflow, stores, sync (agent: `reef-server`)

- [x] **R4.1** `reef-workflow`: configurable states, transitions and roles;
      presets; `outdated` on source change; ship rules in the gate.
- [x] **R4.2** State sidecars (`.reef/state/`) and the XLIFF/PO state mapping.
- [x] **R4.3** `reef-store` on `lunarlight-store`: git files
      (`lunarlight-store-forge` keeps a branch), SQLite, Postgres, D1 or a
      Durable Object; truth modes files/store/hybrid; the three-way merge of
      messages on `lunarlight-merge`, with property tests; the conflict queue;
      commits and PRs via `lunarlight-forge`.
      `reef sync` keeps `hybrid` truth and `reef publish` exports `store`
      truth, both on the container layer; `files` truth on Workers is Reef's
      Worker's (R5.1), `store` and `hybrid` are to come there, and a message in
      conflict is chosen through the API (R5.1).

## R5 — Server, auth, editor (agents: `reef-server`, `reef-editor`)

- [ ] **R5.1** `reef-server` API against ports; axum + workers-rs builds
      on `lunarlight-moth`, `-moth-tokio` and `-moth-workers`, which have
      the split Herald made by hand.
      Built: the API over each truth (queue, message with its checks, save
      held to the checks, move held to the roles, bulk approve and outdated,
      conflicts settled as the workflow lets their settler, context,
      suggestions, translations again by a job, comments and history),
      `reef edit`'s guard and one local person, GitHub's push queued, tested
      on Moth's test host and its native host. In `store` and `hybrid` truth
      it reads and writes the store, `reef import` fills the store of `store`
      truth, and a message changed on both sides is chosen by a reviewer.
      `reef-worker` serves `files` truth on Workers over a branch's files, read in
      few requests, each edit one commit that may name who edited, with its state
      in D1 or a Durable Object, every way to sign in, the editor's pages and the
      job of a translation again; `just worker` builds it and uses it in workerd.
      Waits on Lunarlight: several requests at a Worker that is starting, of which
      the first alone is answered; and a text and its record written together. To
      come: the three sides in the editor's pages (R5.3); `store` and `hybrid`
      truth on Workers, which need an import, a sync and a publish that run there;
      a budget a Worker can hold its engines to, without which one that has a
      budget asks none; a pull request of a Worker's branch; the push's run and
      its check run.
- [ ] **R5.2** `reef-auth`: magic link, invite links, GitHub/GitLab/Forgejo,
      OIDC; roles per locale; configurable list. See first what
      `lunarlight-moth-auth`, `-oauth` and `-session` have of it.
      Built: magic links for the people `reef.toml` names, invites an admin
      makes, lists and revokes, roles looked up at each request, sessions as
      long as `[editor]` says, and signing in with GitHub, GitLab, Forgejo and
      an OpenID provider by the address each says is verified, in its ID token or
      at its UserInfo endpoint, also where a forge is below a path of its host.
      To come: passkeys as an option.
- [ ] **R5.3** `reef-editor` (Leptos CSR): queue, string view, plural
      editor, live checks, suggestions, TM/glossary, code usage, screenshot,
      comments, history, conflict queue, bulk actions. Embedded in binary and
      Worker. Playwright end-to-end tests.
      Built: signing in by a mailed link or an invite, and out; the queue of a
      language, narrowed by state and by words, with what is held back named;
      a message with its source, its translation by plural and condition, the
      checks as somebody types, a save and a move; a draft kept in the browser
      until it is saved; the keyboard throughout; embedded in the binary;
      tested in a browser against `reef edit` and `reef serve`. Beside a
      message, the glossary, the memory, code usage, an engine's suggestion,
      comments and history; conflicts settled; many messages approved or marked
      outdated; the invites an admin sees, makes and revokes, and people by
      their names; the three sides of a message in conflict in `hybrid` truth,
      one of them kept; many messages translated again, once a question says how
      many; a message's picture in the running app; the access keys somebody
      makes for an assistant, and revokes. To come: a test in a
      browser of the Worker, which has the editor embedded too.
- [ ] **R5.4** `reef edit` (localhost, no auth) and `reef serve`; the
      Worker deployment template; the container image (signed, multi-arch, as
      Herald's).
      Built: `reef edit`, `reef serve` over SQLite or Postgres with sign-in
      and its mail, `reef invite`, and the image. The
      Worker's template is `deploy/worker`, deployed to no account yet. To come:
      the consumer of a push.

## R6 — Extras and layers (agents: `reef-formats`, `reef-architect`)

- [x] **R6.1** `reef typed` for TS (.d.ts augmenting vue-i18n/i18next), PHP
      (constants + PHPStan stub), Rust, written with `lunarlight-codegen`.
- [x] **R6.2** `reef mcp` over stdio, on `lunarlight-mcp`:
      [mcp](.docs/spec/mcp.md), and over HTTP in `reef serve` for whoever holds an
      access key, in `files` truth. To come: `store` and `hybrid` truth.
- [ ] **R6.3** `reef doctor --layer` with the capability table of SPEC §3;
      the GitHub Action (check, and optionally translate into a PR). Built:
      the doctor, the table and the Action. The Action's `check` runs
      `reef check` (R2.3) with its `locales`, and its `translate` runs
      `reef translate --pull-request` (R3.5).

## R7 — Dogfood (agent: `reef-engines`)

- [ ] **R7.1** Draft PR in `beatrax-app/beatrax`: `reef.toml`, the gate in
      CI as non-blocking, one locale machine-translated at level 2 and
      reviewed in `reef edit`, and the store metadata for the mobile app.
      Write `.docs/dogfood-beatrax.md`.
      Done: the trial, what it found mended, and its
      [report](.docs/dogfood-beatrax.md). To come: the machine translation, put
      off as the app has none missing, and the store metadata, which waits for a
      decision to translate it.

## R8 — Lunarlight's own messages (agent: `reef-formats`)

- [x] **R8.1** The format `lunarlight`: a crate's `messages/`, read with the
      English beside it, and `reef init` finding it.
- [x] **R8.2** `lunarlight_catalog::check` behind Reef's checks, for this format.
- [x] **R8.3** Every catalog of Lunarlight held to the golden tests
      (`just corpus ../lunarlight`), and no failure of `reef check` on them. A
      changed text of several lines stays on them.
- [ ] **R8.4** The settings and the glossary Lunarlight keeps beside its
      catalogs: P9.221 of Lunarlight's own list, in its repository.

## Release 0.1.0 (agent: `reef-architect`)

- [ ] R0–R7 ticked; golden corpora byte-identical; fuzzers clean for 1h;
      `reef doctor` correct for all three layers.
