# ADR-0001: Catalogs are read and written losslessly, in place

**Status:** Accepted
**Date:** 2026-12-04

## Context

Reef works on the translation files an app already has. They are edited by
people and reviewed in diffs, and they carry comments, key order, quoting and
blank lines that mean something to their owners.

## Decision

1. Every format is parsed into a concrete syntax tree that keeps its trivia:
   comments, whitespace, quoting and key order.
2. Reading a catalog and writing it unchanged gives the same bytes.
3. A write touches only the messages that changed.
4. Each format proves 2 with a golden corpus of real files (TODO R1.2).

## Alternatives

**Parse to a map and print it.** It is far less code. It lost because the first
write reformats the whole file, and the diff that shows one new translation
shows a thousand other lines.

**A Reef format, with import and export.** It lost because it asks for a
migration before Reef is any use, and leaves two copies to keep in step.

## Consequences

A format costs more to write, and a library that parses into values cannot be
used for one. In return, any diff Reef makes is the change it was asked for.
