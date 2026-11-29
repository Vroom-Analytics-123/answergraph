# AnswerGraph V1 alignment review

**The revised hackathon plan is a defensible subset of V1, with explicit deferrals and release gates. The original all-TypeScript core was not aligned with V1's Rust ownership boundary.** Use the revised Rust/Axum core and API with React/Vite, preserve durable evidence contracts, and demonstrate one real correction across two guides. This is design alignment, not evidence of a working product, feasible deadline, or migration-free future.

Reviewed November 29, 2026. The repository contains planning documents only; all 32 leaf tickets across seven epics remain planned. No app, provider spike, test runner, GIF generator or measured cost result has been delivered by this review. Story 1.1 is the next implementation task.

## Source basis and precedence

The user's later V1 alignment request constrains the earlier hackathon package. Where they differ, this report identifies the change rather than rewriting the original inputs. Both strategy files label themselves proposed/pre-validation; they are design direction, not verified supplier terms, platform access, business forecasts or human approval of every detail.

| Input | Provenance and use |
| --- | --- |
| `source-ember-plan/source-ember-plan.md` | Original supplied Ember build package, re-scoped Nov 27; primary source for the demo loop, budget, submission and acceptance criteria. Retained unchanged. |
| `source-ember-plan/ux-variants-mockup.html` | Original supplied UX variants; visual direction, not proof of implemented behavior. Retained unchanged. |
| `ChatGPT-AnswerGraph_Master_Strategy_v1.1.md` | Supplied in the prior session, dated Nov 28, 2026; authority for Rust boundaries, evidence contracts, V1 distribution and economics. SHA-256 `2be6925b9ca17e5b264dc3cd546a9fd9bf136ce8bf1a0516559b9f81b1ae80b1`. |
| `ChatGPT-AnswerGraph_Visual_Strategy_v1.1.html` | Companion strategy overview and full strategy text; cross-checked for the coequal website/agent surfaces, graph roles, roadmap and pre-validation caveats. SHA-256 `59bd81c4a32f7b074b7845b075abc1ef742fdde2474ac934be6bb439102f15cc`. |

V1 originals remain in local ignored scratch storage, not republished with this repository. Section citations below refer to the supplied master strategy. This report and the architecture record the implementation decisions needed without copying the full commercial/funding strategy into the public plan.

## Changes that prevent avoidable V1 rework

| Decision | Finding against V1 | Revised contract and owning stories |
| --- | --- | --- |
| Rust core/API, React/Vite UI | §4.1: “Rust owns the domain state, policy, ranking, event transitions and API.” The earlier TypeScript/SvelteKit core would require a known language port. | AD-1; 1.1–1.3. No app exists to migrate today. React/Vite is allowed by §4.2, but SPA-to-static-public-pages work may still be needed later. Rust fluency and delivery estimates remain unverified. |
| One SQLite authority | §§4.2–4.4 require transactional durable state, not a second graph authority. | AD-2–3; 1.2, 4.4, 5.1. Command idempotency, expected revisions, atomic events/projections/dependencies/reputation, compensating events and detachable private identity. Points added in 5.1 join publication's transaction, not an eventual subscriber. |
| Replay recorded decisions | §4.1: “Replay recorded inputs and decisions, never re-call a model to reconstruct history.” Freshness also depends on evaluation time. | 1.2, 3.3, 7.3. Store snapshot references, policy/ranking versions, event watermark, evaluation time and render/projection hashes. Replay with no network after the clock advances; verify online backup/restore before publication. |
| Structured-first acquisition | §5.1 says parse existing product/offer markup and tables before paying for extraction. Original planning treated every source as model input. | 2.1–2.4. JSON-LD/spec parsers and Ember proposals use the same policy gate; fully covered structured documents incur zero calls. Live extraction validates genuinely missing unstructured predicates, not a quota of unnecessary calls. |
| Immutable claims, selected assertions, scoped offers | §4.3 separates observations from selected truth and retailer/time/currency/condition offers from physical specs. | AD-3, R32; 2.2, 2.5, 3.2. Normalize units and qualifiers; preserve variant identity/conflicts. Expired price does not invalidate weight evidence. |
| Authority, origin independence, abstention | §6: “Disputed = credible unresolved conflict”; excerpt matching alone is insufficient and domains can share an origin. | 2.1, 2.3, 2.5, 4.3. Unsupported challenges cannot discredit an assertion. Mere insufficient evidence leaves it unchanged; credible conflict is Disputed. High-impact safety/compatibility changes abstain for human review. Story 4.3 retains the human confirmation gate for the source conflict. |
| Deterministic, coverage-aware ranking | §6 requires fixed scales, hard constraints, missingness disclosure and commercial independence. | AD-6; 3.2–3.6. Unknown hard attributes exclude; declare minimum soft coverage in `ranking@1`. Preserve candidate set, weights and cutoff; qualify “best among N evaluated.” No commission/payment fields reach ranking. |
| Complete correction fanout | §4.4 includes guides whose eligibility could change even without a prior product citation. | 3.3, 4.4. Claim plus category/predicate dependencies; one material correction can change a hiking pick while leaving a studio pick. Both record evidence revision; immaterial re-evaluations record a no-change reason. Zero propagation inference. |
| Replayable contribution ledger | §6 caps rewards by underlying correction, not affected-view count; requires reversals. | 5.1–5.2. One 10/25/50 award per verified contribution/decision, duplicates/unsupported evidence zero, compensating revocations. Exact amounts are hackathon policy, not a V1 economic claim. Cookie attribution is not verified identity. |
| Reusable agent-facing contracts | §§1, 10 make web and agent surfaces coequal; a prose-only guide API would create adapter rework. | AD-8, R31; 3.1–3.4, 4.1. Typed intent/search/comparison/guide/evidence/challenge results include coverage, freshness, evidence ids and abstention where applicable. React consumes the Rust contracts. MCP transport/auth/conformance still need implementation. |
| Honest intent-first UX | §§3.1–3.2 call for up to three consequential questions, a small gallery, material changes, real review identities and immutable public links. | 3.1, 3.5–3.6, 4.5, 6.1, 6.5. Skip supplied answers; expose unknowns/trade-offs; no fake expert badges, activity or local stock. Keep keyboard/labels/reduced-motion checks alongside visual polish. |
| Free access, independent economics | §11 supersedes the older affiliate-first description; headless calls do not create website ad impressions (§11.1). | R22, R29; 7.2, 7.4. Explain ads-first owned pages with optional disclosed affiliates, no monetization infrastructure now. Plain vendor links are not “sponsored.” Report acquisition, inference and infra separately; no claimed revenue, viable margin or benchmark before measurement. |

