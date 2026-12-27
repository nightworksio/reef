# Editor

What people translate in ([SPEC §4.11](../../SPEC.md)): one page, served by
`reef edit` and `reef serve` alike over the API ([server](server.md)), for
people who are no developers.

## What is built

| Page | What it is for |
|---|---|
| `/queue/{locale}?state=&find=` | the messages of a language, narrowed to a state and to words in a text, a key or a path; keys in conflict and records that do not read are named above them |
| `/message/{locale}?path=&key=` | a message: its source, its translation by plural and condition, what the checks say as somebody types, a save, and the states it may be moved to |
| `/sign-in` | a link asked for by email, and with `?token=` whom a mailed link signs in |
| `/invite#…` | whom an invite signs in |

`/` leads to the first language there is. The address says what is shown, so a
link to a message or to a narrowed queue is one to send.

Suggestions, the memory, the glossary, code usage, the screenshot, comments,
history, conflicts settled and bulk actions are to come (TODO R5.3).

## Two layers

`crates/reef-editor` is a library and a binary:

- The **library** decides: what the server is asked and what its answers mean,
  each page's address, what a save sends, what is kept, which key does what.
  It knows of no browser, and is tested natively to every line.
- The **binary**, `page`, draws and fetches, with Leptos. It is compiled for
  wasm32 alone, so no native build compiles any of it, and it is tested in a
  browser. The mutation run leaves it out (`.cargo/mutants.toml`), as no
  native test could notice a mutant.

What the workflow lets somebody do is the server's to say (`moves`,
`writable`), and never worked out in the browser.

## What is typed is never lost

- A save names the version it saw. Where somebody else changed the message, the
  text stays in its field, the one there now is shown above it, and only a
  save after that replaces it.
- What is typed is held by the page, so that somebody who goes to another
  message and back finds it, and kept in the browser's `localStorage` shortly
  after they pause and as the page goes away.
- A message whose draft a closed page left offers it back beside the text there
  is, and says where the message changed since. It is put in its place when
  they say so, and is saved by nothing but their save.
- A draft goes when a save of it lands, when it is discarded, and with every
  other of the same person as they sign out, which is asked first.
- It is kept under who typed it, the language, the catalog's path and the key,
  and holds the texts and the version they were typed against, which is a
  hash. No token, no session and no source text is kept.
- `localStorage` is an origin's. `reef edit` on one port serves whichever
  project it is started in, so two projects with the same path and key share a
  draft's name there. It is only ever offered, and says where the message is
  another than it was typed against.
- A browser that keeps nothing is no error: the text stays in its field, the
  page says so, and asks before it is closed with something unsaved.

## Links

A link's token is taken out of the address bar as it is read, before anything
is asked or drawn. It is sent in a request's body, and is in no log, no
storage and no address after that. Neither page signs anybody in as it opens
([sign-in](sign-in.md)).

## The keyboard

| Keys | What they do |
|---|---|
| Ctrl or Command with Enter or S | save |
| Alt with the down or the up arrow | the next or the previous message of the narrowed queue |
| the arrows, in the queue | walk its messages |
| Enter, in the queue's search | open the first it found |

No shortcut is a character somebody types, and none acts while an input method
is composing, a list to choose from has the focus or a question is asked over
the page.

## How it is built

`just editor` builds the page into `crates/reef-editor/dist`, which git leaves
out: the wasm, the glue `wasm-bindgen` writes, one sheet, and the page that asks
for them, each but the page named by a hash of its content. `wasm-bindgen`'s
version is pinned in `Cargo.toml`, and the program's in `install-tool.sh` is
the same. `wasm-opt` makes the wasm smaller where there is one.

The binary embeds what is there as it is built (`crates/reef-cli/build.rs`).
Nothing else needs the page: every other build and test works without it.

`just editor-test` builds both and runs `crates/reef-editor/e2e`: the binary
itself, `reef edit` over a project of its own and `reef serve` over SQLite, in
Chromium. `npm run shots` there takes the pages' pictures, light and dark.
