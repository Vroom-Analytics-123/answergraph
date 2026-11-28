---
id: 1
type: initiative
title: "AnswerGraph ships as a finished, Ember-only, evidence-verified buying-guide product for the Muse Ember Hackathon"
sources:
  - _bmad-output/initiative-answergraph-ember/source-ember-plan/source-ember-plan.md
  - _bmad-output/initiative-answergraph-ember/source-ember-plan/ux-variants-mockup.html
companions:
  - _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
  - _bmad-output/initiative-answergraph-ember/ux-answergraph/ux-answergraph.md
  - _bmad-output/initiative-answergraph-ember/test-strategy-answergraph/test-strategy-answergraph.md
after: []
risk: high
---

# AnswerGraph: Muse Ember Hackathon entry

## Description

AnswerGraph is a buying-guide product where guides stay true because the people using them keep them true. A shopper states a decision ("hiking camera under $1,000, mostly video") and answers one to three clarifying questions. Muse Ember extracts typed, excerpt-backed facts from curated real sources into a shared per-product fact pool. A deterministic ranking engine computes a personalized guide from that pool. When someone challenges a fact with evidence, Ember proposes a verdict and a deterministic publish policy decides. Every dependent guide then re-renders at a new version with full provenance, and the contributor earns points derived from the append-only event log. The submission is a public repo, a demo video of 3 minutes or less, a prompt/token trace, and a usage-dashboard screenshot, due Wed Dec 2, 2026 at 6:00 PM PT (source §0, §2).

## Outcome

Judges see a finished consumer product whose core loop (build, then challenge, then verify, then version bump, then points) works live on real Ember calls. The README reports measured unit costs that only work because Ember is cheap. The source's measure of success is the four judging criteria (Technicality, Creativity, Demo, Potential), targeting *Scale the Real World* and *Best Frontier Build* (source §2).

## Requirements

