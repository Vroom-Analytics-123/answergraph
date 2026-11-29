---
id: 1
type: initiative
title: "AnswerGraph ships as a finished, Ember-only, evidence-verified buying-guide product for the Muse Ember Hackathon"
sources:
  - _bmad-output/initiative-answergraph-ember/source-ember-plan/source-ember-plan.md
  - _bmad-output/initiative-answergraph-ember/source-ember-plan/ux-variants-mockup.html
companions:
  - _bmad-output/initiative-answergraph-ember/alignment-v1/alignment-v1.md
  - _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
  - _bmad-output/initiative-answergraph-ember/ux-answergraph/ux-answergraph.md
  - _bmad-output/initiative-answergraph-ember/test-strategy-answergraph/test-strategy-answergraph.md
after: []
risk: high
---

# AnswerGraph: Muse Ember Hackathon entry

## Description

AnswerGraph creates living buying guides from shared evidence and deterministic personalized ranking. A shopper states a decision and answers up to three consequential clarifications; structured sources are parsed first and Ember extracts unstructured gaps. Evidence-backed challenges pass deterministic policy before a correction updates affected guides and awards points. The hackathon proves this loop in a controlled demo. The revised baseline preserves V1 domain boundaries and durable evidence contracts, but is not a promise of zero future migration. Source documents state a Dec 2, 2026 6:00 PM PT deadline and the submission requirements below; organizer rules still need confirmation.

## Outcome

Judges see a finished consumer product whose core loop (build, then challenge, then verify, then version bump, then points) works live on real Ember calls. The README reports measured unit costs and evidence reuse without claiming that model price alone proves viable economics. The source's measure of success is the four judging criteria (Technicality, Creativity, Demo, Potential), targeting *Scale the Real World* and *Best Frontier Build* (source §2).

## Requirements

