---
id: 2
type: epic
title: "Curated camera sources become excerpt-validated typed facts with evidence states"
parent: initiative-answergraph-ember
covers: [R6, R7, R8, R9, R10, R11, R26, R32]
sources:
  - _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md
companions:
  - _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
after: [epic-foundation]
refined: true
risk: high
---

# Curated sources become verified typed facts

## Description

The source acquisition layer plus the extraction worker. Real documents from a curated camera registry are fetched safely, hashed, and cached. Ember proposes typed atomic facts with excerpts. Deterministic code validates schema, units, qualifiers, and excerpts, deduplicates against the shared pool, and derives each fact's evidence state from claim-type authority.

## Outcome

The pool holds only facts a reader can trace to an exact excerpt in a real, hashed document, so everything downstream (ranking, verdicts, points) rests on checkable evidence.

## Requirements

R1 (parent R6): A bounded registry in `crates/sources/` records manufacturer, independent test and dated retailer sources, publisher, origin cluster and retention/reuse rights. Disclose coverage gaps rather than inventing coverage.
R2 (parent R6): Retrieve per AD-9: allowlisted public destinations, DNS/IP validation at each redirect, size/time/decompression limits, robots compliance and rights-aware caching. Record `snapshot_retrieved` provenance and preserve permitted locators/excerpts.
R3 (parent R7, R9, R32): Parse supported structured sources first; send only unstructured gaps to Ember. AD-3 distinguishes immutable claims, selected assertions and support/refute/context edges. Normalize units and variant qualifiers; retailer/time/currency/condition-specific offers are not global product facts.
R4 (parent R8): A fact is appended only if its excerpt appears in the stored source text (whitespace, case, and quote-insensitive) and its value appears in that excerpt in some unit form.
R5 (parent R11, R26): Parser/provider proposals pass the same validation and policy before core-owned `claim_observed`/`evidence_linked` events. An unchanged document and extraction-policy version reuses recorded results with zero calls. Untrusted text cannot grant tools, publish decisions or set points.
R6 (parent R10): State follows claim-type authority and origin-cluster independence, not domain count. Qualifier variants are not disputes. Freshness is a separate current/stale/unknown status; an expired offer does not invalidate a spec.

## Constraints

- C1–C3 bind. Fixtures contain only permitted excerpts or clearly labeled synthetic documents. Live tests are separately gated Rust tests; full external documents and raw traces are not committed.

## Done when

- Allowed registry sources are live-checked and their rights, hashes and permitted evidence recorded; blocked sources are reported and unsupported coverage is narrowed.
- A real unstructured evidence gap yields schema-valid, excerpt-validated claims (approved live run, ≤ $0.01); a fully covered structured document makes zero model calls.
- `/products/:subjectId` shows every fact with its state, excerpt, and source link.

## Boundaries

- No discovery and no web search. Registry only, disclosed in the README.
- Ranking and guides belong to epic-guides. This epic only exposes pool queries.

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements
- architecture — architecture-answergraph.md, AD-3, AD-4, AD-5

## Notes

- Decision (2026-11-28): The tracer bullet is 2.1 → 2.4 on a single document (Sony spec page) before broadening to the whole registry.
- Decision (2026-11-28): 2.2 and 2.3 are pure functions with no dependency on 2.1 and can run in parallel with it.
- Open question: story 2.1 must find a real correction under matching product/qualifier scopes. With/without battery or lens is not a valid contradiction. A genuine dated offer change can demonstrate budget eligibility instead, labeled as an update rather than a false historical claim. Synthetic replay is separate and explicitly labeled; never stage a fabricated real correction.
