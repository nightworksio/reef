# What Reef asks of Lunarlight

What belongs in Lunarlight is never built in Reef (AGENTS.md, rule 7). This is
what is asked for, and what Reef does itself until it lands.

## Not asked for yet, from the first trial (R7.1)

| Component | What | Until then |
|---|---|---|
| `files` | A directory removed where it is empty, below the root and through no link, as `remove` removes a file: `Files` knows files alone | `reef pseudo --remove` removes the directories it emptied itself, with `std::fs` in the binary |

## Not asked for yet, from Reef's Worker (R5.1)

| Component | What | Until then |
|---|---|---|
| `files-forge` | Many files read at one commit in few requests: the branch's head asked once and its tree once, and each blob kept by its sha, which never changes. `held` asks for the head, the directory and the file each time | each file is three requests, one after another, and one that is not there up to six: a save in a project of one catalog is 58. A project of many catalogs is slow on Workers, and none is served on Cloudflare's free plan |
| `files-forge` | A commit's author, as `forge` would write one: `Change` and `Stage` take a message alone | every edit is the token's account's, and who made it is in the sidecar and the history |
| `forge` | An `Api` whose token is asked for anew before it ends: `app` makes a GitHub App's installation token, which lasts an hour, and an `Api`, and the `Repository` a branch's files hold, carry the one they were made with | a token somebody makes, and renews |
| `moth-workers` | A build that waits, in `serve!`: it takes a function that answers at once, so nothing can be asked before the application is there | what waits for nothing is polled once (`lunarlight_port::poll_once`), and an OpenID provider is refused on Workers |
| `moth-workers` | Why a build failed, written on the console by the host, for an application whose errors hold no value | `reef-worker` writes the line itself |
| `moth-workers` | `serve!` in a crate that does not name `wasm-bindgen`: the class it writes derives what names it | `reef-worker` names `wasm-bindgen` |

## Not asked for yet, from R3.5

| Component | What | Until then |
|---|---|---|
| `forge` | `move_branch` by force only from the commit the caller names, as `commit_files` holds a branch to its head | `reef translate` never moves a branch by force: one whose pull request was squashed has to be removed first |

## Not asked for yet, from R3.4

| Component | What | Until then |
|---|---|---|
| `shots` | A browser found where macOS keeps one, in `/Applications`, and not on the `PATH` alone: `find` finds no installed Chrome there | `reef screenshots --binary` |

## Asked for on 2026-12-28, for R3.4

For `reef pseudo` and the screenshots. All that was asked for has landed: a text
of a syntax `messageformat` does not know, written around the ranges it is to
keep, which `reef pseudo` uses; a name around a text that nothing shows, in
`textmark`; and the picture of each marked text, behind a sign-in where there is
one, in `browser` and `shots`. `reef screenshots` uses
both.

What is left is not asked for yet:

| Component | What | Until then |
|---|---|---|
| `messageformat` | `Pseudo::write` and `Pseudo::laravel` take ranges to keep too, for a link, an address or an HTML entity in a text of ICU, MF2 or Laravel | `reef-context/src/pseudo.rs` puts a character of the private use area in the place of each and takes it out again, and each counts for the length that is added |

## Asked for on 2026-12-27, for R2.3

From the [first scan](.docs/first-scan.md) of real apps. A Blade directive in an
element's attribute, as `x-text="@js(__('a.b'))"`, has landed in `facts`.

Laravel's placeholders compared by the names the app passes have landed in
`messageformat`, and `placeholders` uses them.

For the invites of the editor (R5.3), a text copied to the clipboard, or selected
where the browser does not let the page, has landed in `dom`, and the editor uses
it.

## Asked for on 2026-12-27, for R6.2

For `reef mcp`. All that was asked for has landed, and `reef mcp` uses it: it is
served by `lunarlight-mcp-tokio`, with a grace for a stop apart from the one for
the end of the input, and to a client of `2026-07-28`, which has no session.

`Caller::progress`, a tool telling how far it has come, has landed too, and
`translate` does not use it yet.

## Asked for on 2026-12-26, for R5.3

