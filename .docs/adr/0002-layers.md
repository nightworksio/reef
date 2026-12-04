# ADR-0002: Three layers, each serving everything the one before it does

**Status:** Accepted
**Date:** 2026-12-04

## Context

A small project wants a command in CI and nothing to host. A team wants an
editor that translators can open. Some features, such as screenshots, need a
machine that can run a browser.

## Decision

1. Reef runs as a CLI or Action, on Cloudflare Workers, or as a container
   (SPEC 3). It is the same tool in each.
2. Each layer serves everything the one before it does, and adds to it.
3. `reef doctor --layer` names every feature `reef.toml` asks for that the
   layer cannot serve, and the first layer that does.
4. The crates the Worker runs are core crates: they reach no async runtime and
   build for wasm32. `reef-arch` and CI hold this (SPEC 4.1).

## Alternatives

**A server only.** It lost because checking a pull request would then need a
host, a database and someone to run them.

**A CLI only.** It lost because translators who do not write code could not
take part.

**Each layer with its own features.** It lost because moving up a layer could
then take something away.

## Consequences

Code the Worker runs reaches the network, the store and the clock through
ports, and each host supplies its own. That is more wiring than a server that
calls tokio where it likes.
