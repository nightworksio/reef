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

A file here is read with others beside it. A format names those
(`Format::beside`), and whoever opens a catalog reads them first and keeps them
with its place (`Place::hold`). One that is missing or does not read is said, and
nothing is written.