R1 (§2, §3.6): All AI functionality runs on `muse-ember-1.0` through one Ember client module; no other model, SDK default, or fallback model exists anywhere in the repo.
R2 (§3.6): Every real Ember call is written to the trace before its result is used: timestamp, purpose (extraction / evaluation / ask), prompt, completion, input tokens, cached tokens, output tokens, cost. The trace is exportable as one file and shows a running total against the $10 cap and the $7 guide-building envelope.
R3 (§3.8, §7): An application-level spend guard refuses any call whose worst-case cost (input estimate plus `max_output_tokens`) would push the total past its envelope, and refuses any request over 200K input tokens (long-context rates are 3x).
R4 (§3.2): Facts, challenges, decisions, guide versions, and points live in an append-only SQLite event log with idempotency keys, a monotonic sequence, transactional writes, a schema version per event, source content hashes, and no private data.
R5 (§3.2, §7): Replaying the event log from empty yields identical facts, evidence states, rankings, guide versions, and points totals.
R6 (§3.8): A curated source registry for cameras lists real manufacturer spec pages and independent review or test URLs. Retrieval stores URL, retrieval timestamp, and content hash, caches documents, and enforces a host allowlist, SSRF protection, a size limit, and HTML stripping. Source-acquisition cost is measured separately from inference cost.
R7 (§3.1): Ember extracts typed atomic facts (`subject_id, predicate, value, unit, qualifiers, source_id, source_excerpt, observed_at`) using structured output. A fact that bundles more than one claim is rejected or split.
R8 (§3.1, §7): A fact enters the pool only if its excerpt validates against the retrieved source text. A fabricated excerpt is rejected.
R9 (§3.1): Units are normalized before comparison and deduplication. Qualifiers (such as with or without battery) distinguish variants, so they are not treated as contradictions.
R10 (§3.1, §3.3, HTML §2, §12): Every fact carries an evidence state (Sourced / Corroborated / Disputed), decided by a deterministic policy that judges source authority by claim type, plus `observed_at`, `last_checked`, and a freshness class.
R11 (§3.2): Facts are stored per product in a shared pool. Deduplication happens at fact level. A fact→guide dependency index finds every guide that uses a fact.
R12 (§3.7): After the first prompt, the product asks one to three skippable clarifying questions with tappable options (budget, primary use, top priority). The option sets are fixed per category and use no Ember call.
R13 (§3.3, HTML §11): A deterministic ranking engine (constraint filtering plus explicit scoring rules over typed facts) computes every pick and records its ranking policy version. Ember never names a recommendation. Changing a preference re-ranks with zero inference.
R14 (§3.2, §4): A deterministic renderer turns the log into a guide: pick, why-it-fits, alternatives, evidence list, reviewer, last reviewed, next review due, version, and disclosures. Every prior version stays retrievable and reproducible.
R15 (§3.4, §3.7): There is one canonical guide per question. A near-duplicate question with matching constraints routes to the existing guide as a personalized view, without a new build.
R16 (§4 Variant B, §7): Build-a-guide runs live end to end. Intent, then clarification, then sources read, then facts extracted with excerpts on screen, then the guide rendered, with Ember cost ticking against the $7 envelope.
R17 (§3.3): A user challenges one fact with an evidence URL and an optional explanation. Ember returns `{warrants_change, reasoning}` or abstains with `insufficient_evidence`. The verdict schema has no recommendation field.
R18 (§3.3, HTML §2): The publish policy auto-accepts only when the challenger's evidence meets claim-type authority and its excerpt validates. An unsupported challenge is recorded with no effect on the fact. A qualifying but unresolved contradiction marks the fact Disputed without moving the pick. Every verdict and its reasoning stay visible.
R19 (§3.3, §7): An accepted correction bumps every dependent guide to version+1 through the dependency index with zero extra inference. A pick changes only where the recalculated ranking flips (one correction, two outcomes). Prior versions are archived, never replaced.
R20 (§3.4): Points are derived from the log, never stored as totals. A duplicate fact or repeated source earns 0, a useful new fact earns points, a correction earns more, a correction that changes a recommendation earns the most, and a rejected or unsupported challenge earns 0. There are no guide upvotes.
R21 (§3.4): A profile (points, verified facts, accepted edits) and a within-category leaderboard derive from the log.
R22 (§3.5, HTML §6): Every pick carries an outbound buy link to a real vendor page. Each guide states that ranking is independent of affiliate commission. No commission infrastructure is built and no revenue is claimed.
R23 (§4 Variant B): The home surface is intent-first ("What are you deciding?") with a "Happening now" stream built only from real log events. "Near you" appears only with a declared location and real local data.
R24 (§4): "Ask this guide" answers only from the guide's facts, with validated citations. A question with no supporting facts gets "not in this guide yet".
R25 (§5 Mon, §8): An Ember timeout, malformed JSON, or an empty fact list is retried once and then fails visibly. The product never fabricates a fact, price, or verdict.
R26 (§3.8, §7): Prompt injection inside a retrieved document cannot change policy outcomes, emit events, or bypass excerpt validation.
R27 (HTML guide page): A version history shows each version's diff, contributor, Ember reasoning, and ranking policy version.
R28 (§3, §7): Every visible control performs a real operation, and no fake data is presented as real.
R29 (§5 Tue/Wed, §7): The submission bundle contains a public repo, a README (what it is, how Ember is used, the evidence policy, measured efficiency with inference vs source acquisition vs infra as separate lines, the affiliate model, and the roadmap), a trace export, a demo video of 3 minutes or less, and a dashboard screenshot for Nov 23 – Dec 2 showing total spend of $10 or less. It is submitted by early afternoon PT on Dec 2.
R30 (§5 Sat, §7): Several real camera guides are built on one shared pool inside the $7 envelope, with each guide's Ember cost attributable in the trace.

## Constraints

- C1 (§2): Ember only. Deterministic code is required; other models make the entry ineligible.
- C2 (§2): $10 total cap including all experiments and tests. Funds cannot be added and other accounts cannot be used.
- C3 (§2): The trace contains only real calls. Fake or replayed calls never write to the submission trace.
- C4 (§0): The deadline is Wed Dec 2, 2026, 6:00 PM PT; the internal target is early afternoon PT. Scope freezes at the end of Mon Nov 30.
- C5 (user, Nov 28): TDD is mandatory. Every story PR shows its tests written first (a red commit), all tests passing, a test table, and a demo GIF. See the test strategy companion.
- C6 (user, Nov 28): Planning follows BMAD v7 (this tree). Implementation follows Ponytail (`AGENTS.md`).

