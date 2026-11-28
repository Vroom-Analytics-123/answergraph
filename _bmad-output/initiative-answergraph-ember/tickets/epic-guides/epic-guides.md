---
id: 3
type: epic
title: "A shopper builds a personalized, versioned living guide live"
parent: initiative-answergraph-ember
covers: [R12, R13, R14, R15, R16, R22]
sources:
  - _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md
companions:
  - _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
  - _bmad-output/initiative-answergraph-ember/ux-answergraph/ux-answergraph.md
after: [epic-evidence]
refined: true
risk: high
---

# A shopper builds a personalized living guide

## Description

The build-a-guide flow from the Variant B home: intent, then deterministic clarification, then canonical-guide check, then live assembly (sources and extraction from epic 2, streamed), then a deterministic ranking and render into the shared guide page with buy links. Guides are views over the shared pool, and changing a preference re-ranks without inference.

## Outcome

A shopper gets a guide shaped by their constraints with the evidence shown, and judges watch it assemble live with cost ticking (source §1, demo beat 0:20).

## Requirements

R1 (parent R12): Cameras have at most three fixed clarification questions (budget, primary use, top priority) with tappable, skippable options. The category comes from a deterministic keyword match. An unsupported category gets an honest "cameras only for now" message.
R2 (parent R13): `rank()` per AD-6 filters hard constraints with exclusion reasons, scores with fixed priority weights, breaks ties on `subject_id`, records `ranking@1`, and makes no Ember calls.
R3 (parent R14): `renderGuide()` is a pure function of the log. `guide_version_published` stores inputs and output, every version is retrievable, and the accountability block (reviewer, last reviewed, next review due from the shortest freshness horizon, version, disclosures) renders.
R4 (parent R15): The canonical key is category plus normalized constraints plus locale. A match routes to the existing guide with no build. The same question with different constraints is a personalized view over the same pool with 0 inference.
R5 (parent R16): `/` intent hero leads to clarification chips, then "Assemble my guide", then `/build/:id`, which streams sources read, facts kept or dropped with excerpts, and Ember spend vs $7 over SSE, then lands on the guide.
R6 (parent R13, R14, R22): `/g/:id` shows the pick card, why-it-fits chips tied to constraints, alternatives with scores, the evidence list with states, the accountability block, the disclosure, an outbound buy link (`rel="sponsored noopener"`) to a real vendor page, and a preference switcher (Balanced / Travel / Video / Photos) that re-ranks with 0 Ember calls.

## Constraints

- C1–C3 bind. E2E uses fake Ember fixtures and source snapshots.

## Done when

- The Playwright build flow passes in fake mode, and one live build in 7.1 reuses it unchanged.
- A replay test reproduces every guide version byte-for-byte.
- The demo GIFs for 3.5 and 3.6 show the flow at 390×844.

## Boundaries

- Challenges, verdicts, and propagation belong to epic-verified-edits. This epic renders the Challenge button only in 4.1 (never as a dead control).
- No Variant A gallery and no "For You".

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements
- architecture — architecture-answergraph.md, AD-6, AD-8
- design — ux-answergraph.md and source-ember-plan/ux-variants-mockup.html ("Shared guide page", Variant B)

## Notes

- Decision (2026-11-28): 3.1 and 3.2 are pure and can start Saturday in parallel with epic 2, using fixture pools. The tracer bullet is 3.5, wired end to end on one guide.
- Decision (2026-11-28): A hard constraint whose fact is unknown excludes the candidate with the reason "weight unknown" rather than guessing.
