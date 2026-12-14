# Cruncha: instructions for Gemini and Google Antigravity

This project's instructions are in [CLAUDE.md](CLAUDE.md), which is written for every coding
agent, not only Claude. **Read all of `CLAUDE.md` before you change anything**, and follow it
as if it were this file. It is not inlined here because Antigravity cuts a rules file off at
24,000 bytes, and `CLAUDE.md` is longer than that.

The parts that are easiest to get wrong without reading it:

- Read `docs/adr/` (the index is `docs/adr/README.md`) before proposing an architectural change.
  Accepted ADRs are immutable; only the project owner accepts one.
- Every invariant in `CLAUDE.md` names the test that keeps it. Don't weaken an invariant to make
  a change fit.
- Dependencies must have GPL-3-compatible licences (`CLAUDE.md`, Conventions). Every new source
  file starts with an SPDX header (`GPL-3.0-or-later`).
- `skills/` is the agent-facing spec: update the matching skill in the same change as the
  syntax, tools or semantics it describes. A user-visible change gets a line in
  `docs/CHANGES.md`.
- Keep `CLAUDE.md` current when layout, commands or invariants change. Edit it, not this file:
  this file only points there.