## Done when

- The acceptance tests in source §7 all pass in CI on `main` (mapped in the test strategy companion).
- The demo loop works live on the deployed or locally run app with real Ember calls: build with clarification, a challenge with a verdict, and one correction with two outcomes.
- Guide-building spend is $7 or less and total spend is $10 or less, proven by the trace export and the dashboard screenshot.
- The README efficiency table is generated from the trace and log, not typed by hand.
- The demo video (3 minutes or less) is recorded and the submission is filed before 6:00 PM PT on Dec 2.

## Boundaries

- Not built (source §6, §8, HTML Mon list): points redemption, giveaways, affiliate or ads infrastructure, automated refresh or monitoring, live local inventory, follow-a-decision notifications, native widgets, MCP servers, buying-systems guides, Variant A gallery home.
- One category only: cameras (source §9). Supported sources are disclosed.
- Touch point: Meta Model API (Responses endpoint): consumed only; owner: epic-foundation.
- Touch point: GitHub Actions: CI only; owner: epic-foundation.
- Tracer path: registry URL → retriever → Ember extraction → excerpt validator → `fact_added` → ranking → renderer → guide page → challenge → Ember evaluation → policy → `decision_made` → propagation → points → profile.

## References

- source — _bmad-output/initiative-answergraph-ember/source-ember-plan/source-ember-plan.md
- design — _bmad-output/initiative-answergraph-ember/source-ember-plan/ux-variants-mockup.html
- architecture — _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
- design — _bmad-output/initiative-answergraph-ember/ux-answergraph/ux-answergraph.md
- test plan — _bmad-output/initiative-answergraph-ember/test-strategy-answergraph/test-strategy-answergraph.md
- pricing — https://dev.meta.ai/docs/pricing-rate-limits (Muse Ember: $0.10 per 1M input, $0.50 per 1M output, $0.004 per 1M cached, up to 200K input; 3x above that)
- model — https://dev.meta.ai/docs/muse-ember (`muse-ember-1.0`, Responses API, structured output, reasoning effort defaults to "max")

## Notes

- Decision (2026-11-28): Variant B (AI-native) is the home surface. Variant A is not built. The guide page is shared. This satisfies the source's "pick by end of Sat".
- Decision (2026-11-28): Stack is TypeScript, SvelteKit (UI and API in one process), better-sqlite3, zod, Vitest, and Playwright. Rust was rejected for a 4.5-day window (source §3.2 permits "fastest stack that preserves replay determinism"). This can be vetoed before story 1.1 starts.
- Decision (2026-11-28): Each story is a separate PR with a red commit, a green suite, a test table, and a demo GIF committed under `docs/demos/` (user requirement).
- Source conflict (§7 vs §3.3): §7 says "insufficient evidence → fact marked Disputed". §3.3 says abstention means "no change" and only a genuine contradiction is Disputed. Assumption, my pick: if the challenger's evidence qualifies (authority plus a valid excerpt) and Ember abstains, the fact becomes Disputed and the pick is unchanged. If the evidence does not qualify, the challenge is unsupported and the fact is untouched. Confirm this before story 4.3.
- Assumption: Friday's scaffold day (source §5) did not happen, because the repo held only README and LICENSE on Nov 28. Saturday therefore absorbs epic 1, and the schedule in `tickets/tickets.toml` is compressed accordingly.
- Assumption: at the listed prices, one extraction of about 10K input tokens and 2K output tokens costs about $0.002. The $7 envelope is therefore not the binding constraint. The trace's completeness and the schedule are. Reasoning effort is set explicitly (not the "max" default) to keep output tokens predictable.
- Open question: what is the hackathon's rule on Ember's built-in `web_search` grounding ($2.50 per 1,000 queries)? The plan avoids it in favor of the curated registry. Anish decides only if discovery is ever wanted.
