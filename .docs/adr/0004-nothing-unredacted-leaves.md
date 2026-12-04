# ADR-0004: Nothing unredacted reaches an outside engine

**Status:** Accepted
**Date:** 2026-12-04

## Context

Reef sends source text and, from context level 2, code around it to engines run
by other companies. Source code holds credentials more often than its owners
think, and a request that has left cannot be taken back.

## Decision

1. Everything sent to an outside engine passes `lunarlight-redact` first.
2. Every HTTP request goes through `lunarlight-egress`.
3. No crate names an HTTP client of its own. `reef-arch` refuses one, so there
   is one way out and one place to check it.

## Alternatives

**Each engine redacts its own requests.** It lost because the engine that
forgets looks exactly like the one that does not.

**Send code only when asked.** Context levels are configurable, but as the only
protection this lost: the default level sends code, and a project that keeps it
must still not leak.

## Consequences

A redactor can hide text a translation needed. The engine's answer is validated
all the same, so a placeholder that went missing is a failed check and not a
broken translation.
