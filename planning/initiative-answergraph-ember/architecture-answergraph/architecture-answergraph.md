# Architecture spine: AnswerGraph (hackathon build)

Decisions more than one epic must adopt. Each has an id (`AD-n`) that stories cite. **Proposed baseline after the V1 alignment review:** preserve V1 domain boundaries and durable evidence contracts rather than build a disposable core. The supplied master strategy (§4–§7, §10) is referenced in `../alignment-v1/alignment-v1.md`; the private source files are not republished in this public repository. AD-10 records justified deferrals. This is a design review, not proof that implementation will require no migration.

## AD-1 Stack and layout (V1 §4.2)

- **Core and API: Rust** (stable toolchain), Axum, Tokio, serde, `schemars` for JSON Schema, `rusqlite` (bundled SQLite, WAL mode; V1 says "choose one", and this is that choice), `reqwest` (rustls) for fetch and Ember. This covers domain state, policy, ranking, event transitions, and the API (V1 §4.1).
- **UI: TypeScript, React with Vite**, built to static assets served by Axum (`tower-http` `ServeDir`). V1 allows "React/Astro". A Vite SPA is the smallest choice for the hackathon, and public static pages (Astro) can come later without touching the core.
- **No petgraph, CSR, or Laconic in the hackathon.** V1 §5.2 says "Keep the hackathon on simple SQLite/petgraph" and "the SQL dependency index remains authoritative for correction fanout". The fanout here is a handful of guides, so SQL is enough. petgraph comes in only when a story needs a graph algorithm.
- Layout:

```
crates/core/        # pure, deterministic: events, claims, policy, ranking, render, points (no network)
crates/providers/   # DecisionProvider trait + Ember impl (the only code that calls Meta Model API)
crates/sources/     # registry, fetch sandbox, structured parsers (JSON-LD, spec tables), html→text
crates/api/         # Axum binary: typed endpoints (AD-8), SSE, static UI
web/                # React + Vite UI
tests/e2e/ tests/demo/   # Playwright (functional specs, GIF specs)
fixtures/           # permitted excerpts, synthetic labeled docs, provider responses (AD-9)
```

## AD-2 Event store contract (V1 §4.3 events, §4.4)

`events(seq INTEGER PRIMARY KEY, id TEXT UNIQUE /*uuid*/, command_key TEXT, type TEXT, schema_version INTEGER, ts TEXT, actor_ref TEXT, stream TEXT, stream_rev INTEGER, payload JSON)`, with `UNIQUE(stream, stream_rev)`. Command-level idempotency lives in a separate unique command record, so a batch can contain multiple events with the same command key.

- Append-only: triggers raise on `UPDATE`/`DELETE`. Mistakes are fixed with **compensating events** (such as `points_revoked` or `claim_assertion_reverted`), never edits.
- `append(stream, expected_rev, events, idem_key)` runs in one transaction with the command record, projections and dependency index. A wrong `expected_rev` is a conflict error. A repeated key with the same request returns the original result; a different payload under that key is a conflict. Correction fanout and reputation writes commit in that transaction, not in later subscriber callbacks.
- `actor_ref` is pseudonymous. Personal data (display names, contact details) lives in mutable `private_*` tables that can be redacted, never in payloads (V1 §4.4).
- `ts` comes from an injected clock. Replay folds events in `seq` order, **never re-calls a provider**, and checks a projection hash. Only validated public proposals and sanitized reasoning enter events; raw prompts, private text and operational failure logs remain outside the immutable log.
- Event types (v1): `snapshot_retrieved`, `claims_proposed`, `claim_observed`, `evidence_linked`, `offer_observed`, `guide_created`, `guide_version_published`, `challenge_submitted`, `provider_verdict_recorded`, `decision_made`, `points_awarded`, `points_revoked`.

## AD-3 Persistent model (subset of V1 §4.3; names kept)

| Projection | Hackathon fields |
| --- | --- |
| `entities` | stable id, brand, model, region, variant, aliases |
| `predicates` | name, value type, canonical unit, cardinality, qualifier schema, claim_type, freshness horizon, ranking role |
| `snapshots` | canonical URL, publisher, origin_cluster, retrieval time, content hash, **rights** (`excerpt_only` / `snapshot_ok`), storage path |
| `claims` | immutable observation: subject, predicate, typed value, unit, qualifiers (scope), validity interval |
| `evidence_edges` | claim id, snapshot id, `support`/`refute`/`context`, excerpt, excerpt locator (char offsets), origin cluster |
| `assertions` | the currently selected claim per (subject, predicate, qualifiers) + state; superseded ones stay in history |
| `offers` | retailer, entity, price, currency, condition, observed_at, URL (**not** product facts: V1 §4.3) |
| `guides` | canonical view id, constraints, locale, policy versions, candidate universe |
| `dependencies` | guide id → claim keys **and** (category, predicate) keys |
| `guide_versions` | event high-watermark, ranked candidates, explanations, source refs, render hash |
| `usage` | provider call: purpose, budget reservation, reconciled cost, trace id |

