---
id: 2
type: epic
title: "Curated camera sources become excerpt-validated typed facts with evidence states"
parent: initiative-answergraph-ember
covers: [R6, R7, R8, R9, R10, R11, R26]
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

R1 (parent R6): A registry (`src/lib/sources/registry.cameras.json`) lists 5–6 real cameras. Each has a manufacturer spec page, at least one independent review or test, and one dated retailer listing. Each entry carries a domain tag (manufacturer / independent_lab / retailer).
R2 (parent R6): The retriever fetches only allowlisted registry hosts, re-checks resolved IPs (no private, loopback, or link-local addresses, including after redirects), caps size at 2 MB, strips HTML to text, and records URL, timestamp, sha256, bytes, and fetch time as `source_retrieved`. A cache hit makes no network call.
R3 (parent R7, R9): Facts follow AD-3. Predicates come from a closed camera vocabulary, a compound or multi-valued fact is rejected, units are normalized to canonical units, and qualifiers are part of fact identity.
R4 (parent R8): A fact is appended only if its excerpt appears in the stored source text (whitespace, case, and quote-insensitive) and its value appears in that excerpt in some unit form.
R5 (parent R11, R26): The extraction worker sends untrusted text as data, validates every proposed fact, appends `fact_added`, or a corroboration for an existing identity from an independent source, and drops duplicates. Re-running an unchanged document (same hash) makes no Ember call. Document content cannot emit any event other than validated facts.
R6 (parent R10): Evidence state is a pure function of the log per AD-5: authority by claim type, independence by domain and content hash, qualifier variants not Disputed, and a qualifying conflict marked Disputed.

## Constraints

- C1–C3 bind. Tests use stored snapshots of the real registry documents (`tests/fixtures/sources/`). Live fetch and live Ember run only in the gated `*.live.test.ts`.

## Done when

- Every registry URL fetches live once (gated test) and its snapshot is committed.
- The extraction of one real document lands schema-valid, excerpt-validated facts (gated live test, ≤ $0.01).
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
- Open question: the demo's "one correction, two outcomes" needs a **real** contradiction, for example a lab-measured or retailer weight that differs from the manufacturer spec (often with vs without battery or lens), which flips a hiking pick at a 500 g limit. Story 2.1 must find one while curating the registry. If none exists, the demo uses a real price change instead (a dated retailer listing vs an older one) against a budget limit. Anish waits on this choice before 4.4.
