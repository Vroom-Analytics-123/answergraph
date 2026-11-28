---
id: 6
type: epic
title: "Finished-product home, grounded Ask, visible failure states, and no dead controls"
parent: initiative-answergraph-ember
covers: [R23, R24, R25, R26, R28]
sources:
  - _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md
companions:
  - _bmad-output/initiative-answergraph-ember/ux-answergraph/ux-answergraph.md
after: [epic-verified-edits]
refined: true
risk: medium
---

# Home, Ask, hardening, polish

## Description

This epic turns a working loop into a finished consumer product (source §8 "Finished-product bar"). The Variant B home streams real changes. Ask this guide answers only from cited facts. Every failure and empty state is visible. A crawler proves that every control does something. The last story is the polish pass. Behavior scope freezes at the end of Mon Nov 30, and Tuesday is polish only.

## Outcome

Nothing a judge can tap is dead, fake, or silent on failure, and the surfaces look finished at phone size.

## Requirements

R1 (parent R23): The "Happening now" stream on `/` is built only from log events: pick changed, price dropped (a superseded price fact that went lower), challenge evaluated, and disputed. Each item links to its guide diff. The empty state is honest. "Near you" and "Trends & news" are not rendered (deferred, because the registry has no localized inventory).
R2 (parent R24): Ask this guide sends only the guide's facts (ids, values, excerpts) to Ember. The answer schema is `{answer, cited_fact_ids[]}` or `{not_in_guide: true}`. The code checks that the cited ids are a subset of the guide's facts, and anything else renders "Not in this guide yet."
R3 (parent R25): Build, challenge, and Ask each show visible states for a timeout, malformed output, empty facts, and a spend-guard refusal ("Ember budget reached"), with a working Retry where retry is allowed.
R4 (parent R28): A Playwright crawler visits every route of the seeded app, activates every button, link, and chip, and asserts each produces navigation, a network request, or a DOM change, with no console errors.
R5 (parent R28): The polish pass covers typography, spacing, and the version-bump animation per ux-answergraph.md, with axe reporting no serious or critical violations at 390×844 and 1280×800.

## Done when

- `no-dead-controls.e2e.ts` and the axe check pass on `main`.
- Ask either ships with its tests or is fully removed (no dead control) per the cut gate.

## Boundaries

- No new behavior after Mon Nov 30 EOD except fixes. Story 6.5 is visual only.
- Deferred: Near you, Trends & news, Follow a decision, widgets (source §4, HTML Mon list).

## References

- parent — _bmad-output/initiative-answergraph-ember/initiative-answergraph-ember.md, section Requirements
- design — ux-answergraph.md

## Notes

- Decision (2026-11-28): Cut gate for 6.2. Start Ask only if epic 4 is merged by Mon 12:00 PT. Otherwise drop it and record `Dropped:` (source HTML Sun: "cut, not faked").
- Decision (2026-11-28): The refactor sweep (6.4) runs before the freeze. The polish pass (6.5) runs on Tuesday.
