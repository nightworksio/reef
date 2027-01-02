# Server

`reef-server` is the API the editor asks of a project: one set of handlers,
written against ports, that each host serves. SPEC §4.11 says what it is for.

## Routes

| Route | What it answers |
|---|---|
| `GET /api/project` | the source language, and each language with its workflow's states, each with the way it is written (`ltr`, `rtl`) what whoever asks `may` do in it: `translate`, `review`, `approve`, and the states in which a translation `again` may take a translation's place |
| `GET /api/queue?locale=&state=` | each message of a language, with the first text of its source and of its translation, where it stands and its version, or those in `state`; the records that do not read, the catalogs the store does not show, and the keys in conflict |
| `GET /api/message?locale=&path=&key=` | a message: its source and translation by condition, the conditions a translation needs a text for (`asked`), where it stands, the states whoever asks may move it to (`moves`), whether they may write it (`writable`), its version, and what the checks say |
| `POST /api/message/check` | what the checks say of a translation before it is saved, with nothing written |
| `PUT /api/message` | a person's translation, held to the checks before anything is written |
| `POST /api/message/move` | a translation moved, as the workflow lets them |
| `GET /api/message/context?locale=&path=&key=` | what a person is shown beside a message: the glossary's terms in it, the memory's matches, where the code uses it, and its picture where one was taken |
| `GET /api/picture?digest=` | the picture of a message in the running app, a PNG |
| `POST /api/message/suggest` | an engine's translation of a message, held to the checks and written nowhere |
| `POST /api/translate` | messages translated again by the engines, by a job the request queues (202) |
| `GET /api/message/comments?locale=&path=&key=` | what was said of a message, the first first |
| `POST /api/message/comments` | a comment added by whoever asks (201), with every comment of the message |
| `GET /api/message/history?locale=&path=&key=` | what was done to a message: each save and move, by whom, when, and where it stood after |
| `POST /api/bulk` | many messages approved (moved to the workflow's last state), each at the version the queue listed, or marked outdated, each on its own |
| `GET /api/conflicts?locale=` | the keys in conflict, each with what it may be settled as, or with what each side holds |
| `POST /api/conflicts/settle` | a conflict settled by a reviewer: where a translation stands, or which side of a message is taken |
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
a catalog is never left without its record. The lock is one process's; where
the store is the truth, its compare-and-set keeps two edits apart whoever
serves them ([the truth it serves](#the-truth-it-serves)). A Worker takes no
lock: its files are a branch, which takes an edit as one commit, and only where
every file still is what the edit read ([worker](worker.md#the-branch)).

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

Every route reads and edits the project through one seam, whatever its truth.

- In `files` truth it is the checkout: the catalogs, and the state sidecars
  beside them. For a Worker the checkout is a branch of the repository.
- In `store` truth it is the store. Its messages are shown as the files they
  would be exported to, and where they stand as the sidecars of those, so that
  a message is checked, held to its file's format and length, and moved as it
  is in `files` truth. The catalogs of the checkout say which there are and in
  what format. No edit writes one, and `reef publish` exports them. What a file says of a state is not asked: the store's record is
  believed, whatever `[state.authority]` says of the files.
- In `hybrid` truth it is the store too, and `reef sync` brings an edit to the
  files ([truth](truth.md)).

The glossary, the style guides and the memory are files of the checkout in
every truth, and a text that is saved is learned there.

A text nothing is recorded of is `untracked`, and never approved. So is one
whose record is of another text.

An edit in the store writes a sheet's messages, and then its record of where
they stand: two records, each written only where what it changes is still what
was read. Whoever comes second is answered `stale`. It may stop between the
two, and then the message is there, and its record is of the text before it or
is none, so that the next read says `untracked`: the new text is not lost, and
nothing that was approved is said of it. The other way round, the text that is
there would have lost its own record. A record an older Reef wrote does not say
which text it is of, and is made to say so before the message is written.

Where the store refuses the second write, as somebody moved the message in
between, the first is taken back where it is still there, so that a `stale`
edit changed nothing. A new text that somebody moved on by then stays, as they
saw it. A store that does not say whether it took a write is answered as failed
(503), and the next read says what came of it. The edits of a bulk action are
written so together, all or none.

Every route that reads a message says so where the store holds none of the
project (409), with the command that fills it: `reef import` in `store` truth,
`reef sync` in `hybrid` truth ([serve](serve.md)), or, on a Worker, that it fills
itself and how often ([worker](worker.md#the-store-as-the-truth)). A catalog it holds nothing
of, beside others it does, and one it cannot show, are named with why among the
queue's `unkept`.

## Suggestions and translations again

What a person is shown beside a message is assembled as a person the
route asks is told it, at the level of the code whatever level the
language's engines are given, every text through the server's redactor:
the glossary's terms, the memory's matches, best first, and the places the
code uses it, where the host scanned the code (the Worker has none to
scan). Its picture is named by its digest, with the page it is of and whether that
shows the `whole` text, where the index [`reef screenshots`](screenshots.md)
keeps has one. A picture is answered to whoever is admitted, always as
`image/png`, and only where the index names the digest asked for: no path is made
of what a request says. An index that does not read keeps nothing else back.

A suggestion asks the language's route, or the one engine named,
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
refused (429), the request whose engine call would pass it too. A project
without a budget is held to none. The engines' answers are kept while the
server runs, so a message asked again is answered from what was kept, and
costs nothing.

`per` says over what the tokens are counted:

| `per` | Counted | Held on |
|---|---|---|
| `"run"`, the preset | from the start of a command or a server to its end | every layer but a Worker, which has no run |
| `"day"`, `"month"` | in the store, over a day or a month of UTC, by every process that serves the project | a Worker, and `reef serve` |

- What a call is estimated to cost is taken from the count before the engine is
  asked, and set right once it answered. Two that ask at once count on what the
  other left. Where a process ends between the two, the estimate stays counted.
- A store that does not say what is left has no engine asked (503): a budget that
  opens where its store is down is none.
- What a command spends, as `reef translate` and `reef mcp` do, and `reef edit`
  without a store, is in no store: each run is held to the tokens by itself.
  `reef doctor` says so on the actions layer.

What an engine answers for a message whose translation the workflow does not
let an engine replace, as one somebody approved, is dropped, and it is paid for
all the same. So `GET /api/project` says for each language in which states one
may be replaced (`again`), for a page to ask for no other: none where no engine
this server has set up is on the language's route.

The messages a translator names are translated again by a job: the
request queues it and answers its id, and no request waits for an engine. The job translates them as
`reef translate` does, each held to the checks and landing only where the
workflow lets an engine's, and writes its files all or none under the lock
edits are written under, once the engines answered. A file that changed in
the meantime, or one that could not be written, has the job tried again
later, and so has a message of the store. A message in conflict between the
files and the store is left out of the job; a job whose language the project no longer has is set aside.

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
(500). Who settled it is in the message's history. In `store` truth the record
is the store's, which holds a key twice only where something else wrote it. In
`hybrid` truth it is the sidecar's, as in `files` truth: that is where two
branches meet, and the next sync brings what was settled to the store.

## A message changed on both sides

In `hybrid` truth a sync puts a message the files and the store each changed in
the store's conflict queue, with both sides as they were. Until somebody
chooses, it stands at `conflict` in the queue, and an edit of it is refused as
`unkept`.

`GET /api/conflicts` lists it with no `choices`, and with its three `sides`:

| Member | What it is |
|---|---|
| `side` | `base`, what the two last agreed on, `file` or `store` |
| `id` | what settling names to take this side; `null` for a base that holds no message |
| `texts` | its texts by condition; `null` where the message is gone there, and taking that takes it out of the other side |
| `state`, `by`, `name`, `at` | where it stands there, by whom and when, where that is recorded |

`POST /api/conflicts/settle` takes it as it takes any conflict, by the `id` of a
side. An id is a hash of what each side holds and of the side, so one made
before any of it changed is none any more (409). A reviewer of the language
settles it (403 otherwise), and the workflow is asked what it is asked of a
standing the key was given (`Flow::settle`): a side is taken standing where it
stands there only by whoever might have moved it there, and one whose record is
of another text stands as a new translation. A side nothing is recorded of is
`untracked`, and is recorded as that, so that it is given no approval of the
other's.

What was chosen is made the change of its side (`reef_store::Hybrid::choose`),
and the next `reef sync` writes it to the other. Until then the editor shows
what the store holds, and where that is not what was chosen yet, the answer says
that it `waits`. A side that changed again since is in conflict again.
Where the base is taken back, or nothing was recorded of the text, the store is
written at once. A message is chosen whole, as one side has it: to mix the two,
take one and edit it. [The editor](editor.md#conflicts) shows the sides.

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
| `GET` of a message, its context, comments or history, the queue, the conflicts, a picture | yes, but for a picture, which is of the source | none: whoever is admitted reads | reads | reads | reads |
| `PUT /api/message` | yes | the workflow's | `Flow::write`, or `advance` for the same text | yes | where it changed anything |
| `POST /api/message/move` | yes | the workflow's | `Flow::advance` | yes | where it changed anything |
| `POST /api/bulk` | yes | the workflow's; a reviewer marks one outdated | `Flow::advance` | an approval | where it changed anything |
| `POST /api/conflicts/settle` | yes | a reviewer, and the workflow's | `Flow::settle` | the id of the choice or the side | yes |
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
not read, or its files could not be listed (500).

### REEF-SERVER-5

A file could not be written, and so none was: every file is as it was
(500). A record a conflict is settled in that cannot be read or written is
left as it was. Of a branch whose forge took the commit and whose answer was
lost, the next read says what came of it.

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
over every request and job since the server started, or of the day or the
month its `per` says, are spent, and no engine is asked (429).

### REEF-SERVER-12

No store: comments and history are kept in the store, and a server without
one, as `reef edit` on this machine, keeps neither (501).

### REEF-SERVER-13

Nothing said: a comment says something (400).

### REEF-SERVER-14

The store failed: it did not answer, or what it holds does not read (503).
Nothing it holds is written over. A comment or an edit it was handed may be
kept where it did not say so, and the answer tells which it is.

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

Not served in this truth: the project's messages are in a store, in `store` or
`hybrid` truth, and the server has none (501).

### REEF-SERVER-20

The store holds no message yet: nobody put the project's first messages in it
(409). The answer names the command that does.

### REEF-SERVER-21

No such picture: the project keeps no picture of the digest a request names
(404).
