# Reef on Cloudflare Workers

The server ([server](server.md)) on the `serverless` layer: the API, the
sign-in and the editor's pages, answered by a Worker. The project's files are on
a branch of its repository, read and written through the forge's API, and the
Worker's own state is in D1 or a Durable Object. `crates/reef-worker` puts it
together, and [`deploy/worker`](../../deploy/worker) is the template it is
deployed by.

## What it serves

A project in any truth, with everything the [server](server.md) answers but
what is below. Where the truth is in the store, it keeps that in step with the
branch by itself ([the store as the truth](#the-store-as-the-truth)). `reef doctor` names what a project's `reef.toml` asks for that is
not served, and a Worker that is told such a `reef.toml` does not start.

| Not served | What to do |
|---|---|
| screenshots, the context of level 3 | level 2, or the container |
| Workers KV, which cannot compare and set | D1 or a Durable Object |
| mail over SMTP | Postmark, Resend or Mailgun |
| the engines of a project whose `[context.budget]` is `per = "run"`, as one is that does not say | `per = "month"` or `per = "day"` |

The last two stop no Worker. `reef doctor` warns of a budget, and does not name
the mail, which is no setting of `reef.toml`. **With a budget of a run, a Worker asks no engine at all.**
Cloudflare runs it in many isolates and drops each as it likes, so a count of
what was spent would be one isolate's, and no cap. One of a day or a month is
counted in the Worker's store by every isolate ([server](server.md#suggestions-and-translations-again)).
Where it is of a run, each engine is named on the
console as one that cannot be asked, a suggestion says that it is not set up,
and a translation again leaves the text as it is. What the memory has word for
word is still proposed, and reading, editing and reviewing go on.

Beside a message, a Worker says nothing of where the code uses it: it has no
code to scan. A push has it do nothing, as `reef serve` does nothing on one.

## The branch

`REEF_BRANCH` is the project, as a checkout of it would be: its catalogs, its
state sidecars, its glossary, style guides and memory. It has to be there, and
Reef does not make it.

- **An edit is one commit**, of the catalog, its sidecar and the memory
  together, called what `[publish] title` says. Whoever reads the branch sees
  all of an edit or none of it.
- A commit is made only where each file it changes still is what the edit read.
  Where somebody pushed another one, the edit is `stale`, and nothing is
  written over. One of other files is no conflict, and the edit follows it.
- Workers run in many places at once and share no lock, and need none: the
  forge refuses the second of two commits, whoever made them.
- A commit's author is the account `REEF_FORGE_TOKEN` is of. With
  `author = "person"` in `[publish]` it is whoever made the edit, by their name
  and address in `[editor.people]`: **the address is then in the repository's
  history for good**, for everybody who can read it. Whoever was invited has no
  address there, and neither has an engine: those commits are the account's. In
  every case who it was is in the sidecar and in the message's history, by id.
- Name one nobody protects. With `into = "pull"` in `[publish]`, the preset, what
  is edited is brought to the main branch by a pull request
  ([below](#the-pull-request)). With `into = "commit"` Reef opens none.
- What comes into the main branch reaches the translators once it is merged into
  `REEF_BRANCH`.
- Each commit is a push, and runs what the repository runs on one.
- A forge that took a commit and whose answer was lost is answered as a file
  that could not be written. The next read shows what is there, and an edit of
  what was seen before is `stale`.
- On GitLab the branch has a directory `.guard` with one file, by which two
  commits at once are told apart.

### The pull request

In `files` and `hybrid` truth, and with `into = "pull"`, the Worker opens a pull
request from `REEF_BRANCH` into `[publish] base`, or into the repository's
default branch, called what `title` says. It looks every `sync_minutes` of
`[store]`: 15 unless it is set.

- One that is open holds each later edit by itself, so there is one at a time,
  and nothing Reef wrote in it is written again. One that somebody else opened
  from the branch does as well.
- Once it was merged or closed, the next edit is brought by a new one: a branch
  still at the commit it ended at brings nothing new, however it was merged.
- Merge it with a merge commit. Squashed or rebased, its commits are in no other
  branch, so the next pull request lists them again, and may conflict with what
  the main branch changed since.
- Where `REEF_BRANCH` is the branch it would go into, there is none.
- The token writes pull requests as well
  ([the token](#deploying-it)). One that may not is named on the console, each
  time, and everything else goes on.

**What it asks the forge.** A page is read at one commit: the branch is asked
where it is, for its tree, and for all the files the page needs together. On
GitHub that is one request for a hundred files, and on GitLab and Forgejo one
for each. A file that is not there costs none, and on GitHub and Forgejo one
that did not change is not read again by the same isolate. So:

- a page of a project of many catalogs takes about as long as one of a few on
  GitHub, and on the others grows with the files of the language that is shown;
- a forge limits what one token may ask in an hour, and Cloudflare what a Worker
  may for each request it answers.

**A Worker that is starting answers one request.** Of several that reach a new
isolate at once, the first is answered and the others get a 500, and asking again
serves them. It is a fault of what Reef is built on, which is told of it
([LUNARLIGHT-ADDITIONS](../../LUNARLIGHT-ADDITIONS.md)).

## The store as the truth

Nobody but the Worker reaches its store, so what `reef sync`, `reef import` and
`reef publish` do for the container ([the truth](truth.md)) it does by itself,
every `sync_minutes` of `[store]`: 15 unless it is set, from 1 to 1440. Until it
did so once, the editor says that the store holds no message yet. What a
translator saves is in the store at once, and on the branch at the next time.

**In `hybrid` truth** it is `reef sync`, over `REEF_BRANCH`.

- All that the files are to hold is one commit, of up to 49 files; more are
  committed that many at a time.
- The commit is made only where each file still is what was read. Where one is
  not, or the forge takes no commit, nothing counts as agreed on, and the next
  time carries it all over again: no edit is lost on either side.
- What both sides changed waits in the editor's conflict queue, as it does in the
  container, and what somebody chooses is carried over at the next time.

**In `store` truth** it is `reef import`, and then `reef publish`.

- `REEF_BRANCH` is the branch the code is on, such as `main`. The source language
  is taken from it, and it is the one published into: `[publish] base` is not
  read.
- With `into = "pull"`, the preset, the pull request is from `[publish] branch`,
  which cannot be `REEF_BRANCH`, and the token writes pull requests too. It is
  kept by the account the token is of, which the forge is asked for: the token
  of a GitHub App has none, and needs `into = "commit"`.
- With `into = "commit"` it is committed onto `REEF_BRANCH`.
- Nothing is published where the branch holds it all already.
- The memory is a file in every truth ([server](server.md#the-truth-it-serves)),
  so a text that is saved is also a commit of the memory onto `REEF_BRANCH`.
  Where that is a branch the token may not write, the text is saved and the
  memory does not learn it, which the console says.

What could not be brought over is named on the Worker's console, by its path and
key and never by its text. At a time when neither side
changed, an isolate that read the files before asks GitHub or Forgejo where the
branch is, and nothing else.

## The state

Sessions, invites, comments, history and the jobs that wait are in a D1 database
bound as `REEF_DB`; or, with `backend = "durable-object"` in `[store]`, in one
Durable Object of the namespace bound as `REEF_OBJECT`. In `store` and
`hybrid` truth the messages are there too. The tables are made as the Worker
starts. Moving from one to the other moves nothing of what they hold.

## Deploying it

1. Build it, beside a checkout of Lunarlight: `just editor`, then
   `just worker --build`. That writes `deploy/worker/build`.
2. Put the project's `reef.toml` in place of `deploy/worker/reef.toml`, with
   `layer = "serverless"` in `[project]`. The Worker serves the one it was
   deployed with, and not the one on the branch: deploy it again where that
   changes. Name yourself in `[editor.people]` with the role `admin`. `reef
   invite` reaches no Worker's store, and an admin makes invites in the editor.
3. Make the branch, and a token for it.
4. In `deploy/worker`: `wrangler d1 create reef`, its id and the variables in
   `wrangler.toml`, each secret with `wrangler secret put`, and `wrangler
   deploy`.

| Variable | What it is |
|---|---|
| `REEF_URL` | the origin people reach the editor at |
| `REEF_FORGE` | `github`, `gitlab` or `forgejo` |
| `REEF_REPOSITORY` | the repository, as `owner/name` |
| `REEF_BRANCH` | the branch that is read and written |
| `REEF_DIRECTORY` | the directory of the repository that the paths of `reef.toml` start from, where that is not its root |
| `REEF_FORGE_API` | the forge's API, where it is an instance of your own, as `https://git.example.com/api/v4` |
| `REEF_PROJECT` | the project's name in a database that serves several: `default` |
| `MAIL_THROUGH`, `MAIL_FROM`, `MAIL_REPLY_TO`, `MAIL_DOMAIN`, `MAILGUN_DOMAIN`, `MAILGUN_BASE` | the mail's, as for [`reef serve`](serve.md#reef-serve---config-file) |

| Secret | What it is |
|---|---|
| `REEF_FORGE_TOKEN` | what the branch is read and written with |
| `REEF_KEY` | what links are signed with: 32 characters or more, random |
| `REEF_OLD_KEYS` | the keys it replaced, with commas between them |
| `POSTMARK_TOKEN`, `RESEND_API_KEY` or `MAILGUN_API_KEY` | the mail's |
| `REEF_GITHUB_SECRET`, `REEF_GITLAB_SECRET`, `REEF_FORGEJO_SECRET` | the secret of the application people sign in with, where they do |
| the variable each `[[engine]]` names as its `secret` | the engine's key |

What is missing or cannot be read is named on the Worker's console, without its
value, and every request is answered 503 until it is put right.

`REEF_FORGE_TOKEN` is to reach the contents of the one repository and nothing
else: a fine-grained token on GitHub with *Contents: read and write*, a project
token on GitLab with `api`, a token on Forgejo with `write:repository`. With
`into = "pull"`, the preset, it opens pull requests too: on GitHub that takes
*Pull requests: read and write* besides, and on Forgejo `read:user` in `store`
truth, where it is asked whose it is. It is sent to the forge's API alone. Neither it nor any other secret above is an
engine's under any name, and each is withheld from everything an engine is sent.
A token that ends is renewed by hand: Reef signs in as no GitHub App yet.

## What a stranger reaches

The editor's pages, `/health` and the routes of the sign-in
([sign-in](sign-in.md)). Every other route answers 401 before anything is read,
so nobody who is not signed in has the Worker ask the forge or an engine. Asking
for a link, and starting to sign in at a provider, writes a record, which is
swept once it is past its time.

## Work after a request

A translation again waits in the state's own table of jobs. The Worker's one cron
trigger, `* * * * *`, has it done within a minute, and sweeps what is past its
time. The same trigger keeps a store that is the truth in step with the branch, and
opens the branch's pull request. A
job is done as [the server](server.md#suggestions-and-translations-again)
says, and held to the same budget as what the editor asks.

## How it is tested

`.github/scripts/worker.sh` builds the module as it is deployed, and starts it
in workerd, Cloudflare's own runtime, on this machine: somebody signs in by a
mailed link, saves a translation, meets another's push, comments, and has a
message translated again, over D1; and signs in over a Durable Object. GitHub, the
mail and the engine are stood in for. Over both it also keeps a store in step
with its branch, in `hybrid` and in `store` truth. `just worker-browser` has a
browser use the same module: somebody signs in, saves, meets another's push,
waits for a store that fills itself, and settles a conflict. It has run in no account of Cloudflare's.