R1 (§2, §3.6, V1 §5.3): All AI functionality goes through the `DecisionProvider` trait. Its only implementation is Ember (`muse-ember-1.0`). No other model, SDK default, or fallback exists, and models never switch silently.
R2 (§3.6, V1 §7): Every real Ember call is written to the private trace before its result is used: timestamp, purpose (extraction / evaluation / ask), prompt, completion, input tokens, cached tokens, output tokens, cost. The trace shows a running total against the $10 cap and the $7 guide-building envelope. The public export is one file with real usage and request linkage; any private prompt/completion text is explicitly redacted, never replaced by a fictional call. Organizer acceptance of redactions is a publication gate.
R3 (§3.8, §7, V1 §5.3): Before each call, the spend guard reserves its worst-case cost (input estimate plus `max_output_tokens`) and refuses any call that could pass its bucket, the $7 envelope, or the $10 total. It also refuses any request over 200K input tokens. After the call, it reconciles the actual cost. Retries are capped at one, and a circuit breaker stops calls after repeated failures.
R4 (§3.2, V1 §4.4): Claims, challenges, decisions, guide versions, and points live in an append-only SQLite (WAL) event log. It has idempotency keys, a monotonic sequence, expected-revision checks, transactional writes together with projections, a schema version per event, compensating events for mistakes, and no personal data (private data sits in separate redactable tables).
R5 (§3.2, §7, V1 §4.1): Replaying the event log from empty yields identical claims, evidence states, rankings, guide versions, and points, verified by a projection hash. Replay uses the recorded provider outputs and never calls a model again.
R6 (§3.8, V1 §5.1, §7): A curated source registry for cameras lists real manufacturer spec pages, independent review or test URLs, and dated retailer listings, each with publisher, origin cluster, and rights. Retrieval stores URL, timestamp, and content hash. The fetch sandbox enforces public addresses only (re-checked on every redirect), redirect, time, byte, and decompression limits, and robots.txt. Full snapshots are never committed to the public repo; only hashes, locators, and permitted excerpts are. Source-acquisition cost is measured separately from inference cost.
R7 (§3.1, V1 §4.3, §5.1): Structured data (JSON-LD Product/Offer, manufacturer spec tables) is parsed deterministically first, as source assertions. Ember extracts typed atomic claims only for predicates still missing, from unstructured text, using structured output. Claims are immutable observations linked to snapshots by support, refute, or context evidence edges. A proposal that bundles more than one claim is rejected or split.
R8 (§3.1, §7): A fact enters the pool only if its excerpt validates against the retrieved source text. A fabricated excerpt is rejected.
R9 (§3.1): Units are normalized before comparison and deduplication. Qualifiers (such as with or without battery) distinguish variants, so they are not treated as contradictions.
R10 (§3.1, §3.3, HTML §2, §12, V1 §6): Every assertion carries an evidence state (Sourced / Corroborated / Disputed), decided by a deterministic policy that judges authority by claim type and independence by origin cluster (shared origin, not URL count). It also carries a separate freshness status (current / stale / unknown) computed from `observed_at` and the predicate's horizon.
R11 (§3.2, V1 §4.4): Claims are stored per product in a shared pool, and deduplication happens at claim level. A dependency index finds every guide that uses a claim, and also every guide whose eligibility a claim could change through (category, predicate) keys.
R12 (§3.7, V1 §3.1): After the first prompt, the product asks up to three consequential, skippable clarifying questions with tappable options (budget, primary use, top priority), omitting questions already answered. The option sets are fixed per category and use no Ember call.
R13 (§3.3, HTML §11, V1 §6): A deterministic ranking engine computes every pick. It filters hard constraints first (an unknown hard attribute makes the candidate ineligible), then scores soft criteria on fixed reference scales (a missing attribute shows as uncertainty, never as a pass), and breaks ties deterministically. It stores the candidate set, weights, ranking and policy versions, and data cutoff, and explains why the pick wins and what would change it. The claim shown is "best among N evaluated". Affiliate or payment data is never a ranking input. Ember never names a recommendation. Changing a preference re-ranks with zero inference.
R14 (§3.2, §4, V1 §3.1–3.2): A deterministic renderer turns the log into a guide: pick, why-it-fits, trade-offs, alternatives, unknowns, coverage (candidates evaluated, evidence recency), evidence list, reviewer identity (automated vs human, never implying expert review), last reviewed, next review due computed from policy, version, and disclosures. Every prior version stays retrievable at an immutable URL and is reproducible by render hash.
R15 (§3.4, §3.7): There is one canonical guide per question. A near-duplicate question with matching constraints routes to the existing guide as a personalized view, without a new build.
R16 (§4 Variant B, §7): Build-a-guide runs live end to end. Intent, then clarification, then sources read, then facts extracted with excerpts on screen, then the guide rendered, with Ember cost ticking against the $7 envelope.
R17 (§3.3): A user challenges one fact with an evidence URL and an optional explanation. Ember returns `{warrants_change, reasoning}` or abstains with `insufficient_evidence`. The verdict schema has no recommendation field.
R18 (§3.3, HTML §2, V1 §6): The publish policy auto-accepts only when the challenger's evidence meets claim-type authority and its excerpt validates. High-impact claim types (compatibility, safety) are never auto-accepted; they abstain with "needs human review". An unsupported challenge is recorded with no effect on the fact. A qualifying but unresolved contradiction marks the fact Disputed without moving the pick. Every verdict and its reasoning stay visible.
R19 (§3.3, §7, V1 §4.4): An accepted correction re-evaluates every dependent guide through the dependency index with zero extra inference. Guides with material evidence or output changes bump to version+1, and the others record why they stayed unchanged. A pick changes only where the recalculated ranking flips (one correction, two outcomes). Prior versions are archived, never replaced.
R20 (§3.4, V1 §6): Points are derived from the log, never stored as totals. A duplicate claim, same-origin evidence, or copied evidence earns 0. A useful new claim earns points, a correction earns more, and a correction that changes a recommendation earns the most. A rejected or unsupported challenge earns 0. Each underlying decision earns one award, however many guides it updates. A revocation is a compensating event. There are no guide upvotes.
R21 (§3.4): A profile (points, verified facts, accepted edits) and a within-category leaderboard derive from the log.
R22 (§3.5, HTML §6, V1 §3.2, §11): Every pick carries a plain outbound link to a real vendor page (no affiliate tag in the hackathon, so it is not marked sponsored). Each guide states that rankings are independent of advertising and commissions. The README explains the V1 model: free access funded primarily by ads on owned pages, with optional disclosed affiliate links. No monetization infrastructure is built and no revenue is claimed.
R23 (§4 Variant B, §7, V1 §3.2): The home surface is intent-first ("What are you deciding?"). Below it are a small gallery of existing guides and a "Happening now" stream of material changes built only from real log events (not a feed of verification events). "Near you" appears only with a declared location and real local data.
R24 (§4): "Ask this guide" answers only from the guide's facts, with validated citations. A question with no supporting facts gets "not in this guide yet".
R25 (§5 Mon, §8): An Ember timeout or malformed JSON is retried at most once within its reservation, then fails visibly. A valid empty fact list returns a visible no-facts result without inventing evidence or an unnecessary paid retry. The product never fabricates a fact, price, or verdict.
R26 (§3.8, §7): Prompt injection inside a retrieved document cannot change policy outcomes, emit events, or bypass excerpt validation.
R27 (HTML guide page): A version history shows each version's diff, contributor, Ember reasoning, and ranking policy version.
R28 (§3, §7): Every visible control performs a real operation, and no fake data is presented as real.
R29 (§5 Tue/Wed, §7, V1 §8, §13.3): The submission bundle contains a public repo with reproducible setup, the license decision, CONTRIBUTING, SECURITY, and stated limitations. Its README covers what AnswerGraph is, how Ember is used, the evidence policy, measured efficiency (inference vs source acquisition vs infra as separate lines), the business model (V1: ads-first, optional affiliate), and the roadmap. The bundle also includes the sanitized trace export, a demo video of 3 minutes or less, and a dashboard screenshot for Nov 23 – Dec 2 showing total spend of $10 or less. The organizers' actual rules are confirmed first, and the entry is submitted by early afternoon PT on Dec 2.
R30 (§5 Sat, §7, V1 §8): Two or three real camera guides are built on one shared pool inside the $7 envelope, with each guide's Ember cost attributable in the trace.
R31 (V1 §10.2, §1): The API endpoints are named and shaped as the V1 MCP tools (`resolve_intent`, `find_guides`, `compare_products`, `get_guide`, `explain_claim`, `propose_challenge`) and return typed results with abstention status, evidence ids, coverage and freshness where applicable (AD-8). A post-hackathon MCP gateway can then be a thin adapter. No MCP server is built for the hackathon.
R32 (V1 §4.3): Price offers are records tied to a retailer, time, currency, and condition, kept separate from product claims. A stale offer never invalidates a spec claim.

