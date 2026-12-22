# AGENTS.md — reef

Read [SPEC.md](SPEC.md), then take your package from [TODO.md](TODO.md).

## What this repo is

A Rust tool that makes translating apps easy: lossless catalog formats,
code-aware scanning, checks, every kind of engine, configurable context,
workflow and storage, in three layers (CLI/Action, Workers, container), with
a Leptos editor. Built on Lunarlight (`../lunarlight`). Herald
(`../herald`) is the model for layers, stores, the server split and the
Action.

## The rules you cannot break

1. **Lossless.** Reading and writing an unchanged catalog gives the same
   bytes. A write touches only the messages that changed.
2. **Nothing unredacted leaves.** Everything sent to an outside engine
   passes `lunarlight-redact`. All HTTP goes through `lunarlight-egress`.
3. **Never write an invalid translation as if it were fine.** Engine
   output is validated (placeholders, plurals, syntax). A failure is a check
   result.
4. **No silent overwrite.** A sync conflict goes to the conflict queue.
5. **Configurable, with presets.** Every behaviour is a setting with a
   sensible preset. `reef doctor` names what the current layer can't serve.
6. Lunarlight's code rules: no `unsafe`, no `unwrap`/`expect`/`panic!`/`todo!`
   outside tests, no `#[allow]` in `src/`. Core crates build for wasm32.
7. Reef and Lunarlight are built in tandem. What belongs in Lunarlight is
   never built here, and a gap is closed on Lunarlight's side: ask for it,
   then use it. [LUNARLIGHT-ADDITIONS.md](LUNARLIGHT-ADDITIONS.md) lists
   what is asked for.

## Agent definitions

The agents named in TODO.md are in [`agents/`](agents/). Install them once
with `mkdir -p .claude/agents && cp agents/*.md .claude/agents/`.

## Before you open a PR

`just ci`. Tick your box in TODO.md. One package per PR, in its own worktree.
