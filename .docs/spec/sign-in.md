# Sign-in

How people sign in to a deployed editor, and what they may do there
([SPEC §4.11](../../SPEC.md)). `reef edit` on this machine signs nobody in.

Sessions, sign-in links and the check that a request is the editor's own are
`lunarlight-signin`'s. `reef-auth` says who may sign in, and as whom. It is
mounted on the application `reef-server` makes (`Gate::guard`), and puts
whoever signed in beside each request, where the server's handlers read them.

## Who may sign in

`[editor] auth` lists the ways. Two are built:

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

`github`, `gitlab`, `forgejo` and `oidc` are refused as the sign-in starts,
until they are built.

## What a session holds

Who signed in, and nothing of what they may do. Each request looks that up, so
a role taken away in `reef.toml`, a person removed from it, an invite revoked
or run out, and a way no longer offered each hold from the next request on.

A person's session is of their id and their address together. An id given to
somebody else, with another address, hands them no session of whoever had it
before, and leaves that one signed in as nobody.

A session lasts a week unused and a month in all, unless `idle_days` and
`session_days` in `[editor]` say otherwise.

Sessions, spent links and invites are each project's own in a store that
serves several.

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
| `GET /auth/ways` | anybody | `ways`, in the order they are offered |
| `GET /auth/me` | whoever is signed in | `id`, `roles`, and `locales` with the roles held in each; `name` for whom an invite let in, and `invites` for whoever may make one |
| `POST /auth/link` | anybody | takes `email`; 202, whoever the address is of |
| `POST /auth/link/check` | who holds the link | takes `token`; whom it signs in, with nothing spent |
| `POST /auth/link/open` | who holds the link | takes `token`; the session's cookie, once |
| `POST /auth/invite/check` | who holds the link | takes `token`; `name`, `roles`, `locales` and `until` |
| `POST /auth/invite/open` | who holds the link | takes `token`; the session's cookie |
| `POST /auth/out` | whoever is signed in | the session ended |
| `POST /auth/out/everywhere` | whoever is signed in | every session of theirs ended |
| `GET /api/invites` | whoever is signed in | the invites they may see, the latest first |
| `POST /api/invites` | an admin | takes `name`, `roles`, `locales` and `days`; `invite`, and its `link` |
| `POST /api/invites/revoke` | an admin | takes `id`; the invite as it is then |

A mailed link opens the editor's `/sign-in?token=…`, and an invite its
`/invite#…`, whose token a browser sends to no server. Neither page signs
anybody in as it opens: it asks `check`, shows whom it would sign in, and
sends `open` from its button. So a mail scanner that follows a link spends
none, and nobody works in another's account without having seen whose it is.

Every `POST` is refused from a page of another site (403). An address and a
client are each held to a limit of the links they ask for (429). A link is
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
