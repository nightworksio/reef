# What Reef asks of Lunarlight

What belongs in Lunarlight is never built in Reef (AGENTS.md, rule 7). This is
what is asked for, what Reef does itself until it lands, and what has landed that
Reef does not use yet. It was held against Lunarlight at `df5e990e21` on
2026-12-30, by reading its source.

A row goes once Reef uses what it asks for: git keeps what was asked before.

## Asked for on 2026-12-30

All of it is being built for Lunarlight 0.1.0, but the row of `catalog`, which was
added on 2027-01-01.

### An open package of Reef waits for it

| Component | What | Until then | For |
|---|---|---|---|
| `files-forge` | Many files read at one commit in few requests: the branch's head asked once and its tree once, and each blob kept by its sha. `forge` has `read_files`, and `BranchFiles` offers none | each file is three requests, and one that is not there up to six: a save in a project of one catalog was 58 | R5.1 |
| `moth-workers` | A build that waits, in `serve!` | what waits for nothing is polled once (`lunarlight_port::poll_once`), and an OpenID provider is refused on Workers | R5.1, R5.2 |
| `oauth` or `signin` | What an OpenID provider answers at its `userinfo_endpoint`, held to the `sub` of the ID token (OpenID Connect Core 1.0, sections 5.3 and 5.4) | whoever comes back with an ID token without `email` and `email_verified` is signed in nowhere | R5.2 |
| `forge` | The API of an instance below a path of its host: `api_of` takes a host alone, where `vendors::forge::Instance::at` takes `https://example.com/gitlab` | such a `url` is refused in `reef.toml` | R5.2 |
| `forge` | An `Api` whose token is asked for anew before it ends, as a GitHub App's lasts an hour | a token somebody makes, and renews | R5.1 |
| `forge`, `files-forge` | A commit's author: `Change` and `Stage` take a message alone | every edit is the token's account's, and who made it is in the sidecar and the history | R5.1 |
| `store` | Several keys of a `Kv` written together, each on its versionstamp, or none, where a store can | a sync writes a sheet, its record and its base one after another, in an order the next sync can finish; an edit takes the first back where the second is refused, and reads a text whose record is of another as `untracked` (`reef-store/src/view.rs`) | R5.1 |

### Nothing waits for it

| Component | What | Until then |
|---|---|---|
| `signin` | A sign-in begun at a provider held to a limit for each client, as `MagicLinks::ask` holds a link | each is removed within three hours, by `sweep_sign_ins` |
| `oauth` | An OpenID provider's metadata kept and read again as it is due, as `ProviderKeys` keeps its keys | read once as `reef serve` starts, which stops where the provider does not answer |
| `forge` | The login of the account a token is of, without its addresses, for a job's token too | `reef publish` takes `--account`, and `github-actions[bot]` in the Action |
| `forge` | `move_branch` by force only from the commit the caller names | `reef translate` never moves a branch by force: one whose pull request was squashed has to be removed first |
| `files` | A directory removed where it is empty, below the root and through no link | `emptied` in `reef-cli/src/pseudo.rs`, with `std::fs` |
| `files` | A walk that passes over the directories it is told to, as `node_modules` and `vendor` | `reef-cli/src/walk.rs`, with `std::fs` |
| `messageformat` | `Pseudo::write` and `Pseudo::laravel` take ranges to keep, as `Pseudo::keeping` does | `reef-context/src/pseudo.rs` puts a character of the private use area in the place of each, and each counts for the length that is added |
| `moth-workers` | Why a build failed, on the console, for an application whose errors hold no value | `reef-worker` writes the line itself |
| `moth-workers` | `serve!` in a crate that does not name `wasm-bindgen`. It may do so already: nobody tried | `reef-worker` names it |
| `shots` | A browser found where macOS keeps one, in `/Applications` | `reef screenshots --binary` |
| `catalog` | One translation checked against its `Entry`, in a language, without the files of a catalog | `reef-formats/src/lunarlight/library.rs` writes a catalog of the one message and has it read, for each text |
| `facts` | A comment of JSX alone on its line: the `{` before it counts as code, so `reef-ignore` there covers its own line | `reef-ignore-next-line` |
| `facts` | The HTML in `@verbatim`, and a tag whose name an echo writes, `<{{ $level }} class="a">` | a text with a closing tag, `{{` or `="` in it is passed over |
| `dom` | The focus on what is drawn next, once it is there, and the address bar replaced | `reef-editor/src/page/browser.rs` |

Not decided, and so not being built: whether `dom` keeps a value in the
browser's storage, and says a time and a language's name in the reader's words.
Reef does both in `reef-editor/src/page/browser.rs`.

## Landed, and not used yet

Each is work in Reef: what it does itself goes, and its tests hold what replaces
it. Where a component lacks something then, it is asked for above.

| Component | What landed | What goes in Reef |
|---|---|---|
| `lock` | `Keyed`, a lock for each name | `tokio::sync::Mutex` in `reef_server::Writing` |
| `named` | `within`, the edit distance, bounded | `distance` in `reef-memory/src/score.rs` |
| `locale` | the words of address, `Tag::addressing` | `reef-memory/src/style/markers.rs` |
| `messageformat` | `laravel::plural_forms`, and what a text's counts cover, `Choice::coverage` | the categories in `reef-formats/src/laravel.rs`, and what `reef-checks` works out of counts |
| `messageformat` | `placeholder::lenient`, the placeholders of any syntax, which refuses no text | the scan in `reef-memory/src/slots.rs` |
| `messageformat` | `i18next_with`, the delimiters a project sets | the general scan such a project gets |
| `facts` | `Facts::lookup` | `reef-scan/src/source.rs` |
| `json` | a session of edits, in time about proportional to the text | `reef-formats/src/json.rs` |
| `yaml` | a folded block kept, and `Quoting::Yaml11` | the writer in `reef-formats/src/front.rs` |
| `config` | `php`, a file that returns an array edited in place | `reef-formats/src/laravel_php/` |
| `translate` | the machine translation services, as requests and answers | `reef-engines/src/{mt,protect,wire}.rs` |
| `secret` | a secret bound to its hosts, `only_to` | the engines' keys, which are bound to none yet |
| `codegen` | `Scope`, `inert`, `span` and `property` | the refusals in `reef-typed/src/names.rs`, the fixed sentences of its doc comments, and the quotes around every name of the `.d.ts` |
| `parts` | rows that are links, a step that says it is at the end, the nearest row | `reef-editor/src/walk.rs`, and the marks of a row in `reef-editor/src/page/queue.rs` |
| `dom`, `shortcuts` | a key pressed with Shift, and a `<select>` that keeps its keys | `Look::pressed` in `reef-editor/src/page/queue.rs`, and `asking` in `reef-editor/src/page/browser.rs` |
| `egress-fetch` | a server on this machine asked where the browser says it is offline, by which `client` can ask | `reef-editor/src/page/ask.rs`, and `Answer` in `reef-editor/src/api.rs` |
| `bundle` | `--under` and `--bin` | `.github/scripts/editor.sh` |
| `forge` | a check run opened, updated and completed, in `report` | nothing: a push's run opens none yet (R5.1) |
| `open` | an address opened in the browser | nothing: `reef edit` prints its address |
| `mcp` | `Caller::progress` | nothing: `translate` does not say how far it has come |

Lines laid out as rustfmt and Prettier lay them out are `codegen`'s own
`Generator`'s alone. `reef typed` writes its own lines, so a project leaves them
out of its formatter.

## The first four

Asked for on 2026-12-04, and landed: `locale`, `messageformat`, `store` with its
backends, and `facts`. SPEC §6 says why each is Lunarlight's.
