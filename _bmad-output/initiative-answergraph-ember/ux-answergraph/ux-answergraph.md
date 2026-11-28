# UX: AnswerGraph (Variant B, phone-first)

The visual source of truth is `../source-ember-plan/ux-variants-mockup.html` (Variant B column plus "Shared guide page"). This file records only the decisions the stories need. Mockup controls that are labeled roadmap do **not** ship (R28).

## Screens

| Route | Purpose | Story |
| --- | --- | --- |
| `/` | Intent hero "What are you deciding?", clarification chips, "Assemble my guide", "Happening now" stream | 3.5, 6.1 |
| `/build/:id` | Live assembly: sources read, facts extracted (excerpt shown), cost ticking vs $7 | 3.5 |
| `/g/:guideId` | Guide page: pick card, why-it-fits chips, alternatives, evidence list with Challenge, accountability block, disclosure, buy link, preference switcher, Ask | 3.6, 4.1, 6.2 |
| `/g/:guideId/history` | Version timeline, diff, reasoning, ranking policy version | 4.5 |
| `/products/:subjectId` | Product evidence: every fact, state, excerpt, source | 2.5 |
| `/me`, `/leaderboard` | Profile and leaderboard | 5.2 |
| `/trace` | Trace table, running totals vs $10 and $7, export | 1.3 |

## Visual language (from the mockup)

- Color roles: teal = verified/Corroborated, coral = near you or urgent, amber = price, violet = trends, pink = challenges. Disputed uses an amber outline plus the text "Disputed", never color alone (accessibility).
- Phone viewport 390×844 is the design target and the demo GIF viewport. Desktop centers a 480px column.
- The version-bump moment: the version chip animates from vN to vN+1, the points counter ticks, and an "archived vN" link appears. This is the polish focus (story 6.4).

## Copy rules

- Evidence states are always shown as words: Sourced, Corroborated, Disputed.
- An empty state says what is true ("No challenges yet"), never placeholder lorem.
- Cost counter label: "Ember spend $0.41 of $7 guide budget" (hackathon judging view).
- Every guide footer carries this disclosure: "Rankings are computed from evidence and are independent of affiliate commission."