For the editor. What any app in a browser needs is Lunarlight's. All that was
asked for has landed. Reef serves the editor with `spa` and `moth-spa`, has its
shortcuts from `shortcuts` and `dom`, its waits from `dom`, the last of several
requests from `client`, and where a question gives the focus back from `parts`
and `dom`.

What is left waits for these, which are not asked for yet:

| Component | What | Until then |
|---|---|---|
| `egress-fetch` | `page` asks a server on this machine also where the browser says it is offline: `reef edit` is used without a network, and `page` refuses each request then. `client` asks through it | `reef-editor/src/page/ask.rs`, and `Answer` in `reef-editor/src/api.rs` |
| `parts` | A list whose rows are links: `List::row` makes the element with the focus a `listitem`, and a link is a link no more. A step that says it is at the end, where the focus goes on to the field above. A step to the nearest row that fits, from one that does not | `reef-editor/src/walk.rs`, and the marks of a row in `reef-editor/src/page/queue.rs` |
| `dom` | A key pressed with Shift, which selects as it walks: `pressed` answers none | `Look::pressed` in `reef-editor/src/page/queue.rs` |
| `shortcuts` | A shortcut that holds in a text and not in a list to choose from, which opens by Alt with an arrow: `takes_text` says the same of both | `asking` in `reef-editor/src/page/browser.rs` |
| `dom` | The focus on what is drawn next, once it is there; the focus where a plan says, only where what had it went with what was drawn; the address bar moved; a value kept in the browser's storage; a time and a language's name in the reader's words | the rest of `reef-editor/src/page/browser.rs` |
| `bundle` | Files served below a path of their own, as `/assets/`; a script that starts the app in a file of its own, as Reef's pages run none that is written into them; a page that is a crate's binary, beside its library | `.github/scripts/editor.sh`, and `reef-cli/build.rs` that embeds what it built |

## Asked for on 2026-12-26, for R5.4