## Deferrals preserve responsibilities, not a promise of free integration

| Deferred work | Why it is justified now | Required V1 follow-through |
| --- | --- | --- |
| petgraph working graph | **Explicit narrow deviation:** §5.2 says “simple SQLite/petgraph”; two or three guides need indexed SQL fanout, not an additional traversal engine. SQLite remains authoritative. | Add bounded materialized graphs when a traversal/path algorithm is needed; stable external ids already retained. Revisit if relations/queries outgrow the narrow demo. |
| CSR/CSC snapshots and deltas | §5.2 requires a reference implementation during V1, not billion-edge infrastructure for the hackathon. | Build the reference and benchmark in V1 (roadmap weeks 5–8); check exact SQL parity, watermark/delta correctness and cold/warm memory/latency. Enable serving only after the strategy's measured gates. Do not silently drop CSR or claim the article's performance. |
| Laconic and MCTS | §§4.1, 5.3 say exact dependency/API is unverified and must not block the hackathon. Simple bounded pipeline suffices. | After submission identify repository/version/license and run the typed planning spike. Retain provider proposals, budgets/timeouts/stop conditions; MCTS only with evidence of benefit. |
| MCP server and host integrations | §8 defers MCP implementation for the hackathon, while §10.3 makes generic read-only MCP P0 in V1 weeks 1–4. | Deliver remote read-only MCP alongside the public PWA; test two compatible hosts. Add transport, schemas, quotas, auth and conformance, without duplicating ranking/policy. Host listings/access are not guaranteed. |
| Public contributions, alerts and reputation hardening | A public write service without auth/moderation contradicts §§3.2, 6–7. | Hackathon is an operator-controlled demo; anonymous public preview is read-only. Protect sensitive routes from introduction and audit in 6.3. Authentication, quarantine/moderation, appeals, anti-abuse and consent are beta gates, not replaced by cookies. |
| Full takedown/deletion workflow | Public distribution of source text is not automatically licensed, even if it is short. | AD-9 permits only approved retention/excerpts, detachable content and no raw immutable documents. Before beta, implement deletion/takedown and historical-redaction behavior with tests; legal removal overrides byte-identical replay where required. Do not publish unauthorized excerpts now. |
| FTS5, relations/kits, refresh/follow, native widgets | §§3, 8 put broad coverage and these product expansions beyond the narrow proof. | Keep stable ids, scoped predicates and guide contracts. Do not claim kit compatibility or full budget sufficiency when accessory evidence is absent; expose limitations. Prioritize reliable camera/lens coverage before another category. |
| Ads, affiliates, Meta AI/WhatsApp adapters, funding | §§10–14 treat access, economics and funding as conditional. | Validate platform permission, channel cost and demand before implementation/spend; no evasion, assumed partnership or grants in the operating forecast. Keep independent owned URLs and generic MCP. |

