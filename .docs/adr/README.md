# Architecture Decision Records

An ADR records a decision where a reasonable engineer could have chosen
otherwise, with the alternatives and why they lost.
[SPEC.md](../../SPEC.md) says what Reef is, and these say why it is shaped
that way.

1. **An ADR is immutable once Accepted.** To change a decision, write a new ADR
   that supersedes the old one, and link the two both ways.
2. **Numbers are permanent and never reused.**
3. **A pull request that implements a decision names it** in its body.

| # | Decision | Status |
|---|----------|--------|
| [0001](0001-lossless-formats.md) | Catalogs are read and written losslessly, in place | Accepted |
| [0002](0002-layers.md) | Three layers, each serving everything the one before it does | Accepted |
| [0003](0003-truth-modes.md) | Files, a store or both hold the truth, per project | Accepted |
| [0004](0004-nothing-unredacted-leaves.md) | Nothing unredacted reaches an outside engine | Accepted |
