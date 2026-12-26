# The truth and its records

The detail of SPEC §4.9: how the store keeps its records, how `reef publish`
commits, and how a state sidecar is written, merged and reconciled.

## The store

A sheet's record of where its translations stand is its sidecar's text, one
record for each sheet, so a write is one conditional write; a store that holds
only small values, as a Durable Object does, keeps it in pieces
(`lunarlight_store::Pieced`).

A message's comments and its history are a record each, in every truth
mode, beside its conflict: a list a comment or an event is appended to by
a conditional write ([server](server.md)).

`reef publish` reads each file on the branch and commits only those whose
bytes change, each at the revision it was read at. For a pull request it first
asks whether the base would change at all: where it would not, as once the
last one was merged, nothing is done. Otherwise it makes `[publish] branch`
from the base where it is not there, commits onto it, and keeps one pull
request from it: the one its own account opened before, found by a marker in
its text, is brought up to date, and one is opened where there is none, also
where an earlier run committed and could not open it. Another's pull request
from that branch is never edited, and stops it.

## State sidecars

- A sidecar holds a line per key, a JSON object of `key`, `state`,
  `fingerprint`, `by` (`person:<id>`, `engine:<id>` or `reef`), `author`
  (who wrote the text, where that is not `by`, written as `by` is, or
  `unknown`), `text` (the fingerprint of the text as its catalog reads back,
  written only when a person or an engine saves the text in Reef) and `at`,
  with a blank line between two, in key order. A write rewrites only the
  lines that changed, and a sidecar read and written unchanged is the same
  bytes. Nothing else is in it: a person is the id the editor's sign-in knows
  them by.
- A text written anew is its writer's, and starts again: from `missing`, or
  from `source_changed` where the one it replaces is outdated. It lands where
  moves each its writer's to make reach from there, so a step that needs
  someone else on the way stops it; without a state named, in the first
  state a new translation of theirs may go to that is not `machine`.
  Replacing a translation that is there takes the translator's role, or the
  role of a move into the state it stands in. A move keeps the text and its
  `author`; an engine's proposal and a person's text have none but who
  wrote it.
- A move made in a file and followed keeps who wrote the text, and who made
  it is not known (`by` is left out). A text changed in a catalog outside
  Reef is told by its `text`: it stands where it stood, its `by` is left
  out, and its `author` is `unknown`. A translation found without a record
  lands in `untracked`, which nobody is known to have looked at, its writer
  not known either. Every move keeps an `unknown` author, and gives one to a
  translation whose writer Reef does not know, so a move that needs nobody
  else never makes such a writer known; only a save in Reef does. A record
  an older Reef wrote keeps no `text`: it tells no such change, its writer
  is not known to have written the text there, and a move followed from a
  file onto it makes its author `unknown`.
- There is a translation where its record keeps a text, which it does of a
  text that is not empty alone, whatever state its format reads it in
  (xcstrings reads `new` as `missing`), or, in a record an older Reef wrote,
  where it stands anywhere but `missing`.
- `[workflow] unknown_author` says who such a writer may be. `"nobody"`,
  the default and the `simple` and `standard` presets', lets anyone take a
  step that needs someone else, that writer too, in any workflow, one of a
  project's own with such a step as well: a review gate that refused every
  text from git would stop a files project, and that change is git's to
  review, with the sidecars of a locale in one directory for `CODEOWNERS`.
  `"anyone"`, the `strict` preset's, takes the writer to be possibly the one
  who moves it, and refuses that step while the author is `unknown` or the
  record keeps no `text`, until a person saves the text in Reef, which makes
  it theirs, the same text too, and starts it again as their own.
- Git merges two branches that moved different keys, because a blank line
  keeps their lines apart. With `.reef/state/** merge=union` in
  `.gitattributes`, which `reef init` suggests and never writes, a key both
  branches moved is kept twice, and Reef shows it as a conflict. Without it,
  git's markers stop Reef until the merge is resolved.
- Reconciling a catalog puts the record, the catalog and its source's
  fingerprints together. A translation without a record is recorded as its
  file says, where the file is believed, or else as `[workflow] untracked`.
  One whose source changed moves to `source_changed`. One recorded before its
  source was there takes the source's fingerprint once it is. The record of a
  key the catalog no longer has is pruned, and that is reported.
- PO and XLIFF write states of their own, mapped both ways by a table per
  format, which a catalog may replace (`states`). The record keeps the finer
  workflow state while the file says what that state is written as: PO says
  `reviewed` and `approved` both as not fuzzy. Where the file says something
  else, `[state.authority]` decides per format: `file` (the record follows the
  file, and says so; a move that may be older than a new source nobody was told
  of is then outdated), `sidecar` (the file is put right when the message is
  next written) or `both` (a conflict, for the queue). `both` is the preset
  for PO and XLIFF; a format that writes no state is held by the sidecar.
  `reef doctor` warns where `file` records a move made in the file as a
  coarser state, and where a file is read as a state its workflow lacks.
- The record is reached through a port, so that the store keeps the same
  data. A write names what it saw for each key, every record of one kept twice,
  and is refused whole when someone moved one since. A sidecar Reef cannot read
  is named with its line and left as it is, and no path climbs out of the
  project.