- Predicates come from a closed camera vocabulary. Units are normalized to canonical units, and qualifiers are part of claim identity. Variants are never merged on similar names alone.
- Identity for dedup is `hash(subject, predicate, normalized value, unit, sorted qualifiers)`. A second evidence edge from a different origin cluster corroborates; one from the same cluster does not.

## AD-4 DecisionProvider (V1 §5.3)

```rust
trait DecisionProvider {
  fn extract(&self, snapshot: &Snapshot, schema: &Schema) -> Result<Proposal<Vec<ClaimProposal>>>;
  fn assess_challenge(&self, claim: &Claim, existing: &[Evidence], new: &[Evidence]) -> Result<Proposal<Verdict>>;
  fn answer(&self, guide_facts: &[Evidence], question: &str) -> Result<Proposal<Answer>>; // Ask this guide (optional)
  // resolve_entity, propose_research: V1, not hackathon
}
```

- **Ember is the only implementation** (`muse-ember-1.0`, Responses API, structured output, explicit reasoning effort). There is no fallback provider and no silent model switch (V1 §5.3). `FakeProvider` exists only under `cfg(test)` and the e2e test mode.
- Before transport, atomically reserve the worst-case cost and persist the attempt. Check settled spend plus outstanding reservations plus any prior experiments against the bucket, applicable $7 guide envelope and $10 total. Use a conservative input bound including schema/prompt overhead, not an optimistic text-length estimate. Refuse requests whose bound exceeds 200K tokens. Cached and noncached inputs are accounted separately.
- Persist returned usage before consuming output. Reconcile actual cost when known; retain the maximum reservation when timeout/missing usage makes billing uncertain, until reconciled with provider records. A retry needs its own reservation and is allowed at most once. A circuit breaker opens after repeated failures; story 1.4 confirms provider-specific limits and accounting.
- Output is always a **proposal**. Providers never write events. The core validates the proposal, and the policy decides (AD-5).
- Untrusted text is passed as delimited data. Injection safety comes from validation, not from the prompt.
- Live calls require `EMBER_MODE=live` and `ALLOW_LIVE_EMBER=1`. CI never sets them.
- Trace: the private raw trace stays outside Git. The public export preserves usage and request linkage with explicitly marked redactions, never fake replacement calls. Confirm organizer acceptance of redactions before publication. `/trace` is operator-only; public demos use sanitized data.

## AD-5 Evidence policy (V1 §6)

- **Ingestion ladder (V1 §5.1).** Structured data (JSON-LD `Product`/`Offer`, manufacturer spec tables) is parsed deterministically first, as source assertions, with zero inference. Ember extracts only the predicates still missing, from unstructured text (reviews, lab tests).
- States: **Sourced** means an attributable excerpt supports the claim. **Corroborated** means it meets claim-type authority, or two or more origin clusters agree. **Disputed** means a credible unresolved conflict between qualifying sources. **Freshness is orthogonal**: current / stale / unknown, computed from the predicate horizon and `observed_at`.
- Authority by claim type: spec and compatibility → manufacturer; measured → controlled independent test; offer → dated retailer listing; experience → attributed, never universal.
- Independence = different `origin_cluster` (shared origin, not URL count). A link or citation is not corroboration.
- Excerpt validation (the text exists at the locator and contains the value) is necessary but **not** proof of entailment. That is why authority also applies.
- Decisions: `accepted`, `unsupported`, `disputed`, `abstained`, versioned `policy@1`. **High-impact claims** (compatibility, safety) are never auto-accepted in the hackathon; they abstain with "needs human review" (V1 §6). Spec and measured corrections that meet authority may auto-accept.
- Reviewer identity on every guide reads "Automated policy@1 (Ember-assisted)". It never implies human or expert review.

## AD-6 Ranking and rendering (V1 §6)

- `rank(assertions, offers, constraints, ranking@1)`. Hard constraints come first. A candidate with an **unknown hard attribute is ineligible**, with a reason. Soft criteria are normalized on fixed category reference scales with fixed weights per priority and an explicit minimum-coverage threshold in `ranking@1`. A missing soft attribute is shown as uncertainty and never scores as a pass. Below-threshold candidates cannot receive an unconditional top-pick label. Ties break on entity id.
- Each result stores the candidate set, weights, `ranking@n`, `policy@n`, the **data cutoff** (event high-watermark) and an explicit evaluation time for freshness, plus "why it wins" and bounded trade-off explanations. Historical rendering uses that recorded time, not the current clock.
- The truthful claim is "best among N evaluated candidates". **Affiliate and payment data are not ranking inputs** (enforced by type: `rank` never sees offer URLs or commission fields).
- `render_guide(log, guide, version?)` is pure, and the render hash is stored on `guide_version_published`.
- Dependencies: claim keys used, plus `(category, predicate)` keys, so a corrected or new claim on a product the guide did not cite still triggers re-evaluation (V1 §4.4). Each affected guide records either a new version or "unchanged because …".

