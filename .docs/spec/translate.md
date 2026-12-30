# `reef translate`

What the command of [SPEC §4.13](../../SPEC.md) does, and its options.

`reef translate` asks each message that has no translation (and, with
`--outdated`, each whose source changed since) of its route, validates
what comes back, and writes what passed: into its catalog, touching no other
message, with its state in the sidecar and the pair in the memory. A
proposal is held to what `reef check` holds a translation to, the glossary and
the style guide among them, also where the memory or the cache had it. One that
fails a check is reported and never written; one for people waits for them. `reef_engines::project` does the work, on the files port, so
the Worker can run it too. Options, with their presets:

- `--config <file>`: `reef.toml`, from the project's root.
- `--locale de,nl` (repeatable): every language of `locales`.
- `--engine <id>`: the route of `[route]`. `tm-exact` and `human` name the
  memory and people.
- `--level 0-3`: the level of `[context]`. Level 2 or more scans the code.
- `--outdated`: off; only missing translations are asked for.
- `--dry-run`: off; says what would be asked, and asks and writes nothing. It
  reads the checkout alone, and not what an earlier run left on a branch.
- `--into files|branch|pull`: `files`, in place. `branch` and `pull` commit
  through `lunarlight-forge` to a branch (`--branch`, preset
  `reef/translate-<12 of GITHUB_SHA>`) made at the checked-out commit, and
  `pull` opens a pull request into `--base` (preset `GITHUB_REF_NAME`). Each
  file is compared with what the branch holds first, and the request's text
  passes the redactor. `--pull-request`, as the Action writes it, is
  `--into pull`.
- A branch that is there is gone on from where it has an open pull request of
  Reef's into that base, told by a marker in its text. The forge first merges
  the base into it, and the run reads each file the request changes as the
  branch has it: what is translated there is not asked for again, and what
  somebody changed there stays. Then it adds its commit, and gives the request
  its new text. A branch that conflicts with the base stops the run before
  anything is asked.
- A branch whose pull request of Reef's was merged is used again where the
  checked-out commit holds all of it. It is never moved by force, so one that
  was squashed is removed first, which GitHub does by itself where the
  repository deletes merged branches. Any other branch that is there is left as
  it is, and stops the run.
- An engine's key is never a forge's or a runner's token: its variable is
  not one `reef_config::is_reserved` names, and its value is none of
  `GITHUB_TOKEN`, `GH_TOKEN`, `GH_ENTERPRISE_TOKEN`,
  `GITHUB_ENTERPRISE_TOKEN`, `ACTIONS_ID_TOKEN_REQUEST_TOKEN`,
  `ACTIONS_RUNTIME_TOKEN` or the token a branch is made with, each of which
  is also redacted. Engines see only the variables they name.
- A file changed since it was read is left as it is, and named. So is a
  `[[catalog]]` that leads to no file of the source language, of which nothing
  is translated.

The report is `lunarlight-doctor`'s: lines, and annotations in the Action.
The exit code is 1 where a translation failed or was not kept.
