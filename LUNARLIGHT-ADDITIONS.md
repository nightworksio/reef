# Proposed Lunarlight additions (from Reef planning, 2026-12-04)

Four components to add to `../lunarlight/SPEC.md` §2.2 and `TODO.md`. Written
here because the Lunarlight session was mid-work when they were decided; that
session folds them in.

## L1 `lunarlight-locale`

- BCP-47 language tags: parse, canonicalise, and validate against the IANA
  registry subset.
- Negotiation (requested × available → best match, RFC 4647 lookup and
  filtering), fallback chains (`nl-BE → nl → en`), `Accept-Language` parsing
  with q-values.
- No runtime; wasm32. PHP + TS twins.

## L2 `lunarlight-messageformat` (Rust + PHP ext + wasm)

- Parse, validate and format **ICU MessageFormat 1** and **Unicode
  MessageFormat 2**, with one AST and one validator for both.
- CLDR plural and ordinal rules for every locale (data from ICU4X; check the
  size budget for wasm and offer a per-locale data feature).
- Validation answers what Reef's checks need: which arguments a message
  uses and their types, which plural categories a locale requires, markup
  parity, syntax errors with positions.
- Formatting of numbers, dates and lists is delegated to ICU4X behind a
  feature, so the validator stays small.
- Vectors: the MF2 conformance test suite from the Unicode
  message-format-wg repository, plus ICU MF1 cases.

## L3 `lunarlight-store` (+ backend adapter crates)

- Extract from Herald: `herald-ports/src/{store,kv,sql,markers}.rs`, the
  `dyn_store` and erased wrappers, and the backends
  `herald-store-{sqlite,postgres,d1,deno-kv,dynamodb,durable-object,fastly-kv,
  git-branch,repo-variables,actions-cache,markers}`.
- Generalise: Herald's domain tables (Announcements, Deliveries, Inboxes…)
  stay in Herald. Lunarlight keeps the ports (`Kv` with versionstamps, `Sql`
  with parameters/answers, a migration runner) and the backends.
- The conformance suites move to `lunarlight-testkit`
  (`kv_conformance`, `sql_conformance`), and every backend passes them.
- Backends as `lunarlight-store-<backend>` crates; the core stays wasm-safe.

## L2 `lunarlight-facts`

- Source-code facts, parsed in Rust: **Mago** for PHP (first confirm its
  parser crates can be used as a library and pin a version; fall back to
  tree-sitter-php and record why), **oxc** for TS/JS, **syn** for Rust.
- Output: a language-neutral facts model (calls with callee + arguments +
  location, declarations, attributes/decorators, string literals with their
  syntactic position, returns/throws, imports), plus a per-language escape
  hatch to the raw AST for consumers that need more.
- Consumers: Kepler v0.2 (API extraction) and Reef (key usage, hard-coded
  strings). Kepler TODO D1 now builds on this component instead of its own.
- Benchmark target: a full facts pass over Euclid in under 5 s on a laptop.

## TODO entries to add

- P2.4 `messageformat` (agent: `lunarlight-extractor`, or a new
  `lunarlight-messageformat` agent)
- P2.5 `facts` (agent: `lunarlight-extractor`)
- P1.5 `locale` (agent: `lunarlight-extractor`)
- P3.6 `store` + backends (agent: `lunarlight-extractor`)
- P4: add `messageformat` and `locale` to the PHP extension, the polyfills and
  the wasm/TS packages.
