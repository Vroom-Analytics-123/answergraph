---
id: 7
type: epic
title: "Real guides seeded inside the envelope, efficiency measured, acceptance suite green, entry submitted"
parent: initiative-answergraph-ember
covers: [R5, R29, R30]
sources:
  - _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md
companions:
  - _bmad-output/initiative-answergraph-ember/test-strategy-answergraph/test-strategy-answergraph.md
after: [epic-home-and-hardening]
refined: true
risk: high
---

# Seed, measure, submit

## Description

This epic turns the frozen product into a judged entry. Real guides are built with live Ember through the same build API. Unit costs are computed from the trace and the request log. The full source §7 acceptance suite runs as one report. The README, trace export, demo video, and dashboard screenshot are assembled and submitted before the deadline.

## Outcome

The submission proves with measured numbers, not claims, that the loop works and costs cents, and it is filed with hours of buffer (source §5 Wed).

## Requirements

R1 (parent R30): `pnpm seed:live` builds at least three real camera guides on one shared pool through `/api/guides`: hiking under $1,000 with video and a 500 g limit, studio with image quality first, and travel vlog under $800. At least one fact is used by two guides, and each guide's Ember cost is attributable in the trace.
R2 (parent R29): `pnpm report:efficiency` writes `docs/efficiency.md` from `data/trace.db` and the operational request log. It covers the cost per new guide, per correction, per personalization, per re-rank, and per multi-guide update, the percentage of requests with zero inference, and inference, source acquisition, and infra as separate lines.
R3 (parent R5): `pnpm test:acceptance` runs every source §7 test (the test-strategy map) plus a whole-database replay equality check on the seeded db, and writes `docs/acceptance-report.md`.
R4 (parent R29): The README covers what AnswerGraph is, how Ember is used (extraction, evaluation, Ask, with prompts linked), the evidence policy, supported sources and their limits, the efficiency table (generated), the affiliate model and ranking independence, and the roadmap (redemption, giveaways, MCP surfaces) stated as roadmap. `submission/trace.jsonl` is exported.
R5 (parent R29): A demo video of 3 minutes or less follows the source's beat timings. A dev.meta.ai usage screenshot for Nov 23 – Dec 2 shows total spend of $10 or less. The repo is public, and the form is submitted by early afternoon PT on Dec 2.

## Done when

- Seeded guides are live, with guide-building spend of $7 or less (expected under $1).
- `docs/efficiency.md` and `docs/acceptance-report.md` are generated and committed.
- The submission confirmation is received before 6:00 PM PT on Dec 2.

## Boundaries

- No new features (source §5 Tue: "No new features after this day"). Fixes only, each with a regression test.

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements
- test plan — test-strategy-answergraph.md, sections 5–6

## Notes

- Decision (2026-11-28): The seeding (7.1) and the efficiency script (7.2) can run in parallel. 7.3 waits on 7.1's seeded db.
