---
id: 4
type: epic
title: "Challenges get an Ember verdict, a deterministic decision, and propagate to every dependent guide"
parent: initiative-answergraph-ember
covers: [R17, R18, R19, R27, R31]
sources:
  - _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md
companions:
  - _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
after: [epic-guides]
refined: true
risk: high
---

# Verified edits and propagation

## Description

The verification loop is the bet (HTML §1: "If this loop is weak, it's just another guides app"). A user challenges one fact with an evidence URL. The challenger's evidence is retrieved and extracted with epic 2's pipeline. Ember judges whether it warrants change. The pure publish policy decides. An accepted correction supersedes the fact in the shared pool, and every guide in the dependency index re-ranks and publishes version+1. The pick changes only where the ranking flips.

## Outcome

Judges watch one real correction update two guides with different outcomes and zero extra inference, with the old versions still open (demo beat 1:30).

## Requirements

R1 (parent R17, R31): The operator-demo Challenge control takes an allowlisted evidence URL and optional public explanation through AD-8 `propose_challenge`, with typed status, idempotency and expected revision. It cannot publish directly; anonymous public users cannot mutate.
R2 (parent R17): Retrieve and deterministically parse challenger evidence before extracting gaps. DecisionProvider returns the strict warrants_change/insufficient_evidence schema; no recommendation field. Core appends sanitized `provider_verdict_recorded`. Failure is visible with bounded retry and no fabricated verdict.
R3 (parent R18): Policy returns accepted, unsupported, disputed or abstained with `policy@1`. Only credible unresolved conflicting evidence is Disputed; abstention alone does not discredit a claim. High-impact compatibility/safety changes require human review. Unsupported leaves established facts and versions untouched.
R4 (parent R19): Revision-checked publication updates the assertion, evaluates cited and category/predicate dependencies (including newly eligible products), and records version+1 for material changes or a no-change reason. All writes are atomic with zero extra inference; old observations and guide versions remain renderable.
R5 (parent R27): `/g/:id/history` lists versions with pick, contributor, Ember reasoning, `ranking@` and `policy@`, and a fact diff. Each archived version renders exactly as published.

## Constraints

- C1–C3 bind. The resolution of the initiative's Source conflict (abstention vs Disputed) must be confirmed before 4.3.

## Done when

- `one-correction-two-outcomes.e2e.ts` passes: the hiking guide's pick changes while the studio guide keeps its pick, both versions bump, and the Ember call count during propagation is 0.
- `publish_policy.rs` covers all four decisions and the unsupported, mere-abstention and high-impact cases.
- One gated live evaluation runs at ≤ $0.01.

## Boundaries

- Points awarding belongs to epic-points. This epic creates the revision-checked publication transaction; story 5.1 adds ledger writes to that same transaction, not a later subscriber.
- Challenger evidence from arbitrary domains is out of scope (allowlist only, disclosed).

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements and Notes (Source conflict)
- architecture — architecture-answergraph.md, AD-4, AD-5, AD-6
- design — ux-answergraph.md, version-bump moment

## Notes

- Decision (2026-11-28): The tracer bullet is 4.1 → 4.4 on the real correction scenario found in 2.1.
- Unknown: the confirmed rule for abstention with qualifying evidence gates 4.3 (copied to its `unknown`).
