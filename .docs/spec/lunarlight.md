# The format `lunarlight`

A Lunarlight crate keeps what it says to a person in `messages/`, beside its
manifest. `lunarlight-catalog` reads it, and `lunarlight-toml` changes it.

```toml
[[catalog]]
format = "lunarlight"
path = "crates/*/messages/{locale}.toml"
```

| File | Holds | Reef |
|------|-------|------|
| `catalog.toml` | what every id starts with, `prefix` | reads it |
| `en.toml` | each message, with a note and its arguments | reads it: code is generated from it |
| `nl.toml` | each message, its `state`, and the `source` it was made from | reads and writes it |

- **Key**: the whole id, the prefix and the table's name: `door.kind.shut`.
- **Syntax**: always `mf2`. A message with `.match` is one text.
- **Description**: the note, and a line for what each argument is.
- **State**: `draft` is read as `machine` and `reviewed` as `approved`.
- **Outdated**: `source` is the hash of the English a text was made from. Where
  the English says something else now, the translation is `outdated`, whatever
  its state says. No record is needed for it, so the file is believed
  (`[state.authority]`): were both, each reworded message would be a conflict.

A text that is put gets the hash of the English as Reef read it. One that stays
outdated keeps its own, and a text that nobody gave a state is a draft. A new
message goes where the English has it.

## What the crate would refuse

A crate refuses its whole catalog for one fault of `lunarlight_catalog::check`,
so Reef holds its messages to that as well: in `reef check`, in the editor and
over MCP, and each answer of an engine before it is written. A language model is
told what was wrong, and asked once more.

| Found | Check |
|-------|-------|
| an argument that is not declared, not used, or written as another kind | `placeholders` |
| a text that does not say whose it is, or somebody else's words that nothing introduces | `placeholders` |
| a private argument in a sentence a stranger reads | `placeholders` |
| a retired id that is said again, or whose successor is no message | `syntax` |
| a group the settings name that has no message, and English that is not whole | `syntax` |

Each is as serious as `[checks]` makes its check. What Reef's own checks say of
every `mf2` message is not said twice. An argument is held to the kind the
English declares and not to how it writes it: `{$n}` may be `{$n :integer}` in
another language.

An id that was dropped without being retired is not found: that takes an earlier
version of the catalog.

## The files beside it

A file here is read with others beside it. A format names those
(`Format::beside`), and whoever opens a catalog reads them first and keeps them
with its place (`Place::hold`). One that is missing or does not read is said, and
nothing is written.
