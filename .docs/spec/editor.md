# Editor

What people translate in ([SPEC §4.11](../../SPEC.md)): one page, served by
`reef edit` and `reef serve` alike over the API ([server](server.md)), for
people who are no developers.

## What is built

| Page | What it is for |
|---|---|
| `/queue/{locale}?state=&find=` | the messages of a language, narrowed to a state and to words in a text, a key or a path; keys in conflict and records that do not read are named above them |
| `/message/{locale}?path=&key=` | a message: its source, its translation by plural and condition, what the checks say as somebody types, a save, the states it may be moved to, and what is beside it |
| `/invites` | the invites: who was let in, by whom and until when; one made, and one revoked |
| `/keys` | the access keys somebody made for a coding assistant: one made, and one revoked |
| `/sign-in` | the providers to sign in at, a link asked for by email, and with `?token=` whom a mailed link signs in |
| `/invite#…` | whom an invite signs in |

`/` leads to the first language there is. The address says what is shown, so a
link to a message or to a narrowed queue is one to send.

## Beside a message

The source and the translation are the page. What is beside them is quieter,
folds, and stays folded or open as somebody left it, whichever message they
are at. It is under the source, or after the translation where the page is
narrow. The message is drawn first and waits for none of it: each part is asked
for once the message was looked at for a moment, and says by itself that it is
loading, or why it did not come.

- **The glossary's terms** in it, **what was translated before** that is like
  it, and **where the code uses it**: a path and a line, and the lines around,
  all text.
- **Its picture in the running app**, where
  [`reef screenshots`](screenshots.md) took one, with the page it is of. Of a
  message without one nothing is said.
- **A suggestion** is asked for by a button and by nothing else, as an engine
  may cost money, and only a translator is shown the button. It comes with what
  the checks say of it. One that failed them is there to start from. That no
  engine is set up, or why one had nothing to propose, is said in words. An
  answer for a message somebody left is shown nowhere.
- **Comments and history**, where the server has a store. One without, as
  `reef edit` is, says so in a line, and is not asked again. A comment that was
  begun stays with its message as long as the page is open; it is kept by the
  page alone, and leaving the page or signing out asks first.

A match or a suggestion is put into the fields of the conditions it has texts
for, by its button or by the key for the best: a suggestion where one was
asked for, or else the best match. It is a draft from there on, like anything
typed. What it replaced is put back by "Undo", and by the browser's own key for
that until something else is typed. No step back or forth drops what was typed
between, until the translation is saved or discarded, or the message left.

## Many messages

Whoever may approve or review in a language, or have its engines asked, selects
messages of its queue. Each
is selected at the version it was listed at then, which an approval names, so
that one somebody changed since is refused, also where the list was read again
in between. A message selected stays so when the list is narrowed, and how many
the list does not show is said.

Those it was done with are let go. Those refused stay selected, each with why
beside it, and are seen from then on as they are listed now.

A translator has many translated again, where the server asks an engine for the
language. A question comes first, as engines cost money: it says of how many
messages, and the focus starts on the button that asks nothing. The engines are
asked for those alone whose translation the workflow lets an engine replace, by
the state the list shows; how many are not asked for is said, and they stay
selected. What is sent is what the question said. It is a job: the page says
that the messages are queued, and the list shows what came of them once it is
read again.

## Conflicts

A reviewer settles a conflict above the queue, or where its message is open. It
is of where a translation stands, or, in `hybrid` truth, of the message.

Each choice of where it stands names the state, who made the move and when, or that the file says
so. One said of another text than the one there now says what choosing it
comes to: that text stands as a new translation. Anybody else is told that the
message waits, and whom to tell.

A message the files and the store each changed has three sides: before either
changed it, in the project's files, and in this editor. Each shows its texts, and
says of every one whether it is as before, changed, new or taken out; and where
the translation stands there, who moved it and when. One side is kept, whole. To
mix them, somebody keeps one and edits it. Where the translation is gone on a
side, its button says that it takes the translation out, and a question comes
first. The side of before cannot be taken where there was no translation then.

The other side has what was chosen once the next `reef sync` ran, and the page
says so. Where the server answers that the editor waits for it too (`waits`), as
where the files' version was taken as it stands there, the page says that it
still shows its own text until then, and that a change made to it before that is
in conflict again.

## Invites

