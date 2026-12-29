# Server

`reef-server` is the API the editor asks of a project: one set of handlers,
written against ports, that each host serves. SPEC §4.11 says what it is for.

## Routes

| Route | What it answers |
|---|---|
| `GET /api/project` | the source language, and each language with its workflow's states, each with the way it is written (`ltr`, `rtl`) and what whoever asks `may` do in it: `translate`, `review`, `approve` |
| `GET /api/queue?locale=&state=` | each message of a language, with the first text of its source and of its translation, where it stands and its version, or those in `state`; the records that do not read, and the keys in conflict |
| `GET /api/message?locale=&path=&key=` | a message: its source and translation by condition, the conditions a translation needs a text for (`asked`), where it stands, the states whoever asks may move it to (`moves`), whether they may write it (`writable`), its version, and what the checks say |
| `POST /api/message/check` | what the checks say of a translation before it is saved, with nothing written |
| `PUT /api/message` | a person's translation, held to the checks before anything is written |
| `POST /api/message/move` | a translation moved, as the workflow lets them |
| `GET /api/message/context?locale=&path=&key=` | what a person is shown beside a message: the glossary's terms in it, the memory's matches and where the code uses it |
| `POST /api/message/suggest` | an engine's translation of a message, held to the checks and written nowhere |
| `POST /api/translate` | messages translated again by the engines, by a job the request queues (202) |
| `GET /api/message/comments?locale=&path=&key=` | what was said of a message, the first first |
| `POST /api/message/comments` | a comment added by whoever asks (201), with every comment of the message |
| `GET /api/message/history?locale=&path=&key=` | what was done to a message: each save and move, by whom, when, and where it stood after |
| `POST /api/bulk` | many messages approved (moved to the workflow's last state), each at the version the queue listed, or marked outdated, each on its own |
| `GET /api/conflicts?locale=` | the keys in conflict, each with what it may be settled as |
| `POST /api/conflicts/settle` | a conflict of where a translation stands, settled by a reviewer |
| `POST /hooks/github` | a push, checked as GitHub signs it, its run sent to a queue |

A save or a move names the `version` it saw, and is refused as `stale` where
the message moved since, and where it names none: a version is the fingerprint of the source, that of the translation
and the state, so a change to any of them makes what was seen stale. In a bulk approve each message names the version the queue listed it
at, and one that names none, or an old one, is refused as `stale` while the
rest are approved; marking one outdated moves nothing forward and needs
none. Edits are read, made and written one call at a time, and written
all or none: every file is checked to be what the edit read before any is
written, so a file an editor or git changed in between refuses the edit as
`stale`, and a write that is refused puts back those written before it, so
a catalog is never left without its record. The lock is one process's;
the Worker serves no files truth, and the store's compare-and-set is what
keeps two edits apart there.

What came of an edit is the answer: `written` (200), `failed` with
the checks' problems (422, and nothing is written), or `refused` with why
and what to do (`stale` and `unkept` 409, `moved` 403, `unknown` 404,
`untranslated` 409, `unwritable` 422).

A check asked as a person types is the check a save is held to: the same
rules over the same message, with its glossary and style guide. It takes a
save's body without `seen` and `to`, and answers its `problems`. It is no
promise of the save, which is held to the workflow too, and to the message as
it is then.

## The pages

The editor's app is files a host hands the server (`reef_server::pages`), and
[the editor](editor.md) says what it is. `lunarlight-spa` serves them, and
refuses, as the host starts, files that are no app a browser could run. They are answered to anybody, signed
in or not, as signing in is one of them, and hold nothing of the project.

| Path | What it answers |
|---|---|
| `/`, `/sign-in`, `/invite`, `/invites`, `/queue/{locale}`, `/message/{locale}` | the one page of the app, asked for again each time (`no-cache`) by its `ETag` |
| `/assets/…` | each file of the app at a route of its own, named by a hash of its content and kept for good |

Any other path is not found (404), one below `/api` or `/auth` and a file there
is not among them: nothing falls back to the page. A host built without the
app answers a page that says how to build one.

Each answer says what a page may do: run and ask for what is its own site's
alone, with no script or style written into it, and compile wasm where the app
has any; be shown in no other site's
frame; and send no address of its own to another site. Every other answer, a
refusal among them, has a policy too: it runs and loads nothing of another
site's, and is shown in no frame. What is answered to somebody signed in is kept
by no cache (`private, no-store`).

## The truth it serves

The API reads and writes a project whose truth is its files. In `store`
truth an edit writes a sheet's messages and its record of where they stand,
two records of the store, which `lunarlight-store`'s `Kv` writes one at a
time, each conditionally: the API does not serve it yet, and every route
that reads or writes the project answers so (501). An edit in `hybrid` truth
is one of the store too, which `reef sync` brings to the files
([truth](truth.md)), and is answered the same.

## Suggestions and translations again

What a person is shown beside a message is assembled as a person the
route asks is told it, at the level of the code whatever level the
language's engines are given, every text through the server's redactor:
the glossary's terms, the memory's matches, best first, and the places the
code uses it, where the host scanned the code (the Worker has none to
scan). A suggestion asks the language's route, or the one engine named,
through the egress its host built it with, after the same redactor. It is
`proposed` where it passed the checks, with their warnings, and `failed`
with the checks' problems and the last proposal to start from where none
did, and `unasked` where the route asks a person alone. A `failed` one names
each engine that had nothing to propose (`silent`), and why, in words for whoever
translates: what its service said is not theirs to read. Nothing of it is
written: a person saves it, and it is held to the checks again then.

The engines cost money, so only a translator of the language, or a role
that includes one, has them asked: a suggestion, or a translation again
(403 otherwise, and no engine is asked). Every request and job of a server
counts what it spends in one place, held to `[context.budget] tokens` as
`reef translate` holds one run: once it is spent, each asks nothing and is
refused (429), the request whose engine call would pass it too. The count
starts at nothing when the server starts, and nothing else resets it; a
project without a budget is held to none. The engines' answers are kept
for as long, so a message asked again is answered from what was kept, and
costs nothing.

The messages a translator names are translated again by a job: the
request queues it and answers its id, and no request waits for an engine. The job translates them as
`reef translate` does, each held to the checks and landing only where the
workflow lets an engine's, and writes its files all or none under the lock
edits are written under, once the engines answered. A file that changed in
the meantime, or one that could not be written, has the job tried again
later; a job whose language the project no longer has is set aside.

## A conflict settled

`GET /api/conflicts` lists each key in conflict with what it may be settled
as: each standing two branches gave it, by whom and when, and whether it is
`current`, of the text in the catalog now; or, for a record that says another
state than its file, the state of the file (`file`). Each choice has an id, a hash of
the conflict, its source, the text in its catalog and the choice, and
settling names that id: a state is no choice, as two branches may have moved
two texts to one state, and an id made before any of it changed is none any
more (409).

A reviewer of the language, or a role that includes one, settles a key in
files truth (403 otherwise). Settling is no way around the workflow
(`Flow::settle`), which refuses what it would refuse of a move (403):

- A standing the key was given is taken as it was given, by whoever gave it,
  where the settler might have made a move into its state: they hold its
  role, and where that move needs someone else, they did not write the text,
  and who wrote it is known as `unknown_author` asks.
- A standing of another text than the one there now approves nothing of it:
  the text stands where an engine's lands (`machine`), or where a new
  translation starts, moved by the settler.
- The state of a file is a move the settler makes from where the record
  stands. One back needs no transition, but only a state the settler might
  have moved it into: `missing`, `source_changed`, where a text nobody looked
  at stands, by a move of theirs from a start, or a state every way to the
  record's goes through and the record's does not lead to again. Its writer is
  kept, or not known where the record does not know the text. The record's own
  state goes back into the file by a move in Reef once the two agree.

The project is read and the record written under the lock edits are written
under, and conditionally on what was read: a record that moved since writes
nothing (409), and one that cannot be read or written leaves it as it was
(500). Who settled it is in the message's history. In store truth the
conflict queue is the store's (`reef_store::Queue`), and waits with the store
as the API's truth.

## Comments and history

Comments and history are kept in the store (`reef_store::Notes`), one
record of each for each message, each comment or event appended to it by
a conditional write, so that two people who comment at once keep both. They
are kept in every truth mode, as the serverless and container layers keep
drafts and reviews in the store when the files are the truth. A server
without a store, as `reef edit` on this machine, keeps neither (501).

Each comment and event says who by their id (`by`), and what they are called
(`name`) where the host knows another name than the id, as the sign-in does of
whom an invite let in ([sign-in](sign-in.md)); so does each choice of a
conflict. An id that has no such name, and one whose name could not be looked
up, is answered without: no answer fails for want of a name.

History is kept once the files are written: a person's save or move, or a
conflict they settled, by `person:<id>`, and each translation a job wrote, by `engine:<id>`, with
the state it stood in after and whether its text was written (`wrote`), as
the edit went and not as it was asked. An edit that changed nothing, as the
same text saved where it stands, failed the checks or was refused is no
part of it. Every edit is of the project's language as `reef.toml` spells
it, whatever the request's spelling, so a message's history is one. An event the store then fails to
keep is left out, and what was written stands.

## Who asks

Every route but the hook asks who sent the request, as an admission put
them beside it. `reef edit` admits its one person, `local`, an admin of
every language. The editor's sign-in (`reef-auth`) admits whoever signed in,
with the roles they hold in each language.

What each route holds a request to:

| Route | Language as `reef.toml` spells it | Role | By the workflow | At the version seen | In the history |
|---|---|---|---|---|---|
| `GET` of a message, its context, comments or history, the queue, the conflicts | yes | none: whoever is admitted reads | reads | reads | reads |
| `PUT /api/message` | yes | the workflow's | `Flow::write`, or `advance` for the same text | yes | where it changed anything |
| `POST /api/message/move` | yes | the workflow's | `Flow::advance` | yes | where it changed anything |
| `POST /api/bulk` | yes | the workflow's; a reviewer marks one outdated | `Flow::advance` | an approval | where it changed anything |
| `POST /api/conflicts/settle` | yes | a reviewer, and the workflow's | `Flow::settle` | the choice's id | yes |
| `POST /api/message/check` | yes | a translator | writes nothing | writes nothing | writes nothing |
| `POST /api/message/suggest` | yes | a translator | writes nothing | writes nothing | writes nothing |
| `POST /api/translate` | yes | a translator | `Flow::propose`, in its job | the files, as the job read them | each written, by its engine |
| `POST /api/message/comments` | yes | none: whoever is admitted comments | moves nothing | moves nothing | is a comment |

## `reef edit` on this machine

A request whose `Host` names anything but the loopback port `reef edit`
listens on is refused (421), so a page whose name rebinds to this machine
reaches nothing; one whose `Origin` names another is refused (403). Every
route that changes anything refuses a request from another site, by its
`Origin` and, without one, its `Sec-Fetch-Site`.

## A push

A push's run is sent to a queue under its delivery's id, so that a delivery
sent twice runs once, and no request runs it. Any other event is answered
and left. Its consumer, and the check run it opens, come with `reef serve`.

A queue carries each run and each translation again as an event of CloudEvents
1.0, of the types `com.github.nightworksio.reef.pushed` and
`com.github.nightworksio.reef.retranslate`. A job queued by a Reef from before
that is no event: it is set aside, and what it was to translate is asked for
again.

## Errors

Every answer but an edit's that is not what was asked is a problem document
with its code.

### REEF-SERVER-1

Who asks is not known: no admission named who sent the request (401).

### REEF-SERVER-2

No such language: the request names a language the project is not
translated into (404).

### REEF-SERVER-3

No such message: the request names a message no catalog of the language
has (404).

### REEF-SERVER-4

The project could not be read: its glossary, a style guide or a memory does
not read (500).

### REEF-SERVER-5

A file could not be written, and so none was: every file is as it was
(500). A record a conflict is settled in that cannot be read or written is
left as it was.

### REEF-SERVER-6

The run could not be queued: the queue did not take a push's run, or a
translation again (503).

### REEF-SERVER-7

The push does not read: it names no repository, reference or commit (400).

### REEF-SERVER-8

No such engine: the request names an engine `reef.toml` does not have,
`tm-exact` or `human` (400).

### REEF-SERVER-9

Not a translator of the language: the engines are asked, for a suggestion
or a translation again, and a translation is checked before it is saved, for
a translator of the language, or a role that includes one (403).

### REEF-SERVER-10

No message named: a translation again names each message it is of (400).

### REEF-SERVER-11

The engines' budget is spent: the tokens of `[context.budget]`, counted
over every request and job since the server started, are spent, and no
engine is asked (429).

### REEF-SERVER-12

No store: comments and history are kept in the store, and a server without
one, as `reef edit` on this machine, keeps neither (501).

### REEF-SERVER-13

Nothing said: a comment says something (400).

### REEF-SERVER-14

The store failed: it did not answer, or what it holds for the message does
not read (503). Nothing it holds is written over. A comment it was handed may
be kept where it did not say so, and the answer tells which it is.

### REEF-SERVER-15

Not a reviewer of the language: a conflict is settled by a reviewer of its
language, or a role that includes one (403).

### REEF-SERVER-16

No such conflict: the key is in no conflict the conflicts of its language
list (404).

### REEF-SERVER-17

Not theirs to settle so: the workflow does not let who settles a conflict
move a translation there: its roles, and a move that needs someone else, hold
as they do for any move (403).

### REEF-SERVER-18

It moved since: the record of the key, its source or its text changed since
its conflict was read, or the choice named is none of its choices, and
nothing is written over (409).

### REEF-SERVER-19

Not served in this truth: the API reads and writes a project whose truth
is its files; `store` and `hybrid` truth are not served yet (501).