## TDD and PR proof remain mandatory

The user's original delivery requirement is unchanged: every successful implementation-story PR contains an inspected demo GIF, all new/modified test cases and actual successful required runs. The revised test strategy owns the detailed protocol, and `.github/pull_request_template.md` matches it.

- Behavioral work, including CI/evidence tooling, starts with a recorded failing public-contract test and ends with the same case passing. A specifically missing public Rust API may be compile-red; toolchain/network/unrelated compile errors are not red proof.
- Infrastructure-only bootstrap, docs, behavior-preserving refactors and live-validation-only steps explain their no-new-behavior exception. They do not invent failing tests or waive the completed story's GIF/report requirement.
- Backend GIFs show reports from executed tests; the PR table lists every new/modified case, not just filenames. A GIF cannot substitute for suite results. All evidence names its tested SHA.
- Ordinary tests/CI use fixtures and no real model key. Live runs need separate human approval and budget flags regardless of the story's `hitl` value. Required live gates show SHA/time/cost evidence; skips are never passes.
- Ponytail means the smallest complete implementation after reading the affected path, with no speculative abstraction or mandatory cleanup quota. Do not cut validation, data-loss protection, security, accessibility or requested proof.

## Release gates and schedule risk

The old calendar targets are preserved as source traceability, **not a credible completed schedule**. Planning still lists every ticket as planned; re-estimate after scaffold/tooling (1.1) and provider validation (1.4). Ask and leaderboard are optional cuts; record scope, routes and test-manifest changes explicitly instead of silently weakening acceptance.

1. **Before any paid call:** story 1.4 confirms actual organizer rules, account access/current pricing and prior dashboard spend. Atomically reserve conservative worst-case cost; include retries, uncertain charges and all prior experiments under the $10 cap and applicable $7 guide ceiling. No live call occurred in this review.
2. **Before relying on the real demo:** story 2.1 confirms permitted evidence and a genuine same-scope correction. With/without-battery weights are not a contradiction. A genuine dated offer change must be labelled an update; synthetic replay is separate, never dressed as a real correction.
3. **Before publish policy implementation:** confirm story 4.3's proposed distinction between unsupported, abstained and credible unresolved conflict. The default recommendation is the V1 §6 rule above; the ticket stays blocked until confirmed.
4. **Before public exposure/submission:** finish operator/read-only hardening, points/profile and accessibility; 7.3 waits for 5.2 and 6.5 plus seeding, and checks both test-strategy acceptance maps. Verify online backup/restore and replay. Story 7.4 confirms sanitized trace acceptance and approves any visibility/content release; story 7.5 handles the actual submission.
5. **Before a V1 beta:** deliver auth/moderation/privacy/takedown, source-rights review, operational monitoring/restore, independent quality evaluation and the remote MCP pilot. The strategy's 100-decision comparison, consumer demand/channel tests and margin gates are V1 work, not proven by a hackathon GIF.

## Validation performed on the revised plan

- Parsed all eight `tickets.toml` files with Python 3.11 `tomllib`; seven epics and 32 leaf tickets are recognized.
- Ran upstream Planning `tickets.py status` and `next` against this working tree, using Planning revision `e435a22574fe55722841086e5566420178b98df3`. No unpinned, undeclared, ordering or problem diagnostics remain; all tickets are planned and only 1.1 is ready to start. The longest remaining chain contains 20 tickets, not an effort estimate.
- Independently checked all R1–R32 mappings from initiative through epic requirements to story `covers`, explicit dependency references and acyclicity, nonempty test/demo/verification contracts, and all 22 frontmatter source/companion file references.
- Reviewed Ponytail's compact guidance at revision `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`; aligned refactoring with actual need rather than a mandatory cleanup commit.
- `git diff --check` passes. Original hackathon source files are unchanged; private V1 originals are excluded from publication candidates.

These are document/tree checks, not executed application tests or CI. No product GIF was generated for this planning-only review, and no model evaluation was run. TDD/GIF enforcement remains work for story 1.1; the review does not mark any implementation story complete.

## Out of scope for this review

No application implementation, model calls, source scraping, deployments, public visibility changes, monetization, legal advice or funding applications. Provider pricing/rules/platform availability and measured product accuracy/cost have not been independently validated here. The revised plan reduces known architectural rework; it cannot eliminate future schema migrations, adapter work or market risk.
