# The truth and its records

The detail of SPEC §4.9: how the store keeps its records, how `reef publish`
commits, how `reef sync` keeps the files and the store in step, and how a
state sidecar is written, merged and reconciled.

## The store

A sheet's record of where its translations stand is its sidecar's text, one
record for each sheet, so a write is one conditional write; a store that holds
only small values, as a Durable Object does, keeps it in pieces
(`lunarlight_store::Pieced`).

The editor and its API read and write the store in `store` and `hybrid` truth,
and [server](server.md#the-truth-it-serves) says in which order.
[`reef import`](serve.md#reef-import---config-file) puts a project's first
messages in the store of `store` truth. A Worker does by itself, as its trigger
fires, what these commands do on the `container` layer
([worker](worker.md#the-store-as-the-truth)).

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

`reef publish [--config <file>] [--account <login>]` exports the store of
`store` truth into the catalogs of the repository, as `[publish]` says.

- The store is the one `reef serve` keeps its state in, by the same variables
  (`DATABASE_URL`, `REEF_PROJECT`; [serve](serve.md)), on the `container`
  layer. D1 and a Durable Object are reached by a Worker alone, which publishes
  by itself.
- The repository is `GITHUB_REPOSITORY`, at `GITHUB_API_URL` where that is set,
  asked with `GITHUB_TOKEN`, which needs `contents: write` and
  `pull-requests: write`. No secret of the environment is in what it says.
- `--account` is the login the token is of, by which it finds the pull request
  it opened before. In the Action it is `github-actions[bot]` unless it is
  given; elsewhere, a pull request needs it.
- A catalog the store holds no message of is left as it is, and never emptied.
- A file that says states, as PO and XLIFF do, says of each translation where
  the store has it, also where the file said
  nothing. A new text the store has no record of is `untracked`, and
  not what the text before it was. A format that says none, as JSON, is given
  every text, whatever its state.
- In `files` truth git publishes the catalogs. In `hybrid` truth `reef sync`
  writes them in the checkout, and they are committed as any other change.

## Hybrid truth

`reef sync [--config <file>] [--dry-run]` brings a project's files and its
store together, on the `container` layer. For each catalog in each language it
merges three things by key: the base, which is what both last agreed on, what
the file and its sidecar hold, and what the store holds.

- A change on one side alone is written to the other: a text, a message added
  or taken out, and where a translation stands.
- A message is compared and moves whole: every variant and its description.
  Its record goes with it, and is merged by the same rules. When a record was
  made is no difference.
- A conflict is a message each side changed its own way, one side changed and
  the other took out, or one side changed and the other moved on in the
  workflow: whoever moved it did not see the new text. It is put in the
  conflict queue with what the base, the file and the store hold, and both
  sides stay as they are until someone chooses. The other keys go on. A key a
  sidecar keeps twice, or whose file and record say different states, is put
  there too, as reconciling finds it.
- A move of Reef's own, that a source changed, gives way to a change on the
  other side: whoever reads the message next finds it again. A sync itself
  marks nothing outdated.
- A record that is gone while its message is there was lost, and is written
  again. A file that is gone altogether is said so, and takes no message out of
  the store.
- What a file cannot hold, such as a description in JSON, is left on both
  sides and named. What a file says more than the store, such as a PO comment,
  the store takes.
- A text of the store that nothing is recorded of is `untracked` as it is
  written into a file that says states, and is never approved by being there.
  So is one whose record is of another text, as an edit leaves it that was
  stopped before it wrote its record, in every format.
- The base of a message advances only once both sides hold it.

The exit code is 1 where anything is in conflict, left or not synced, and 2
where the sync could not start. `--dry-run` writes nothing and says the same.

It writes in this order: the store's messages, the store's record, the
catalog, its sidecar, the base, the queue. It may stop between any two, and
the next sync finishes it. Until the base is written, a change that was
carried over is one both sides made alike, and one that was not is still a
change of its side. So the base comes last of the five, and nothing is taken
for agreed that one side has not. A file that says the state the store's record
says is that record's move, so a catalog written without its sidecar yet is no
conflict. The sidecar of a new file comes before the file, as it says which of
its texts are copies of the source. A conflict is found again at each sync, so
the queue comes after. A message somebody edits between the two syncs may be
shown as a conflict; it is not lost. Each write to the store is refused where
the message changed since it was read, and a catalog that changed is left as it
is.

A Worker writes the files of every catalog as one commit, so it takes the steps in
the same order for all of them together: the store of each, then that commit,
then each base and queue. A commit that is not made leaves every base as it was.

**A project is synced on one branch, and what a sync writes is committed
there.** The base says what the files held after the last sync. A checkout
without those changes has the older texts, which are read as newer edits and
written to the store.

A choice (`reef_store::Hybrid::choose`) makes the other side, as it was seen,
the base of the message. Then the side that was chosen is the one that changed
it, and the next sync writes it. A side that changed again since is in conflict
again. A message written anew, or the base taken back, is written to the store
first, where it is still what was seen. A conflict of states is settled as in
`files` truth, by a move in the sidecar. The editor offers
the choice ([editor](editor.md#conflicts)); the CLI does not.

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
