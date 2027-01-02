# Sign-in

How people sign in to a deployed editor, and what they may do there
([SPEC §4.11](../../SPEC.md)). `reef edit` on this machine signs nobody in.

Sessions, sign-in links, the sign-in at a provider and the check that a request
is the editor's own are `lunarlight-signin`'s. `reef-auth` says who may sign in, and as whom. It is
mounted on the application `reef-server` makes (`Gate::guard`), and puts
whoever signed in beside each request, where the server's handlers read them.

## Who may sign in

`[editor] auth` lists the ways:

- **`magic-link`**: whoever `reef.toml` names asks for a link by email.

  ```toml
  [editor]
  auth = ["magic-link", "invite"]

  [editor.people.ada]
  email = "ada@example.com"
  roles = ["admin"]

  [editor.people.bo]
  email = "bo@example.com"
  locales = { nl = ["reviewer"], de = ["translator"] }
  ```

  The name of the table is the person's id: what a state sidecar records them
  as, so no address is written there. It is up to 64 lower-case letters,
  digits and `-`; `local`, and one that starts with `invite-`, are Reef's own.
  `roles` are held in every language and `locales` in one besides. Whoever
  holds none in a language reads and comments there. With `[workflow]
  open_to = "anyone"` (`"translators"` unless set, and a language's own in
  `[workflow.locale.<tag>]`) they may also make each move that names no role,
  as filling in a missing translation is, but replace none that is there.

- **`invite`**, the preset: whoever holds a link an admin made. It gives a
  name, roles in every language or in some, and the days it stands: 30 unless
  its maker says, 365 at most. It signs its person in as often as they follow
  it, in any browser, until then or until it is revoked, so it is sent to that
  person alone.