For `reef edit` and `reef serve`. The user decided the split: what any server
needs is Lunarlight's. **All four have landed.** `reef serve` uses three: the
client behind a proxy it trusts, a mail sent once its request was answered
(`signin`'s `Outbox`), and a mailer read from the environment. The fourth,
`lunarlight-open`, is for `reef edit`, which still prints its address.

## Asked for on 2026-12-26, for R5.2

For the sign-in. Both have landed, in `oauth`, and `reef-auth` uses them: each
forge's endpoints, of the public hosts and of an instance of one's own, as
`vendors::forge::Instance`, and an OpenID provider's key set, fetched, kept and
asked again a bounded number of times, as `ProviderKeys`.

What using them met is not asked for yet:

| Component | What | Until then |
|---|---|---|
| `oauth` or `signin` | What an OpenID provider answers at its `userinfo_endpoint`, held to the `sub` of the ID token (OpenID Connect Core 1.0, section 5.3): `Metadata` names the endpoint, and nothing asks it. A provider may tell the `email` that the scope asks for there alone (section 5.4) | whoever comes back with an ID token without `email` and `email_verified` is signed in nowhere |
| `forge` | The API of an instance below a path of its host: `api_of` takes a host alone, where `vendors::forge::Instance::at` takes `https://example.com/gitlab` | such a `url` is refused in `reef.toml` |
| `oauth` | An OpenID provider's metadata kept and read again as it is due, as `ProviderKeys` keeps its keys | read once as `reef serve` starts, which stops where the provider does not answer |
| `signin` | A sign-in begun at a provider held to a limit for each client, as `MagicLinks::ask` holds a link: anybody has `Provider::begin` keep a record | each is removed within three hours, by `sweep_sign_ins` |

## Asked for on 2026-12-26

For R5.1, the server: the user wants Lunarlight's own lock. It has landed, and
`reef mcp` uses it; the server does not yet.

| Component | What | Until then |
|---|---|---|
| `lock` | A fair, cancel-safe async mutex that needs no runtime and builds for wasm32, and a lock keyed per name (one per project) | `tokio::sync::Mutex` with the `sync` feature alone, in `reef_server::Writing` |

## Asked for on 2026-12-25

For R5.1, the server. Both have landed, as `Files::walk`, by which Reef's Worker
lists a branch, and in `forge`'s `report`, which Reef does not use yet.

| Component | What | Until then |
|---|---|---|
| `forge` | A check run on a commit opened, updated and completed: GitHub's checks, and GitLab's and Forgejo's commit statuses | a push's run is queued and opens no check run |

## Asked for on 2026-12-24

For R2.3, the checks. The user decided all six are Lunarlight's. The last four
come from a run of the checks on real catalogs.

| Component | What | Until then |
|---|---|---|
| `messageformat` | Laravel's placeholders followed by letters, compared by prefix: `:nmin` is `:n` followed by `min` | such a placeholder is a placeholder failure |
| `messageformat` | Explicit counts in a plain Laravel text (`{1}`, `[2,4]`, `[5,*]`) credited to the plural categories they cover, fully or in part | a category such counts cover is still asked for |
| `messageformat` | Laravel's own plural forms per locale (`MessageSelector::getPluralIndex`), beside the gettext mapping | `reef-formats/src/laravel.rs`, which goes once it lands |
| `locale` | The words of formal and informal address per language | `reef-memory/src/style/markers.rs`, which goes once it lands |

## Asked for on 2026-12-21

| Component | What | Until then |
|---|---|---|
| `messageformat` | Java's `Formatter` in a text whose file's escapes are read already | landed in `b19a2621a` as `placeholder::android_text` and `Style::AndroidText` |
| `facts` | Blade comments in a directive's arguments and between a component's attributes | landed in `b19a2621a`; Reef no longer blanks them first |
| `yaml`, `markdown` | A folded block kept, and words YAML 1.1 reads as other than text quoted | `reef-formats/src/front.rs` |
| `json` | Many edits on one text in time about proportional to it | `reef-formats/src/json.rs` |
| `config` | A PHP file that returns an array, edited in place | `reef-formats/src/laravel_php/` |
| `messageformat` | A scan for the placeholders of any format, which refuses no text | `reef-memory/src/slots.rs` |
| `facts` | The call, the literals and the assignment at a place, found without a scan | `reef-scan/src/source.rs` |
| `named` | The edit distance, bounded, over characters | `reef-memory/src/score.rs` |
| `messageformat` | i18next's placeholders between delimiters a project sets | the general scan in `reef-context/src/keep.rs` |
| `arch` | A bool, a count or a measure is no credential | landed in `b19a2621a` |
| `translate`, new | Machine translation services as requests and answers | `reef-engines/src/{mt,protect,wire}.rs` |

## Asked for on 2026-12-23

| Component | What | Until then |
|---|---|---|
| `secret`, `egress` | A secret bound to the hosts it may go to, refused by egress anywhere else, redirects included | built-in engines send keys only to their own url, and a custom url is reef.toml's |

## Asked for on 2026-12-22

For R2.2, text written in code instead of going through translation. **All of
it has landed**, in `facts`, `prose` and `directive`, and
[`hardcoded`](.docs/spec/hardcoded.md) uses it. What it met, and is not asked
for yet:

| Component | What | Until then |
|---|---|---|
| `facts` | Where an element ends, or which one a text is in: a closing tag is nothing | `reef-scan/src/phrases.rs` reads the page again from the opening tag with `lunarlight-xml` |
| `facts` | A tag whose name an echo writes, `<{{ $level }} class="a">`, whose attributes are text now | a text with `="` in it is passed over |
| `facts` | The HTML in `@verbatim`, which is one text now, its tags in it | a text with a closing tag or `{{` in it is passed over |
| `facts` | A comment of JSX alone on its line: the `{` before it counts as code, so `reef-ignore` there covers its own line | `reef-ignore-next-line` |

For R6.1, typed keys. The user decided the split: Reef says which keys there
are, what each message is given and the shape each framework expects;
`lunarlight-codegen` writes the code. `reef typed` is built on what it has.
What it lacks is each a piece its own `Generator` has privately, or that
every generator of more than a schema's types needs:

| Component | What | Until then |
|---|---|---|
| `codegen` | A scope of names: each text given a name in a casing and a place, distinct from those before it (the first number from 2 that frees it, as `generate/plan.rs` does privately), and a name from a fallback for a text with no ASCII word | `reef typed` names the keys that give one name (`a.b`, `a_b`) or none (`日本`), and writes nothing of that language: `reef-typed/src/names.rs` |
| `codegen` | A stranger's text in a doc comment that stays inert, in each language: in Rust no fenced or indented block rustdoc runs as a test (as `generate/rust.rs`'s `prose` does privately) and no HTML it shows; in PHPDoc no line that starts a tag (`@var`, `@phpstan-type`) PHPStan reads; in JSDoc and every Markdown an editor renders, no link, HTML or code fence; and a text named inline as code, in a span its own backticks cannot end | no catalog's text or key is in a comment: each doc comment is a fixed sentence |
| `codegen` | A TypeScript property's name, bare where it is an identifier and a literal where not, as `generate/typescript.rs`'s `key` does privately | every name in the `.d.ts` is quoted |
| `codegen` | A string literal type in a doc comment (PHPStan's `'a'\|'b'`) that says exactly its text there: `Writer::doc` writes `*/` as `*\/`, which PHPStan then reads as part of the key | a key with `*/` in the stub's `trans_choice` is not the key |
| `codegen` | Lines laid out as rustfmt and Prettier lay them out: a signature, a call's arguments and a list broken where they pass the width | a project's formatter changes the files, and `reef typed --check` says so; leave them out of it |

For R4.3, a store kept in sync with the files. Reef keeps the store's records
and the conflict queue, the truth modes, what a message is to the merge, and
how commits and pull requests are batched.

| Component | What | Until then |
|---|---|---|
| `merge` | A three-way merge by key, with its conflicts and its laws | landed as `merge`, which `reef sync` merges the files and the store with |
| `forge` or new | Files on a branch as plain bytes, many committed at once, each on its revision, past `MOST_CHANGED` and only where their bytes change | landed as `Repository::write_files`, which `reef publish` writes with, and as `lunarlight-files-forge`, which files truth on Workers is served from (`reef-worker`) |
| `forge` | A pull request edited, closed or kept one per branch; a branch deleted or reset | landed as `Repository::keep_pull`, `edit_pull`, `delete_branch` and `move_branch`; `reef publish` keeps its pull request with the first |
| `store` | `Kv::list` page by page | landed as `Kv::page`; the conflict queue is still read whole, as it is listed in an order of its own |

Met while building `reef sync`, `reef publish` and the API over the store, and not asked for yet:

| Component | What | Until then |
|---|---|---|
| `forge` | The login of the account a token is of, for a job's token too and without its addresses: `Api::identity` reads `/user` and then `/user/emails`, which need `read:user` and `user:email`, and `keep_pull` needs no more than the login | `reef publish` takes `--account`, and `github-actions[bot]` in the Action |
| `store` | Several keys of a `Kv` written together, each on its versionstamp, or none | a sync writes a sheet, its record and its base one after another, in an order the next sync can finish; an edit of the API writes a sheet and then its record, takes the first back where the second is refused, and reads a text whose record is of another as `untracked` (`reef-store/src/view.rs`) |

## Asked for on 2026-12-04

**All four have landed.** This is what was asked for; what each does now is in
its own crate in `../lunarlight/crates`.

Four components to add to `../lunarlight/SPEC.md` §2.2 and `TODO.md`. Written
here because the Lunarlight session was mid-work when they were decided; that
session folds them in.

### L1 `lunarlight-locale`

- BCP-47 language tags: parse, canonicalise, and validate against the IANA
  registry subset.
- Negotiation (requested × available → best match, RFC 4647 lookup and
  filtering), fallback chains (`nl-BE → nl → en`), `Accept-Language` parsing
  with q-values.
- No runtime; wasm32. PHP + TS twins.

### L2 `lunarlight-messageformat` (Rust + PHP ext + wasm)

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

### L3 `lunarlight-store` (+ backend adapter crates)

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

### L2 `lunarlight-facts`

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

### TODO entries to add

- P2.4 `messageformat` (agent: `lunarlight-extractor`, or a new
  `lunarlight-messageformat` agent)
- P2.5 `facts` (agent: `lunarlight-extractor`)
- P1.5 `locale` (agent: `lunarlight-extractor`)
- P3.6 `store` + backends (agent: `lunarlight-extractor`)
- P4: add `messageformat` and `locale` to the PHP extension, the polyfills and
  the wasm/TS packages.
