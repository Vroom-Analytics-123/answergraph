---
id: 1
type: epic
title: "Spend-safe foundation: app, TDD/GIF tooling, event store, and the only Ember client"
parent: initiative-answergraph-ember
covers: [R1, R2, R3, R4, R25]
sources:
  - _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md
companions:
  - _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
  - _bmad-output/initiative-answergraph-ember/test-strategy-answergraph/test-strategy-answergraph.md
after: []
refined: true
risk: medium
---

# Spend-safe foundation

## Description

Everything later stories stand on: a SvelteKit app with CI that enforces red-then-green TDD and produces demo GIFs, the append-only event store, and the single Ember client that traces every call and refuses calls that could breach the budget. The epic ends with the first real Ember call in the trace. That call must come *after* the trace and spend guard exist (source §2, "log every call from the first one").

## Outcome

From the first commit, no Ember token can be spent without being logged and budget-checked, and every PR proves its tests were written first.

## Requirements

R1 (parent R1): `muse-ember-1.0` is the only model id in the repo. A test fails the build if any other model or provider string appears in `src/`.
R2 (parent R2): Every live call writes a trace row (success or failure) before its result is used. `/trace` shows the rows, the totals against $10 and $7, and a one-file export.
R3 (parent R3): The spend guard refuses calls that would exceed their bucket, the $7 envelope, or the $10 total, and any request over 200K input tokens.
R4 (parent R4): The event store is append-only (triggers block UPDATE and DELETE), uses idempotency keys, assigns a monotonic `seq`, writes transactionally, and stores a schema version per event.
R5 (parent R25): A timeout or malformed output (including a schema violation) is retried once and then returns a visible failure. Both attempts are traced.
R6 (C5): CI fails a PR that has no `[red]` commit, whose red tests pass at the red commit, or whose head commit fails any test. `pnpm demo <story>` produces a GIF under 8 MB.

## Constraints

- C2, C3 from the initiative bind here. Fake transport never writes `data/trace.db`.

## Done when

- `pnpm test`, `pnpm e2e`, and the `red-check` CI job are green on `main`.
- `/trace` shows one real Ember call whose cost matches the API's usage fields.
- Every story in this epic has a PR with a GIF and a test table.

## Boundaries

- No product UI beyond `/` (title only) and `/trace`. The intent hero arrives in story 3.5.
- Must not change: AD-2 and AD-4 contracts once 1.2 and 1.3 merge. Later epics depend on them.

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements
- architecture — architecture-answergraph.md, AD-1, AD-2, AD-4
- test plan — test-strategy-answergraph.md, sections 1–4, 6

## Notes

- Decision (2026-11-28): The tracer bullet is 1.3 → 1.4. The trace and spend guard exist before the first real token is spent.
- Decision (2026-11-28): 1.2 and 1.3 can run in parallel after 1.1 (separate directories: `core/` vs `ember/`).
