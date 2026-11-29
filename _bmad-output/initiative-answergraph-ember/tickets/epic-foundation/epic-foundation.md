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

Everything later stories stand on: a Rust/Axum core and API, React/Vite UI, CI with red/green evidence and demo GIFs, an append-only event store and the Ember-only DecisionProvider. The first real call comes after the durable trace and reservation guard exist. Architecture AD-1 through AD-4 define the contracts.

## Outcome

No Ember token can be spent without being logged and budget-checked. Every behavioral story PR proves red/green TDD; no-new-behavior exceptions and all actual checks are explicit.

## Requirements

R1 (parent R1): Production inference can select only `muse-ember-1.0` through DecisionProvider. Documentation and coding-agent model names are not application calls.
R2 (parent R2): Every attempt is durably recorded before transport; usage is recorded before consuming output. Operator-only `/trace` exposes totals and a sanitized, usage-reconciled export. Private prompts are never public events.
R3 (parent R3): Atomic worst-case reservations include retries, concurrent calls and prior experiments. Unknown billing retains its reservation until reconciled. Enforce bucket, guide and total caps plus a 200K-input bound and circuit breaker.
R4 (parent R4): AD-2 adds command-level idempotency, expected revisions, monotonic sequence, schema versions, atomic projections and compensating events. Replay uses recorded decisions and explicit evaluation times, never a provider or the current clock.
R5 (parent R25): A timeout or malformed output (including a schema violation) is retried once and then returns a visible failure. Both attempts are traced.
R6 (C5): CI checks red/green evidence for behavior changes and explicit exceptions for docs/refactors/bootstrap. Environmental errors do not prove red. Every successful story PR embeds an inspected GIF and lists every new/changed test and actual suite result.

## Constraints

- C2, C3 from the initiative bind here. Fake transport never writes `data/trace.db`.

## Done when

- `pnpm test`, `pnpm e2e`, and the `red-check` CI job are green on `main`.
- Operator `/trace` shows the approved validation run's real attempts with usage reconciled or uncertain reservations retained; prior account spend is included in caps.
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
- Decision (2026-11-28): 1.2 and 1.3 can run in parallel after 1.1 (`crates/core/` vs `crates/providers/`); agree on shared types before concurrent edits.