- **`passkey`**: whoever signed in another way adds one, and signs in with it
  from then on ([below](#passkeys)). It is offered beside another way and never
  alone, as nobody could add the first.

- **`github`, `gitlab`, `forgejo` and `oidc`**: whoever `reef.toml` names signs
  in at a provider, which says who they are.

## Providers

Each way that asks a provider has a table of its own, and each table a way in
`auth`; one without the other is an error.

```toml
[editor]
auth = ["github", "oidc", "invite"]

[editor.github]
client_id = "the-id-github-shows"

[editor.oidc]
issuer = "https://id.example.com"
client_id = "reef"
name = "Example"
```

| Setting | What it is | Unless it is set |
|---|---|---|
| `client_id` | the id of the application made for the editor there | needed |
| `url` | a forge of one's own, by the root of its pages: `https://git.example.com` | github.com, gitlab.com or codeberg.org |
| `confirms_email` | `true` says that forge has each address confirmed by a mail, and nothing but the project can say so | needed beside `url` |
| `issuer` | the OpenID provider, letter for letter as it names itself, for `oidc` alone | needed |
| `name` | what the sign-in page calls it | GitHub, GitLab or Codeberg, or the host of `url` or `issuer` |

The application is made at the provider with
`https://<the editor>/auth/with/<way>/back` as the address it sends people back
to, such as `https://translate.example.com/auth/with/github/back`. On GitHub it
is an OAuth app. Its secret is in the environment, never in `reef.toml`:

| Way | Secret |
|---|---|
| `github` | `REEF_GITHUB_SECRET` |
| `gitlab` | `REEF_GITLAB_SECRET` |
| `forgejo` | `REEF_FORGEJO_SECRET` |
| `oidc` | `REEF_OIDC_SECRET` |

- **By a verified address alone.** The person is the one of `[editor.people]`
  whose `email` the provider says is verified: the primary address of an account
  at a forge, and the `email` of an ID token whose `email_verified` is true. No
  other address, name or login counts. Nobody is let in who is not named there,
  and no account is made. Whom an invite names has no address, so they follow
  its link.
- **What the provider's word is worth.** A self-hosted GitLab or Forgejo that is
  set up to confirm no address marks each one as verified, so whoever may
  register there could sign in as anybody. So one at a `url` is refused without
  `confirms_email = true`: check first that it sends a mail to confirm each
  address. An OpenID provider may mark an address so too; offer one only where
  whoever runs it is trusted to say whose an address is.
- **Where the address is read.** In the ID token, and where that leaves out
  `email` or `email_verified`, at the provider's UserInfo endpoint, which is asked
  with the access token and believed only of the same `sub`. Both are read from
  the one or from the other, so neither verifies the other's address.
- **What is sent where.** Each sign-in has a state and a PKCE challenge of its
  own, and at an OpenID provider a nonce. It is held to the browser that began
  it by a cookie of that provider, is finished once, and lasts ten minutes. The
  application's secret goes to the host of the provider's token endpoint alone,
  and a forge's token to that of its API, over `https`. The token is used to read
  the account once and is kept nowhere.
- **On one's own network.** Only a provider whose address `reef.toml` writes may
  be at an internal one.
- **An OpenID provider is asked what it says of itself as the server starts.**
  One that does not answer, or names another issuer, stops it. Its keys are
  fetched as they are needed, and again once it changes them; its endpoints are
  read again as the server is started again. A Worker asks as each isolate
  starts, and one that is not answered tries again at the next request: while the
  provider is out of reach, a new isolate serves nobody.
- A GitLab or a Forgejo may be below a path of its host, as
  `https://example.com/gitlab`. A GitHub server has a host of its own.

Whoever is not signed in is sent back to the page to sign in on, which says one
of six things: that nobody may sign in here with that account, whether its
address is not verified or is nobody's here; that the provider did not sign them
in; that the sign-in is over or another browser's; that too many were begun from
where they are; that the provider could not be asked; or that the editor could not. Why is on the standard error of `reef
serve`, without who it was, where whoever runs it can do something about it.

## What a session holds

Who signed in, and nothing of what they may do. Each request looks that up, so
a role taken away in `reef.toml`, a person removed from it, an invite revoked
or run out, and a way no longer offered each hold from the next request on.

A person's session is of their id and their address together. An id given to
somebody else, with another address, hands them no session of whoever had it
before, and leaves that one signed in as nobody.

A session begun at a provider is told from one begun by a link. It ends once
`auth` no longer offers that provider, whatever other way its person has, and
`POST /auth/out/everywhere` ends them all.

A session lasts a week unused and a month in all, unless `idle_days` and
`session_days` in `[editor]` say otherwise.

Sessions, spent links and invites are each project's own in a store that
serves several. Each hour the server removes the sessions, the links and the
sign-ins that are past their time.

## Who invites

- An admin of every language the invite gives a role in: one of every language
  where it gives a role in every language.
- Whom `reef.toml` names. Nobody who was invited invites, or one who was let
  in for a day would let in others for a year.
- With roles they hold themselves, by the workflow: an admin holds `reviewer`
  and `translator`, and no role of the project's own that `admin` does not
  include.

An invite stands only while its maker could still make it. Once `reef.toml`
names them no more, or takes a role from them the invite needs, whoever they
invited is let in no more, or whoever is removed would stay by an invite of
their own. Another admin invites them again.

Whoever runs the server makes, lists and revokes invites from its command line
([`reef invite`](serve.md)), held to none of the three. Such an invite is by
`host`, and stands until its time is up or it is revoked.

A move that needs someone else (`someone_else`) tells people apart by their
id, and an invited person has their own. So an admin who invites themselves
may approve what they wrote as the other. An admin decides who takes part, and
is trusted with that: every invite names who made it. A project that does not
trust its admins so offers no `invite`.

An admin sees and revokes the invites they could have made, each with whether
it `stands`, and whether whoever runs the server made it (`host`), as somebody's
id may be `host` too. The link is shown
once, as the invite is made; the store holds no link.

`GET /auth/me` tells an admin what they may give by an invite (`invites`): the
roles in every language and in each, and the days one stands unless they say
and at most. It is worked out by the rules an invite is made by, and is left
out for whoever may make none, and where the project offers no `invite`. It
promises nothing: `POST /api/invites` decides.

## Passkeys

```toml
[editor]
auth = ["magic-link", "invite", "passkey"]
```

Whoever is signed in adds a passkey on the editor's page "Passkeys", and is asked
there for what unlocks their device. From then on the sign-in page signs them in
by it, and asks for no name: the passkey says whose it is.

- It opens what its person may do, and no more. Who they are and what they hold is
  looked up at each request, as of any session, so one of somebody `reef.toml`
  names no more, or whose invite was revoked or is past its time, signs nobody in.
- It is added within ten minutes of signing in, as an access key is made: whoever
  took over a session would stay by a passkey of theirs.
- Its holder alone sees it: what they call it, when it was added and last used, and
  whether it is on their other devices. One person has 20 at most.
- Removing one signs its person out wherever a passkey signed them in: a session
  does not say which of theirs began it, and one is removed as the device that
  holds it is lost. An access key made in such a session ends with it. Their other
  sessions and keys stay.
- Without `passkey` in `auth`, none signs in and what one began has ended. Those
  that were added are kept, and work again once it is back.
- The device has to verify who is there. It is made for the address of the editor
  (`REEF_URL`), so an editor that moves to another host is one to add them for
  again, and an address that is a number has none: a host offers them at a name,
  or at `localhost`, and says so as it starts otherwise.
- The store keeps the public half of it and no secret: what is in a store signs
  nobody in. What the browser is told of its person is the name the editor shows,
  and a handle that says nothing of them.
- A client begins 20 sign-ins at once and one more every six seconds, as at a
  provider.

Nobody is told by mail that a passkey was added to what is theirs, as nobody is of
an access key.

## What people are called

Whom an invite let in is called what the invite calls them, beside the id Reef
records them by. `GET /auth/me` tells them so (`name`), and the host hands
`reef-server` the lookup (`Gate::names`), so that everybody who may read a
message reads the name of whoever did something to it ([server](server.md)). It
says nothing else of the invite, and is known as long as the store has the
invite, revoked or not. Whoever `reef.toml` names is called by their id.

## Routes

| Route | Who | What it answers |
|---|---|---|
| `GET /auth/ways` | anybody | `ways`, in the order they are offered, and `providers`: what each that is a provider's is called |
| `GET /auth/with/<way>` | anybody | the browser sent to the provider, where the project offers it |
| `GET /auth/with/<way>/back` | the browser that began it | the browser sent to the messages with the session's cookie, or to `/sign-in?refused=…` |
| `GET /auth/me` | whoever is signed in | `id`, `roles`, and `locales` with the roles held in each; `name` for whom an invite let in, `invites` for whoever may make one, `keys` where [assistants are served](mcp.md#over-http), and `passkeys` where they may add one |
| `POST /auth/link` | anybody | takes `email`; 202, whoever the address is of |
| `POST /auth/link/check` | who holds the link | takes `token`; whom it signs in, with nothing spent |
| `POST /auth/link/open` | who holds the link | takes `token`; the session's cookie, once |
| `POST /auth/invite/check` | who holds the link | takes `token`; `name`, `roles`, `locales` and `until` |
| `POST /auth/invite/open` | who holds the link | takes `token`; the session's cookie |
| `POST /auth/passkey` | anybody | what the browser asks a passkey, for `parseRequestOptionsFromJSON()` |
| `POST /auth/passkey/open` | the browser that began it | takes what the passkey answered, as its `toJSON()` writes it; the session's cookie, once |
| `POST /auth/out` | whoever is signed in | the session ended |
| `POST /auth/out/everywhere` | whoever is signed in | every session of theirs ended |
| `GET /api/invites` | whoever is signed in | the invites they may see, the latest first |
| `POST /api/invites` | an admin | takes `name`, `roles`, `locales` and `days`; `invite`, and its `link` |
| `POST /api/invites/revoke` | an admin | takes `id`; the invite as it is then |
| `GET /api/passkeys` | whoever is signed in | their passkeys, the latest first |
| `POST /api/passkeys` | whoever signed in within ten minutes | takes `name`; what the browser makes a passkey by, for `parseCreationOptionsFromJSON()` |
| `POST /api/passkeys/keep` | the browser that began it | takes `name` and `response`, which the browser answered; the passkey as it is listed |
| `POST /api/passkeys/remove` | whoever it is of | takes `id`; it is gone, and what a passkey of theirs began has ended |

A mailed link opens the editor's `/sign-in?token=…`, and an invite its
`/invite#…`, whose token a browser sends to no server. Neither page signs
anybody in as it opens: it asks `check`, shows whom it would sign in, and
sends `open` from its button. So a mail scanner that follows a link spends
none, and nobody works in another's account without having seen whose it is.

Every `POST` is refused from a page of another site (403). An address and a
client are each held to a limit of the links they ask for (429), and a client to
one of the sign-ins it begins at a provider: 20 at once, and then one each 6
seconds. A link is
mailed once `POST /auth/link` was answered, so how long that takes does not say
whether anybody was mailed.

A mailed link opens for as long as the address it was sent to is that of the
person it signs in. Once `reef.toml` gives them another address, or names them no
more, it opens nothing. A link mailed by a Reef from before this rule opens
nothing either, and its person asks for another. Sessions and invites stand.

A store that does not answer signs nobody in: `GET /auth/me` answers 503 then,
where a route of the server answers only that nobody is known (401).

## Errors

Every refusal is a problem document. One of a link that can no longer be used
is the same whatever the reason, and is `lunarlight-signin`'s, as is one of
a limit, of another site and of a session.

### REEF-AUTH-1

Nobody is signed in: the request carries no session, or one of somebody who
may no longer sign in (401).

### REEF-AUTH-2

Not a way to sign in here: `[editor] auth` does not offer it (404).

### REEF-AUTH-3

Not an admin of what the invite opens, or it gives a role its maker does not
hold (403).

### REEF-AUTH-4

Not an invite: it has no name, no role, a role the workflow has not, a language
the project has not, or a time that is not from 1 to 365 days (422).

### REEF-AUTH-5

No such invite, or none that whoever asks may see (404).

### REEF-AUTH-6

The invites could not be read or written: the store did not answer, or holds
one that does not read (503).

### REEF-AUTH-7

Signed in too long ago: an access key outlives the session it is made in, so it
is made within ten minutes of signing in (401).

### REEF-AUTH-8

Not an access key: it has no name or too long a one, a time that is not from 1
to 365 days, or a use its maker may not have, or its maker has as many keys as
one person may (422).
