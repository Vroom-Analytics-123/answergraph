---
id: 4
type: epic
title: "Challenges get an Ember verdict, a deterministic decision, and propagate to every dependent guide"
parent: initiative-answergraph-ember
covers: [R17, R18, R19, R27]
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

R1 (parent R17): The Challenge control on each evidence fact takes an evidence URL (registry-allowlisted hosts only, disclosed in the form) and an optional explanation, and appends `challenge_submitted` idempotently.
R2 (parent R17): The evaluation worker retrieves and extracts the challenger's evidence, then calls Ember with the claim, the existing evidence excerpts, and the new excerpts. The verdict schema is `{warrants_change, reasoning}` or `{insufficient_evidence: true, reasoning}`, extra fields (such as a recommendation) are rejected, and the result is appended as `ember_verdict_recorded`. Failures stay visible and can be retried.
R3 (parent R18): `decide()` per AD-5 returns accepted, unsupported, disputed, or abstained, and is appended as `decision_made` with `policy@1`. Unsupported leaves the fact, its state, and every guide unchanged. Disputed shows on the fact while picks stay unchanged.
R4 (parent R19): On accept, the dependency index finds affected guides. Each re-ranks and publishes version+1 with zero Ember calls, the pick changes only where the ranking flips, and prior versions stay renderable.
R5 (parent R27): `/g/:id/history` lists versions with pick, contributor, Ember reasoning, `ranking@` and `policy@`, and a fact diff. Each archived version renders exactly as published.

## Constraints

- C1–C3 bind. The resolution of the initiative's Source conflict (abstention vs Disputed) must be confirmed before 4.3.

## Done when

- `one-correction-two-outcomes.e2e.ts` passes: the hiking guide's pick changes while the studio guide keeps its pick, both versions bump, and the Ember call count during propagation is 0.
- `publish-policy.test.ts` covers all four decisions, and the unsupported case leaves state untouched.
- One gated live evaluation runs at ≤ $0.01.

## Boundaries

- Points awarding belongs to epic-points. This epic emits `decision_made`, which points consume.
- Challenger evidence from arbitrary domains is out of scope (allowlist only, disclosed).

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements and Notes (Source conflict)
- architecture — architecture-answergraph.md, AD-4, AD-5, AD-6
- design — ux-answergraph.md, version-bump moment

## Notes

- Decision (2026-11-28): The tracer bullet is 4.1 → 4.4 on the real correction scenario found in 2.1.
- Unknown: the confirmed rule for abstention with qualifying evidence gates 4.3 (copied to its `unknown`).
