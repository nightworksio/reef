# Reef

**Translations for apps and web apps, in the files you already have.** Reef
reads and writes your catalogs in place (Laravel, i18next/vue-i18n, PO,
XLIFF, Android, iOS, ARB, Markdown, store listings), reads your code to know
which strings are used and how, translates with any engine (your own LLM key,
DeepL, LibreTranslate offline, or people), and runs a gate so nothing broken
ships.

Every part is configurable: where the truth lives (git, a database, or
both), which engine handles which locale, how much context it gets, and which
states a string goes through. It runs as a CLI/Action, on Workers, or as a
container, the way Herald does. Translators get an editor, locally or deployed.

> **Status: in development.** [SPEC.md](SPEC.md) is the design, and
> [TODO.md](TODO.md) is the work, split per agent.

## `reef doctor`

`reef doctor` reads `reef.toml` and says what is wrong with it, each mistake
at its line with the fix, which of its catalogs lead to no file of the source
language, and what it asks for that the layer Reef runs on
cannot serve (`--layer actions|serverless|container`, the config's `layer`
where not given), with the first layer that serves it. `--format` writes the
report as `text`, `json`, `github`, `markdown` or `sarif`. It exits 1 when
anything failed.

## The editor, deployed

As a container beside a checkout, with SQLite or Postgres:
[`reef serve`](.docs/spec/serve.md). Or on Cloudflare Workers, over a branch of
the repository, with D1 or a Durable Object: [the Worker](.docs/spec/worker.md),
which serves `files` truth alone for now.

## The GitHub Action

The Action builds `reef` from its own checkout, with Lunarlight beside it at
the commit `.github/action/lunarlight.sha` pins (or `lunarlight-ref`, a full
SHA), and runs one command on the project:

```yaml
permissions:
  contents: read
steps:
  - uses: actions/checkout@<sha>
    with:
      persist-credentials: false
  - uses: nightworksio/reef@<sha>
    with:
      command: doctor # check (the gate, the default), doctor or translate
```

- `command: check` runs `reef check --format=github`, so each failed check is
  an annotation on the run. It holds every translation to its source, and the
  code to the keys, asks no service anything, and exits 1 where a check set to
  `error` failed.
- `command: doctor` runs `reef doctor --format=github`, with `layer` as
  `--layer`.
- `command: translate` runs `reef translate` with `locales`, `engine` and
  `level`. With `pull-request: true`, the default, it passes `--pull-request
  --branch=<branch>` and the `token` as `GITHUB_TOKEN`, so that what it
  translated becomes a pull request from `branch` (`reef/translate`). That
  runs only in a job a `push`, a `schedule` or `workflow_dispatch` starts,
  which needs `contents: write` and `pull-requests: write`. With
  `pull-request: false`, what it wrote stays in the working tree, and reef
  is handed no token. A later run adds to the pull request that is open. The
  engines' keys are given to the step as environment variables, under the
  names `reef.toml` gives them.

Every input is checked before anything is built, and a refusal is the
`refused` output. `binary` and `version` name the `reef` the Action put on
the job's `PATH`.

## Licence

Apache-2.0. See [LICENSE](LICENSE).
