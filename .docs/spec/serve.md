# `reef edit`, `reef serve`, `reef import` and `reef invite`

The server ([server](server.md)) as it is started ([SPEC §4.13](../../SPEC.md)).
On Cloudflare it is started otherwise: [worker](worker.md).
All four read `reef.toml` in the directory they are run in, or the file
`--config` names. `reef serve` serves a project in each truth
([server](server.md#the-truth-it-serves)). `reef edit` serves one in `files`
truth alone: in a store several people write, each signed in and held to their
roles, and `reef edit` signs nobody in, is an admin of everything and has no
store.

An engine that cannot be set up, as one whose key is not in the environment,
is named, and the server runs without it.

## `reef edit [--config <file>] [--port <number>]`

The project served to this machine alone, at `http://localhost:7341` unless
`--port` says, with no sign-in: whoever uses the machine is an admin. A page
of another site, and one whose name is made to lead here, reach nothing
([server](server.md)). It keeps no comments and no history, which are kept in
a store.

Both servers answer the editor's pages ([editor](editor.md)) where the binary
was built with them, which `just editor` does before `cargo build`. One built
without them says so at `/`, and answers its API as it does with them.

## `reef serve [--config <file>]`

The editor deployed, with sign-in ([sign-in](sign-in.md)) and a store.
`reef.toml` is in git, so what the server is run with is in its environment:

| Variable | What it is |
|---|---|
| `DATABASE_URL` | the store, which holds the translations too in `store` and `hybrid` truth: `sqlite:/data/reef.db`, or `postgres://…` with `backend = "postgres"` in `[store]` |
| `LISTEN` | the address it listens on, `127.0.0.1:8080` unless it or `PORT` is set |
| `PORT` | a port, listened on at every address of the machine |
| `REEF_URL` | the origin people reach the editor at, as `https://translate.example.com` |
| `REEF_KEY` | what links are signed with: 32 characters or more, random, as `openssl rand -hex 32` writes |
| `REEF_OLD_KEYS` | the keys it replaced, with commas between them, whose links still open |
| `REEF_PROJECT` | the project's name in a store that serves several: `default` |
| `TRUSTED_PROXIES` | the proxies in front of it, as addresses and networks with commas between them: `10.0.0.0/8, 192.0.2.1` |
| `FORWARDED_HEADER` | the header they name the client in, `Forwarded` or `X-Forwarded-For`; set with the one above, or neither |

Where `[editor] auth` offers `magic-link`:

| Variable | What it is |
|---|---|
| `MAIL_THROUGH` | what sends it: `smtp`, `postmark`, `resend` or `mailgun` |
| `MAIL_FROM` | whom the mail is from, as `Reef <reef@example.com>` |
| `MAIL_REPLY_TO` | where a reply goes, where that is elsewhere |
| `MAIL_DOMAIN` | the domain its ids are written at, where it is not that of `MAIL_FROM` |
| `SMTP_HOST` | the mail server |
| `SMTP_SECURITY` | how a session is opened: `tls` unless it is set, `starttls` or `none` |
| `SMTP_PORT` | its port, where it is not the usual one: 465, 587 or 25 |
| `SMTP_USERNAME` | who signs in to it, with `SMTP_PASSWORD`, and never over `none` |
| `POSTMARK_TOKEN` | Postmark's token |
| `RESEND_API_KEY` | Resend's key |
| `MAILGUN_API_KEY` | Mailgun's key, with `MAILGUN_DOMAIN`, and `MAILGUN_BASE` outside the United States |

The mail's are `lunarlight-mailer`'s names, and took the place of `REEF_MAIL_…` and
`REEF_SMTP_…`, which are read no more.

Where `[editor] auth` offers a provider ([sign-in](sign-in.md#providers)):

| Variable | What it is |
|---|---|
| `REEF_GITHUB_SECRET` | the secret of the application at GitHub |
| `REEF_GITLAB_SECRET` | the one at GitLab |
| `REEF_FORGEJO_SECRET` | the one at Forgejo |
| `REEF_OIDC_SECRET` | the one at the OpenID provider |

What is missing or cannot be read stops it, and is named without its value.
None of it is an engine's: a `reef.toml` whose engine names `DATABASE_URL`, a
`REEF_…` variable, one of the mail's (`MAIL_…`, `SMTP_…`, `POSTMARK_…`,
`RESEND_…`, `MAILGUN_…`), `PGPASSWORD` or a `POSTGRES_…` one as its `secret` is
refused. So is an engine handed one of the server's secrets under another name,
or a part of one of 8 characters or more, as the password in `DATABASE_URL` is.
Reef knows its own secrets and no other program's, so a server is given an
environment that holds nothing else.

- It speaks plain HTTP. TLS is the proxy's in front of it, and people reach it
  over `https` alone: the session's cookie is sent no other way.
- Behind a proxy that `TRUSTED_PROXIES` does not name it knows no client from
  another, so the limit of the links one client asks for is one for everybody.
  The limit of each address stands. The header is believed of a proxy it names
  alone, whoever else sends it.
- An OpenID provider people sign in at is asked for its endpoints as the server
  starts. One that does not answer stops it, and is named.
- `GET /health` answers `ok` to anybody.
- `SIGTERM` and ctrl-c stop it once the requests under way are answered.
- A sign-in link is mailed after its request is answered, within the time a
  stop leaves. One that is not sent is said on the standard error, without its
  address, and its person asks again.
- One process writes a checkout: two would each hold their own lock of its
  files. In `store` and `hybrid` truth several may serve one store, each with
  its own checkout: the store keeps their edits apart.
- In `store` and `hybrid` truth it serves what the store holds, and says so
  where that is nothing yet: `reef import` or `reef sync` puts the project's
  messages there, while it runs or before.

## `reef import [--config <file>]`

Puts a project's files into the store of `store` truth, which `reef serve` then
serves: its first messages, and later what its code came to need. It has the
store's variables of `reef serve` (`DATABASE_URL`, `REEF_PROJECT`), on the
`container` layer. In `hybrid` truth `reef sync` does it.

- The source language is taken as its files have it, changed messages and
  removed ones too. It is written with the code, and nobody edits it in the
  store. A file that holds no message is passed over, and empties nothing.
- A translation the store does not have is added. One it has otherwise stays as
  the store has it, and is named: somebody may have written it there.
- Where a translation stands comes with it, as its state sidecar and its file
  say, where the store has no record of it yet. A text nothing is recorded of is
  `untracked`.
- A key two branches moved apart is not imported, and is named.

It is run again after the source changed, and before `reef publish` where that
is on the same branch: `reef publish` writes the source language as the store
has it. It exits with 1 where a key is in conflict or a catalog was not
imported, and 2 where it could not start. One that was stopped is finished by
the next.

## The image

`ghcr.io/nightworksio/reef` is `reef serve` for amd64 and arm64, with nothing
else in it, and runs as nobody (65532). The project is mounted at `/project` and
the SQLite store is in `/data`, both of which the server writes.
[`compose.yaml`](../../deploy/compose/compose.yaml) runs it:

```sh
mkdir -m 0700 /srv/reef
PROJECT=/srv/app DATA=/srv/reef REEF_USER="$(id -u):$(id -g)" REEF_URL=https://translate.example.com \
  REEF_KEY="$(openssl rand -hex 32)" docker compose -f deploy/compose/compose.yaml up -d
```

Keep the key: another one, set without the old in `REEF_OLD_KEYS`, ends every
link that was sent. The files of the project belong to whoever `REEF_USER`
names, and so does the directory of the store, or the server cannot write to
them.

Each release's image is signed by the workflow that built it:

```sh
cosign verify ghcr.io/nightworksio/reef:0.1.0 \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity-regexp '^https://github.com/nightworksio/reef/\.github/workflows/image\.yml@refs/tags/v'
```

## `reef invite`

What whoever runs the server does with invites, with the environment
`reef serve` has. It needs no session, and is how the first person gets in
where `reef.toml` names nobody.

- `--name <name>` invites somebody, with `--role <role>` in every language and
  `--locale <tag>=<role>` in one, each as often as there are, for `--days
  <number>` (30). It writes the link to the standard output, this once.
- `--list` lists the invites, the latest first, with whether each stands.
- `--revoke <id>` revokes one.