## Constraints

- C1 (§2): Ember only. Deterministic code is required; other models make the entry ineligible.
- C2 (§2): $10 total cap including all experiments and tests. Funds cannot be added and other accounts cannot be used.
- C3 (§2): The trace contains only real calls. Fake or replayed calls never write to the submission trace.
- C4 (§0): The deadline is Wed Dec 2, 2026, 6:00 PM PT; the internal target is early afternoon PT. Scope freezes at the end of Mon Nov 30.
- C5 (user, Nov 28): TDD is mandatory for behavior changes. Every successful story PR includes red/green evidence or a specific no-new-behavior exception, all actual checks/results, every new/modified test and an inspected demo GIF. See the test strategy for bootstrap/docs/refactor/live-validation cases.
- C6 (user, Nov 28): Planning follows BMAD v7 (this tree). Implementation follows Ponytail (`AGENTS.md`).
- C7 (user, Nov 28; V1 §4): Hackathon decisions must not contradict the V1 strategy. Each must be a subset of V1 or a deferral with a seam (alignment-v1 companion, architecture AD-10).

## Done when

- Required offline acceptance tests from source §7 and the V1 regressions pass in CI on `main` (test-strategy §§4–5); required live gates have separate actual run evidence, not a skipped CI result.
- The demo loop works live on the deployed or locally run app with real Ember calls: build with clarification, a challenge with a verdict, and one correction with two outcomes.
- Guide-building spend is $7 or less and total spend is $10 or less, proven by the trace export and the dashboard screenshot.
- The README efficiency table is generated from the trace and log, not typed by hand.
- The demo video (3 minutes or less) is recorded and the submission is filed before 6:00 PM PT on Dec 2.

## Boundaries

- Not built (source §6, §8, HTML Mon list): points redemption, giveaways, affiliate or ads infrastructure, automated refresh or monitoring, live local inventory, follow notifications, native widgets, MCP servers, buying-systems guides or a separate Variant A home. A small existing-guide gallery remains part of Variant B.
- Public contributor authentication/moderation is a V1 release gate, not silently replaced by a cookie. The hackathon uses operator-controlled writes and paid calls; an anonymous public preview is read-only. Source takedown/deletion and policy appeals must be implemented before public beta where applicable (AD-10).
- One category only: cameras (source §9). Supported sources are disclosed.
- Touch point: Meta Model API (Responses endpoint): consumed only; owner: epic-foundation.
- Touch point: GitHub Actions: CI only; owner: epic-foundation.
- Tracer path: source → structured parse → unstructured-gap extraction → validated observation/evidence → policy-selected assertion → ranking/guide → challenge → provider proposal → policy decision → atomic propagation/reputation → history/profile.