The way to the page is shown to whoever may invite: an admin `reef.toml` names,
where the project offers invites ([sign-in](sign-in.md)). Anybody else who opens
its address is told which of these it is that they are not, or that nobody signs
in here, as with `reef edit`.

- The list is the server's, the latest first: whom each is for, its roles and
  languages, who made it, until when, and whether it stands.
- The form offers the roles and languages the server says are that admin's to
  give, and its days. In several languages it offers the roles that are theirs
  in each. One invite gives the same roles in every language chosen; one that
  differs by language is made with `reef invite`. It is sent as it is filled
  in, and what is wrong with it is said by the server's words.
- The link of one just made is shown once, with a button that copies it. The
  page holds it until its maker is done with it or leaves, in no address, no
  storage and no log. A browser that does not let a page copy has it selected
  instead.
- Revoking asks once, in the page, and says what it does.

## Access keys

Whoever is signed in makes and revokes their own keys here, where the project
serves assistants ([MCP over HTTP](mcp.md#over-http)). Elsewhere the page says so,
and with `reef edit` that `reef mcp` needs none.

- The form offers what the server says a key of theirs may be for: nothing beside
  reading to whoever is no translator, and no tool the project keeps closed.
- A key just made is shown once and held as an invite's link is. The page says at
  which address an assistant uses it, and how.
- A key is made within ten minutes of signing in. Whoever signed in longer ago is
  asked to do so again in another tab, and what they filled in stays.
- The list is the latest first: what each key may do, until when, when it was last
  used, and whether it works. One that works no more stays until it is revoked or
  cleared away.

## Passkeys

Where the project offers them ([sign-in](sign-in.md#passkeys)), whoever is signed in
adds and removes their own here, and the sign-in page has a button for them.
Elsewhere the page says so.

- A name is asked for first, and judged by the server before the browser is asked
  for anything, or a device would show one that nothing keeps.
- What the browser makes and answers is handed on as it is. Where it does not
  answer, the page says what there is to do: it was stopped or took too long, the
  device has one already, or the browser has none.
- Why a passkey signs nobody in the server tells no one. The page says what to do
  instead: to sign in another way, and add one.
- Removing asks once, and says what it ends.

## Who did something

A comment, the history, a conflict's choices and who is signed in say a name:
the id of somebody `reef.toml` names, and what an invite calls whom it let in,
which the server answers beside the id. That name stays once the invite was
revoked or ran out. Of an invite that is gone, or could not be read, the page
says "somebody who was invited" and the first of its id, so that two of them
are told apart. The form tells an admin that everybody sees the name.

## Coming back

The queue goes on where somebody left it, however far down, with the message
they were at in sight. Where that message is looked for no more, as one just
translated is not missing, it is the one after it.

## Two layers

`crates/reef-editor` is a library and a binary:

- The **library** decides: what the server is asked and what its answers mean,
  each page's address, what a save sends, what is kept, which key does what.
  It knows of no browser, and is tested natively to every line.
- The **binary**, `page`, draws and fetches, with Leptos. It is compiled for
  wasm32 alone, so no native build compiles any of it, and it is tested in a
  browser. The mutation run leaves it out (`.cargo/mutants.toml`), as no
  native test could notice a mutant.

What the workflow lets somebody do is the server's to say (`moves` and
`writable` of a message, `may` of a language), and never worked out in the
browser.

## What is typed is never lost

- A save names the version it saw. Where somebody else changed the message, the
  text stays in its field, the one there now is shown above it, and only a
  save after that replaces it.
- What is typed is held by the page, so that somebody who goes to another
  message and back finds it, and kept in the browser's `localStorage` shortly
  after they pause, and at once as they go on or the page goes away.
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
| Alt with Enter | put in the best translation from beside the message |
| Ctrl or Command with Z, once one was put in | put back what it replaced |
| Ctrl or Command with Enter, in a comment | send it |
| the arrows, in the queue | walk its messages |
| the space bar, in the queue | select the message |
| Shift with an arrow, in the queue | select it and the next |
| Tab, in the queue | what is done with the messages selected |
| Enter, in the queue's search | open the first it found |

No shortcut is a character somebody types, and none acts while an input method
is composing, a list to choose from has the focus or a question is asked over
the page.

A question that is answered gives the focus back to the button that asked it,
also where that was drawn anew in the meantime.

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
