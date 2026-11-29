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
after: [epic-foundation, epic-points, epic-home-and-hardening]
refined: true
risk: high
---

# Seed, measure, submit

## Description

This epic turns the frozen product into a judged entry. Real guides are built with live Ember through the same build API. Unit costs are computed from the trace and the request log. The full source §7 acceptance suite runs as one report. The README, trace export, demo video, and dashboard screenshot are assembled and submitted before the deadline.

## Outcome

The submission reports measured loop behavior and all-in cost without assuming it costs cents, and is filed with hours of buffer (source §5 Wed).

## Requirements

R1 (parent R30): `pnpm seed:live` builds two or three real camera guides via `build_guide` on one shared pool. Hiking/studio views demonstrate differing correction outcomes; a travel-vlog view is added only if evidence supports it. At least one claim is shared and each guide's cost is attributable in the trace. Live evidence and labeled synthetic replay are never conflated.
R2 (parent R29): `pnpm report:efficiency` writes `docs/efficiency.md` from `data/trace.db` and the operational request log. It covers the cost per new guide, per correction, per personalization, per re-rank, and per multi-guide update, the percentage of requests with zero inference, and inference, source acquisition, and infra as separate lines.
R3 (parent R5): Acceptance runs the source §7 map and V1-alignment regressions, plus whole-db replay and SQLite online backup/restore hash parity. Report live gates separately from fixture CI; a skipped live test is not a pass.
R4 (parent R29): README covers the evidence policy, sources/rights/coverage, measured costs, free-access ads-first/optional-affiliate economics and ranking independence. MCP is a V1 weeks 1–4 deliverable. Include reproducible setup, existing MIT/dependency license review, CONTRIBUTING, SECURITY and the sanitized real-usage trace; keep private strategy attachments/raw traces out of publication.
R5 (parent R29): A demo video of 3 minutes or less follows the source's beat timings. A dev.meta.ai usage screenshot for Nov 23 – Dec 2 shows total spend of $10 or less. The repo is public, and the form is submitted by early afternoon PT on Dec 2.

## Done when

- Two or three evidence-backed guides are live, with guide-building spend of $7 or less and total spend/reservations including prior experiments of $10 or less.
- `docs/efficiency.md` and `docs/acceptance-report.md` are generated and committed.
- The submission confirmation is received before 6:00 PM PT on Dec 2.

## Boundaries

- No new product behavior after the freeze. Planned reporting/acceptance tooling, seeding and recording remain in scope; behavior fixes need a regression test.

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements
- test plan — test-strategy-answergraph.md, sections 4–6

## Notes

- Decision (2026-11-28, aligned Nov 29): Seeding (7.1) and the efficiency script (7.2) can run in parallel after hardening. 7.3 waits on the seeded db, points/profile (5.2, leaderboard optional) and polish/accessibility (6.5); live validation remains a separate gate.
