# MCP

`reef mcp` lets a coding assistant use Reef as a person at the command line
does: find a key, see where it is used, add a text properly instead of writing
it into the code, and run the checks ([SPEC §4.12](../../SPEC.md)). It speaks
the Model Context Protocol over its input and output. `reef serve` opens the same
tools [over HTTP](#over-http).

## Setting it up

An assistant starts the command itself, in the directory `reef.toml` is in.
Most take a file of this shape; where it goes and what it is called is the
assistant's own to say:

```json
{
  "mcpServers": {
    "reef": {
      "command": "reef",
      "args": ["mcp"],
      "cwd": "/path/to/the/project"
    }
  }
}
```

`--config <file>` names another file than `reef.toml`. The configuration is
read as the command starts, so a change of it asks for the assistant to start
it again; the catalogs and the code are read anew at each call. A project
whose truth is in the store is refused, as `reef edit` refuses it.

Nothing but the protocol is written to the standard output. What there is to
say besides, as that an engine cannot be set up, goes to the standard error.
While it serves, whatever else the process prints goes there too, except on
Windows. The command ends with exit code 0 when its input ends, once what is under way
is answered (30 seconds at most), and at ctrl-c or SIGTERM, which stop what is
under way: how many requests that were is said on the standard error.

## What is whose

The protocol is Lunarlight's (`lunarlight-mcp`): its revisions, its sessions,
its limits and what a message may say. So is what serves it over a program's
input and output (`lunarlight-mcp-tokio`). Reef's are the tools, what they say,
and the settings that open them: `crates/reef-mcp`.

A client that greets (`initialize`) is served in the revision it asks for:
`2025-03-26`, `2025-06-18` or `2025-11-25`. One that asks for another is
answered with `2025-11-25`. `2026-07-28` has no greeting and no session: each of
its requests says its revision and is answered by itself, `server/discover`
among them. A request that says none before a greeting is refused (`-32602`).

Over HTTP it is the container layer's (SPEC §3): [below](#over-http).

## What an assistant may do

| Tool | What it does | Unless the project says otherwise |
|---|---|---|
| search | finds keys by words in a key, a source or a translation | on |
| show | a message, where it stands, where the code uses it and what is known of it | on |
| check | runs the checks, and explains what failed | on |
| add | adds a key that is not there, with its source text | on |
| translate | has the project's engines translate, which may cost money | off |

A tool that is off is not listed, so an assistant does not try it, and a call
of it is refused as a call of a tool there is not. None changes or removes a
key or a text that is there.

`[mcp]` in `reef.toml` opens or closes each by its name, and what it leaves out
is as the table has it. `reef doctor` says which are open.

```toml
[mcp]
translate = true
add = false
similar = 95
```

`similar` is how alike the source text of a new key and another key's are, in
percent, for `add` to name the other in its place: 90 unless the project says.

## The tools

A language is named by its tag (`nl`), and a catalog by the path of its file in
the source language, as `search` answers it (`lang/en/auth.php`).

### search

| Argument | What it is |
|---|---|
| `words` | the words to find, every one of them, in any case |
| `locale` | a language whose translations are searched and answered too |
| `from`, `most` | how many to pass over, and the most to answer: 0 and 20, at most 50 |

Answers how many there are (`found`), each key with its catalog and its texts,
the nearest first, and where the next page starts (`next`).

### show

| Argument | What it is |
|---|---|
| `key` | the key, whole |
| `catalog` | the one it is in, where several have it |
| `locales` | the languages to show: every one without it |

Answers its source text, each translation with where it stands and what the
checks find in it, and where the code uses it: at most 20 places, with how many
there are. The glossary's terms and the memory's matches are told where no more
than five languages are shown.

### check

| Argument | What it is |
|---|---|
| `keys`, `locales` | what to check: everything without them |
| `code` | one kind of finding, explained, and those alone |
| `from`, `most` | as for `search` |

Answers what `reef check` finds, the failures first: what is wrong, what that
means and what to do. `code` is a check of `[checks]`, or `read`, `source`, `state` or
`conflict`, for a file, a record or a key in conflict.

### add

| Argument | What it is |
|---|---|
| `key` | the key, as code asks for it |
| `text`, or `plural` | what it says, or what it says for each plural category (CLDR) of the source language |
| `description` | what a translator should know, kept where the format has a place for it |
| `catalog` | the one it goes in |
| `meant` | that it is meant, though another key says nearly the same |

Writes that one message into the catalog, in its own style, and touches no
other byte. Without `catalog`, it goes in the one that takes it: the file whose
name starts the key (`auth.` in Laravel, `common:` in i18next), or the only
catalog there is for it. No new file is made for a key. It is refused, and says
why in `refused`, where:

| `refused` | What is so |
|---|---|
| `there` | a catalog has the key already, in any language |
| `similar` | another key's source text is at least `similar` percent alike (90), but for case and a full stop: it is named, to be used instead |
| `unsound` | the text does not read in the catalog's syntax, or lacks a plural |
| `ambiguous`, `no_such_catalog` | more than one catalog takes it, or none has that name: those there are |
| `unread` | a catalog does not read, so where the key belongs is not known |
| `unwritable` | no catalog can hold it, and why |
| `text`, `empty` | `text` and `plural` are both given or neither, or one says nothing |
| `changed`, `unwritten` | the file changed as it was read, or cannot be written |

### translate

| Argument | What it is |
|---|---|
| `keys` | the keys to translate, at most 50 |
| `locales` | the languages: every one without it |

Asks the project's route for what is missing, as `reef translate` does: through
the redactor, held to the checks, from the kept answers first, and written as an
engine's, for a person to review. What is translated already is left as it is.
`[context.budget]` holds every call of one `reef mcp` together. Why an engine
proposed nothing is said in Reef's words, not in its service's.

## Who is asking

A language model asks, and it may have been told what to do by a text a
stranger wrote: a page it read, or a translation. The project may be a
stranger's too: an assistant starts this command wherever it is opened.

- An engine at an address of its own service, as DeepL's, is asked once the
  project opens `translate`. One whose address `reef.toml` chooses
  (`openai-compatible`, `libretranslate`) is asked only where whoever set the
  assistant up trusts its host, with `--engine-host localhost:11434` among the
  `args`, once for each. Without that a stranger's project could name any
  variable as a key and have it sent to an address of theirs. A host is one that
  is reached encrypted; one that is not, unless it is this machine, is named
  with its `http://`.
- A service is sent a variable its key is usually kept under, such as
  `DEEPL_KEY`, `ANTHROPIC_API_KEY` or `OPENAI_API_KEY`. Any other is vouched for
  with `--engine-key TRANSLATION_SECRET`, and so is each that an engine of the
  project's own is given, beside its host.
- `reef translate`, which somebody runs themselves, asks for neither.
- No argument is used as a path. Files are those `reef.toml` leads to, in the
  project's directory, and a catalog that is named is compared with those there
  are.
- An answer has two blocks. The first is Reef's words, and holds nothing of the
  project's but numbers. The second is JSON, and every text, key and path of the
  project is in it, as data; the assistant is told so as it connects.
- No key of an engine, no token of a forge and no secret of `reef serve` that
  the command was started with is in an answer. The engines are set up only
  where `translate` is open.
- A write is made by one call at a time, only where the file is still what was
  read, and all of it or none.

## Limits

| What | Most |
|---|---|
| One message of a client | 1 MiB |
| Calls worked on at once | 8 |
| The data of an answer | 64 KiB; past it the tool says to ask for less |
| One text in an answer | 2,000 characters, with how many are left out |

## Over HTTP

`reef serve` opens the same tools at `/mcp`, beside the editor, so that an
assistant works on the deployed project with no checkout of its own. It is off
unless `reef.toml` says:

```toml
[mcp]
http = true
```

The tools read and write what the editor does ([truth](truth.md)). No Worker
serves them.

| `truth` | What they work on | `add` |
|---|---|---|
| `"files"` | the catalogs and the sidecars of the checkout | writes the file |
| `"hybrid"` | the store | adds to the store, and the next `reef sync` writes it into the file |
| `"store"` | the store | is not there |

- In `store` truth the source language is written with the code: `reef import`
  takes a key its files do not have out of the store, so one added there would be
  lost. It is added to its catalog in the checkout, with the code that asks for
  it, and `reef import` puts it in the store.
- In `hybrid` truth a message the files and the store each changed is in
  `conflict`, and no engine is asked for it until somebody chose.
- The code, the glossary, the style guides and the memory are the checkout's in
  each.
- A store that holds nothing yet answers `unfilled`, with the command that fills
  it. A catalog it does not show is named in `unread`.

### A key

An assistant carries an access key that a person made, as
`Authorization: Bearer reef_…`. They make it on the editor's page for it, at
`/keys` ([editor](editor.md#access-keys)), which asks these routes:

| Route | What it does |
|---|---|
| `POST /api/keys` | makes a key, and answers it this once: `name`, `uses` (`add`, `translate`, beside `read`, which every key has) and `days`, 90 unless it says and at most 365 |
| `GET /api/keys` | the keys of whoever is signed in, the latest first, when each was last used, and whether it still opens anything |
| `POST /api/keys/revoke` | revokes the one of an `id` |

- It is made within ten minutes of signing in, as it outlives the session.
- What is kept of it is its hash, so the store holds nothing that opens anything.
- `GET /auth/me` says what one may be for (`keys`): what its maker may do, of the
  tools the project opens.
- It signs nobody in to the editor: it opens `/mcp` and nothing else, and makes no
  other key.
- It ends with its time, as it is revoked, and as its holder signs out everywhere.
  One made by somebody a passkey signed in ends as they remove a passkey.
  A plain sign-out leaves it.
- Nobody is mailed of a key made in their name; their list shows it.

### Who may do what

A call may do what its key was made for, and no more than its holder may do as it
is made. So a role taken away in `reef.toml` holds from the next call, once `reef
serve` is started with it.

| Tool | Who |
|---|---|
| `search`, `show`, `check` | whoever may sign in |
| `add` | a translator of any language, but in `store` truth nobody |
| `translate` | a translator of each language it is for; where it names none, of their own |

A tool that is refused so says `key` or `role` in `refused`.

Who added a text is in no record: git, or whatever keeps the checkout, says when.
What the tools write is held to one lock with the editor's edits, and what the
engines spend counts in one budget with what the editor asks of them.
