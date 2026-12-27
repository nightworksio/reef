# `reef edit`, `reef serve` and `reef invite`

The server ([server](server.md)) as it is started ([SPEC §4.13](../../SPEC.md)).
All three read `reef.toml` in the directory they are run in, or the file
`--config` names. A project whose truth is in the store is refused, until the
API serves one.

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
| `DATABASE_URL` | the store: `sqlite:/data/reef.db`, or `postgres://…` with `backend = "postgres"` in `[store]` |
| `LISTEN` | the address it listens on, `127.0.0.1:8080` unless it or `PORT` is set |
| `PORT` | a port, listened on at every address of the machine |
| `REEF_URL` | the origin people reach the editor at, as `https://translate.example.com` |
| `REEF_KEY` | what links are signed with: 32 characters or more, random, as `openssl rand -hex 32` writes |
| `REEF_OLD_KEYS` | the keys it replaced, with commas between them, whose links still open |
| `REEF_PROJECT` | the project's name in a store that serves several: `default` |

Where `[editor] auth` offers `magic-link`:

| Variable | What it is |
|---|---|
| `REEF_MAIL_FROM` | whom the mail is from, as `Reef <reef@example.com>` |
| `REEF_MAIL_API` | the provider whose API sends it, `postmark` or `resend`, with its key in `REEF_MAIL_KEY` |
| `REEF_SMTP_HOST` | or else the mail server |
| `REEF_SMTP_PORT` | its port, where it is not the usual one of `REEF_SMTP_TLS` |
| `REEF_SMTP_TLS` | how a session is opened: `starttls`, `tls` or `plain` |
| `REEF_SMTP_USER` | who signs in to it, with `REEF_SMTP_PASSWORD` |

What is missing or cannot be read stops it, and is named without its value.
None of it is an engine's: a `reef.toml` whose engine names `DATABASE_URL`, a
`REEF_…` variable, `PGPASSWORD` or a `POSTGRES_…` one as its `secret` is
refused. So is an engine handed one of the server's secrets under another name,
or a part of one of 8 characters or more, as the password in `DATABASE_URL` is.
Reef knows its own secrets and no other program's, so a server is given an
environment that holds nothing else.

- It speaks plain HTTP. TLS is the proxy's in front of it, and people reach it
  over `https` alone: the session's cookie is sent no other way.
- Behind a proxy it knows no client from another, so the limit of the links
  one client asks for is one for everybody. The limit of each address stands.
- `GET /health` answers `ok` to anybody.
- `SIGTERM` and ctrl-c stop it once the requests under way are answered.
- A sign-in link is mailed after its request is answered. One whose process
  stops meanwhile is not sent, and its person asks again.
- One process writes a checkout: two would each hold their own lock of its
  files.

## `reef invite`

What whoever runs the server does with invites, with the environment
`reef serve` has. It needs no session, and is how the first person gets in
where `reef.toml` names nobody.

- `--name <name>` invites somebody, with `--role <role>` in every language and
  `--locale <tag>=<role>` in one, each as often as there are, for `--days
  <number>` (30). It writes the link to the standard output, this once.
- `--list` lists the invites, the latest first, with whether each stands.
- `--revoke <id>` revokes one.
