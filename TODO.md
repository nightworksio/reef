# Reef — TODO

The one working list. Each package names its agent (`agents/`, installed into
`.claude/agents/`), its sources and when it is done. Read `SPEC.md` and
`AGENTS.md` first. One package per PR, each in its own worktree; tick the box
in the same PR. Source paths are relative to `~/Development`.

**Depends on Lunarlight** for the four new components in
`LUNARLIGHT-ADDITIONS.md` (`store`, `messageformat`, `locale`, `facts`) and the
existing ones. Use path dependencies on `../lunarlight`. If a component hasn't
landed, take another package; don't write a private copy.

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
- [ ] **R1.4** `i18next`, `vue-i18n`, `icu-json`.
- [ ] **R1.5** `po` + `xliff` (1.2, 2.x), with state mapping.
- [ ] **R1.6** `android`, `xcstrings` (+ read-only `.strings`/`.stringsdict`), `arb`.
- [ ] **R1.7** `markdown`/`mdx`, email templates, `fastlane` metadata.
      Fuzz every reader.

## R2 — Scan and checks (agent: `reef-scan`)

- [ ] **R2.1** Key usages via `lunarlight-facts` for Laravel, vue-i18n,
      i18next and Rust; Blade and Vue SFC template scanning; dynamic keys and
      declared patterns.
- [ ] **R2.2** Hard-coded string detection with configurable heuristics,
      ignore globs and `reef-ignore`.
- [ ] **R2.3** `reef-checks`: structure, plurals/locale rules (via
      `lunarlight-messageformat` + CLDR), glossary/style, hard-coded, all per
      locale, in the doctor format; `reef check` + GitHub annotations.
- [ ] **R2.4** Run scan + check on Beatrax, Happklaar and OpinionsBox (read
      only). Report in `.docs/first-scan.md`: false positives, and what was
      tuned because of them.

## R3 — Memory, context, engines (agent: `reef-engines`)

- [ ] **R3.1** `reef-memory`: TM jsonl, glossary, style guides, fuzzy match
      with placeholder abstraction, TMX import/export.
- [ ] **R3.2** Context levels 0–2, assembled per engine, with budgets and
      redaction.
- [ ] **R3.3** Engines: LLM (anthropic, openai, mistral, openai-compatible
      incl. Ollama) with structured output and validate-then-retry-once; DeepL
      (glossaries, formality); Google; Azure; LibreTranslate; human queue.
      Chains. The cache. Cassette tests per engine.
- [ ] **R3.4** Pseudo-locale (`reef pseudo`) and level-3 screenshots
      (Playwright flow, key markers, bounding boxes, crops, storage).
- [ ] **R3.5** `reef translate` end to end, writing back in place, into a
      branch or PR in the Action.

## R4 — Workflow, stores, sync (agent: `reef-server`)

- [ ] **R4.1** `reef-workflow`: configurable states, transitions and roles;
      presets; `outdated` on source change; ship rules in the gate.
- [ ] **R4.2** State sidecars (`.reef/state/`) and the XLIFF/PO state mapping.
- [ ] **R4.3** `reef-store` on `lunarlight-store`: git files, SQLite,
      Postgres, D1/KV; truth modes files/store/hybrid; three-way merge with
      property tests; the conflict queue; commits and PRs via the forge API.

## R5 — Server, auth, editor (agents: `reef-server`, `reef-editor`)

- [ ] **R5.1** `reef-server` API against ports; axum + workers-rs builds
      (follow Herald's `herald-server`/`herald-wasm`/`herald-spin` split).
- [ ] **R5.2** `reef-auth`: magic link, invite links, GitHub/GitLab/Forgejo,
      OIDC; roles per locale; configurable list.
- [ ] **R5.3** `reef-editor` (Leptos CSR): queue, string view, plural
      editor, live checks, suggestions, TM/glossary, code usage, screenshot,
      comments, history, conflict queue, bulk actions. Embedded in binary and
      Worker. Playwright end-to-end tests.
- [ ] **R5.4** `reef edit` (localhost, no auth) and `reef serve`; the
      Worker deployment template; the container image (signed, multi-arch, as
      Herald's).

## R6 — Extras and layers (agents: `reef-formats`, `reef-architect`)

- [ ] **R6.1** `reef typed` for TS (.d.ts augmenting vue-i18n/i18next), PHP
      (constants + PHPStan stub), Rust.
- [ ] **R6.2** `reef mcp` (stdio; HTTP on the container layer).
- [ ] **R6.3** `reef doctor --layer` with the capability table of SPEC §3;
      the GitHub Action (check, and optionally translate into a PR).

## R7 — Dogfood (agent: `reef-engines`)

- [ ] **R7.1** Draft PR in `beatrax-app/beatrax`: `reef.toml`, the gate in
      CI as non-blocking, one locale machine-translated at level 2 and
      reviewed in `reef edit`, and the store metadata for the mobile app.
      Write `.docs/dogfood-beatrax.md`.

## Release 0.1.0 (agent: `reef-architect`)

- [ ] R0–R7 ticked; golden corpora byte-identical; fuzzers clean for 1h;
      `reef doctor` correct for all three layers.
