---
id: 5
type: epic
title: "Contributors earn log-derived points for useful verified contributions"
parent: initiative-answergraph-ember
covers: [R20, R21]
sources:
  - _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md
companions:
  - _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
after: [epic-verified-edits]
refined: true
risk: medium
---

# Points, profile, leaderboard

## Description

Points are karma for verified usefulness, derived from the event log per AD-7. Novelty is checked against the pool, and nothing is stored as a mutable total. The profile and the within-category leaderboard read the same derivation, and the guide page ticks the counter when an edit is accepted.

## Outcome

Contributors see their verified work rewarded the moment it lands, and replaying the log gives the same totals (source §3.4, §7).

## Requirements

R1 (parent R20): `points@1` awards a novel verified claim 10, a correction 25, a pick-changing correction 50, and duplicates/same-origin/unsupported/rejected evidence 0. There is one award per underlying contribution/decision regardless of guide fanout, committed with publication. Totals fold award and revoke events; no mutable totals or upvotes.
R2 (parent R21): `/me` shows points, verified facts, and accepted edits. `/leaderboard` ranks contributors within cameras by points. A pseudonymous contributor id lives in a cookie, and the display name lives in the operational table, not the log.

## Done when

- `points.rs` and `replay.rs` prove the rules, revocations, idempotency, fanout cap and replay equality.
- Accepting a correction ticks the counter live and shows on `/me` and `/leaderboard`.

## Boundaries

- No redemption, giveaways, or rewards UI (roadmap, narrated only).
- Cookie identity is for a controlled demo only. Public contributions need authentication, rate limits and moderation before beta; no leaderboard is presented as fraud-resistant reputation.

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements
- architecture — architecture-answergraph.md, AD-2 (actor), AD-7

## Notes

- Decision (2026-11-28): The leaderboard ships only if 5.1 is merged by Mon 15:00 PT. Otherwise 5.2 drops to the profile counter alone and the leaderboard link is not rendered (source §5 Sun: "Leaderboard only if time permits").