## AD-7 Points (V1 §6 contribution policy)

`points(log)` is a pure fold over `points_awarded`/`points_revoked` (`points@1`). A novel verified claim earns 10, a correction 25, and a pick-changing correction 50. A duplicate, same-origin, unsupported, or rejected contribution earns 0. **One award per underlying decision, however many guides it updates.** A revocation is a compensating event. There are no upvotes.

## AD-8 API = future MCP tools (V1 §10.2)

Endpoints are named and shaped as the V1 MCP tools, so the post-hackathon MCP gateway is a thin adapter with no duplicated logic:

| Endpoint | Future MCP tool |
| --- | --- |
| `POST /api/resolve_intent` | `resolve_intent` (category, clarification questions, assumptions) |
| `GET /api/find_guides` | `find_guides` (coverage, freshness) |
| `POST /api/compare_products` | `compare_products` (candidates, ranking version, unknowns, trade-offs) |
| `GET /api/get_guide/:view[/v/:n]` | `get_guide` (current or immutable version, canonical URL) |
| `GET /api/explain_claim/:claim` | `explain_claim` (excerpts, origins, conflicts, dates) |
| `POST /api/propose_challenge` | `propose_challenge` (idempotent, never publishes directly) |
| `POST /api/build_guide` | hackathon-only build trigger (V1 `request_research` later) |

Guide/comparison responses carry abstention status, evidence ids and freshness; intent and challenge responses have typed status/progress results. One scoped SSE endpoint (`/api/stream`) exposes sanitized public progress, never raw event or trace rows. Rust types and generated schemas own these contracts; the React UI does not reimplement ranking or policy.

## AD-9 Source rights and fixtures (V1 §5.1, §7)

- Each registry entry records rights and permitted retention; unknown permission means do not redistribute. Retain a full snapshot privately only where allowed (`data/snapshots/`, gitignored). Otherwise retain permitted excerpts, hashes and locators and disclose the resulting replay limit. Short excerpts are not automatically licensed for redistribution.
- Test fixtures are either permitted excerpts or **synthetic documents labeled `SYNTHETIC` in their content and filename**. A synthetic fixture is never shown in the product or the demo as real evidence.
- The fetch sandbox allows public HTTP(S) only. It resolves and checks DNS on every redirect, blocks private, link-local, and metadata addresses, and limits redirects (3), time (10 s), bytes (2 MB), and decompressed size (8 MB). It honors robots.txt.

## AD-10 Deferred with seams (V1 roadmap)

| V1 element | Hackathon | Seam kept |
| --- | --- | --- |
| petgraph working graph, CSR snapshots | not built | `dependencies` table and claim keys use stable ids that map to dense ids later |
| Laconic research planner, MCTS | not built | `DecisionProvider` + `build_guide` pipeline steps typed with budget and stop condition |
| MCP server, ChatGPT/Claude/Meta adapters | not built for the hackathon; read-only MCP is a V1 weeks 1–4 deliverable | AD-8 contracts; MCP auth/transport/conformance are still real future work |
| Public contributor auth, moderation queue, appeals | controlled operator demo only; no anonymous public writes | `actor_ref` + `private_*` tables and challenge status; authenticated/quarantined contributions are a public-beta release gate |
| Relations (compatibility, kits) | not built | `predicates.claim_type = compatibility` → abstain policy |
| FTS5 search | not built | `find_guides` endpoint |
| Ads, affiliate | explained only | offers carry plain vendor URLs; ranking can't see commercial data |
| Source deletion, takedown | no public redistribution of unapproved source content; full workflow before public beta | rights-aware evidence references and removable content storage, not immutable full documents |

## Operational and public-release boundary

Run one persistent Linux host with local SQLite WAL, migrations and bounded writer concurrency. Back up the database through SQLite's backup mechanism and test restore before publication (story 7.3); never copy a live WAL database as an ordinary file backup. Public snapshot serving may be read-only. Paid research, challenges, trace access and cookie identity remain operator-controlled in the hackathon. Protect each sensitive route when introduced; bind local-only unless an operator access gate is configured, and disable mutations/paid calls in anonymous public mode. Story 6.3 audits this boundary, secure rendering, request limits and mutation-origin checks before public exposure. A pseudonymous cookie is attribution for a demo, not authentication or proof of reputation.
