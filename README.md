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

## Licence

Apache-2.0. See [LICENSE](LICENSE).