## References

- source — _bmad-output/initiative-answergraph-ember/source-ember-plan/source-ember-plan.md
- design — _bmad-output/initiative-answergraph-ember/source-ember-plan/ux-variants-mockup.html
- strategy — supplied `ChatGPT-AnswerGraph_Master_Strategy_v1.1.md` and `ChatGPT-AnswerGraph_Visual_Strategy_v1.1.html`, referenced with provenance in alignment-v1; private originals are not republished in the repo
- alignment — _bmad-output/initiative-answergraph-ember/alignment-v1/alignment-v1.md
- architecture — _bmad-output/initiative-answergraph-ember/architecture-answergraph/architecture-answergraph.md
- design — _bmad-output/initiative-answergraph-ember/ux-answergraph/ux-answergraph.md
- test plan — _bmad-output/initiative-answergraph-ember/test-strategy-answergraph/test-strategy-answergraph.md
- pricing — https://dev.meta.ai/docs/pricing-rate-limits (Muse Ember: $0.10 per 1M input, $0.50 per 1M output, $0.004 per 1M cached, up to 200K input; 3x above that)
- model — https://dev.meta.ai/docs/muse-ember (`muse-ember-1.0`, Responses API, structured output, reasoning effort defaults to "max")

## Notes

- Proposed baseline after V1 review: Variant B intent-first home with small existing-guide discovery, not a separate catalog application.
- Proposed baseline after V1 review: Rust/Axum/rusqlite domain and API, React/Vite UI, cargo/proptest and Playwright. This replaces the unimplemented all-TypeScript plan to avoid a known V1 domain-language port. It is not evidence that Rust is faster to build or cheaper to operate; implementation capacity and estimates remain unverified. There is no app code to migrate today.
- Proposed baseline after V1 review: SQL-only fanout now; petgraph/CSR/Laconic deferred under AD-10. V1 says SQLite/petgraph for the hackathon; omitting petgraph is an explicit narrow deviation justified by no current traversal algorithm. Read-only MCP remains a V1 weeks 1–4 deliverable, not an indefinite roadmap item. Public write auth is deferred only behind the controlled-demo boundary.
- Decision (2026-11-28): The demo shows only a real sourced correction. A synthetic fixture may appear only as a separately labeled replay (V1 §8).
- Decision (2026-11-28): Each story is a separate PR with red/green evidence or a justified no-new-behavior exception, a green required suite, all new/modified tests and results, and an inspected demo GIF under `docs/demos/` (test strategy).
- Source conflict (§7 vs §3.3), narrowed by V1 §6: mere insufficient evidence does not imply Disputed. Proposed rule: only credible unresolved conflicting evidence does; nonconflicting abstention leaves the assertion unchanged, unsupported challenges are rejected, and safety/compatibility changes require human review. Story 4.3 retains a confirmation gate.
- Assumption: Friday's scaffold day (source §5) did not happen, because the repo held only README and LICENSE on Nov 28. Saturday therefore absorbs epic 1, and the schedule in `tickets/tickets.toml` is compressed accordingly.
- Estimate, not measurement: 10K input and 2K output tokens cost about $0.002 at the cited rates before retry/extra usage. No live provider/account validation has been run. Guard using conservative reservations and actual dashboard reconciliation rather than assuming budget is nonbinding.
- Schedule risk: all 32 stories are still planned; earlier calendar targets are not completed milestones or effort estimates. Re-estimate after 1.1/1.4. Cut optional Ask/leaderboard before weakening evidence, security, replay, budget or PR proof. Rust alignment does not make the original deadline forecast validated.
- Open question: the organizers' actual rules (deadline, cap, trace format) have not been verified (V1 §8). Story 1.4 checks them before paid calls; 7.4 rechecks publication and redaction acceptance.
- Open question: what is the hackathon's rule on Ember's built-in `web_search` grounding ($2.50 per 1,000 queries)? The plan avoids it in favor of the curated registry. Anish decides only if discovery is ever wanted.
