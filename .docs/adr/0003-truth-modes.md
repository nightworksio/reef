# ADR-0003: Files, a store or both hold the truth, per project

**Status:** Accepted
**Date:** 2026-12-04

## Context

Catalog files in git are reviewed with the code and need no server. An editor
used by many translators at once works better over a database. Projects differ
in which of the two they can accept as final.

## Decision

1. `truth` in `reef.toml` is `files`, `store` or `hybrid` (SPEC 4.9).
2. With `files`, the store holds drafts and reviews, and an accepted change
   becomes a commit or a pull request.
3. With `store`, files are exported from it.
4. With `hybrid`, sync is a three-way merge per key, over the base fingerprint,
   the file's value and the store's value.
5. A conflict goes to the conflict queue. Neither side is overwritten silently.

## Alternatives

**Files only.** It is the simplest. It lost as the only
mode because a project whose translators never touch git would wait on a commit
for every change.

**A store only.** It lost because a vendor's database owning your strings is
what Reef is an alternative to.

**The last write wins.** It lost because the loser's work disappears without
anyone being told.

## Consequences

The merge is tested by property: merging three equal values gives that value,
and a change that conflicts with nothing is never lost (TODO R4.3).
