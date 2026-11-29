# UX: AnswerGraph (Variant B, phone-first)

Use `../source-ember-plan/ux-variants-mockup.html` for the Variant B visual direction, constrained by V1 §3.1–3.2 and this file. Strategy mockups are not proof of product behavior. Roadmap controls do not ship (R28).

## Screens

| Route | Purpose | Story |
| --- | --- | --- |
| `/` | Intent hero, clarification, existing-guide cards and material-change stream | 3.5, 6.1 |
| `/build/:id` | Live assembly: sources read, facts extracted (excerpt shown), cost ticking vs $7 | 3.5 |
| `/g/:guideId` | Guide page: pick card, why-it-fits chips, alternatives, evidence list with Challenge, accountability block, disclosure, buy link, preference switcher, Ask | 3.6, 4.1, 6.2 |
| `/g/:guideId/history` | Version timeline, diff, reasoning, ranking policy version | 4.5 |
| `/products/:subjectId` | Product evidence: every fact, state, excerpt, source | 2.5 |
| `/me`, `/leaderboard` | Profile and leaderboard | 5.2 |
| `/trace` | Operator-only usage table, totals vs $10 and $7, sanitized export | 1.3 |

## Visual language (from the mockup)

- Color roles: teal = verified/Corroborated, coral = near you or urgent, amber = price, violet = trends, pink = challenges. Disputed uses an amber outline plus the text "Disputed", never color alone (accessibility).
- Phone viewport 390×844 is the design target and the demo GIF viewport. Desktop centers a 480px column.
- The version-bump moment: version chip, points tick and archived-version link. Respect reduced-motion preferences. Polish is story 6.5; keyboard/focus/labels must work before then.

## Copy rules

- Evidence states are always shown as words: Sourced, Corroborated, Disputed.
- An empty state says what is true ("No challenges yet"), never placeholder lorem.
- Cost counter label: "Ember spend $0.41 of $7 guide budget" (hackathon judging view).
- Every guide footer discloses rankings are independent of ads/commissions. Plain vendor links are not called sponsored without an actual relationship.
- Show "Best among N evaluated", coverage limits, unknowns, current/stale evidence, trade-offs and automated review identity. Never imply human/expert review when only policy/Ember ran.
- Public URLs use stable opaque ids and immutable version links; private intent text is not encoded into URLs. Public read-only and operator-demo write states have distinct controls; no dead button stands in for contributor authentication.
