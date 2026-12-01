# Under the hood

This page is the runtime map for AnswerGraph: what runs, which boundary owns each decision,
how a request becomes a saved guide or an unverified lead, and where the cost and trust limits
sit. It describes the current `main`, including what is deliberately not implemented.

For the shopper-facing walkthrough, read [How a guide is built](how-guides-work.md). For the
exploration contract, read [Discovery API](discovery-api.md) and [Free discovery search](search.md).

## 1. System at a glance

AnswerGraph is one Rust/Axum process serving a React/Vite frontend, a JSON API and an MCP
endpoint, with two SQLite databases on local disk. There is no second service, queue or model
provider at runtime.

| Component | Path | Responsibility |
| --- | --- | --- |
| Shopper UI | `web/` | Comparison, guide evidence, corrections, exploration, local offers, trace |
| HTTP + MCP API | `crates/api/` | Routes, operator sessions, request validation, persistence, response shaping |
| Domain core | `crates/core/` | Append-only event store, excerpt gate, deterministic ranking, money/time types |
| Providers | `crates/providers/` | Ember client, spend guard, trace ledger, fake transports |
| Sources | `crates/sources/` | Registry and rights, fetch sandbox, readable text, free discovery search |
| Extraction worker | `crates/extract/` | Structured-first extraction library; merged, not yet wired into `build_guide` |
| Hosting package | `deploy/cloudflare/` | Worker → Durable Object → container with a read-only guide snapshot |

Runtime state lives under the ignored `data/` directory: `guides.db` for domain events and
`trace.db` for the spend/trace ledger. `EMBER_MODE=fake` uses temporary databases and labeled
fixtures; `EMBER_MODE=live` uses the persistent files and requires the provider gates below.

## 2. Request flows

### Camera guide build

1. **Intent** — `resolve_intent` maps the shopper's words to a known camera subject and
   criteria without a model. Ambiguity is asked back, not guessed.
2. **Retrieval** — the retriever fetches exactly three reviewed English Wikipedia articles
   (Canon EOS R50, Sony a6700, Fujifilm X-T5) from the approved registry. Every hop is
   re-validated against the allowlist; bodies, timeouts and decompression are bounded.
3. **Extraction proposal** — one traced `muse-ember-1.0` request proposes facts from the
   supplied text. The model returns a proposal, not a published fact.
4. **Deterministic gate** — each fact must quote text that exists in the stored page, belong to
   that page's subject, and carry a compatible value, unit and scope. A failed check rejects the
   fact; missing data stays unknown.
5. **Ranking** — fixed weights score accepted facts against the stated priority. Missing
   criteria reduce coverage instead of being invented. This step makes no model call.
6. **Persistence** — the guide is an immutable event-stream version with source attribution,
   content hashes, retrieval time, coverage and gaps. A saved version is never mutated in place;
   preference re-ranking is computed on read.

### Product exploration

1. **Plan** — one traced Ember request turns a free-form query into a category, up to eight
   candidate products, up to twelve typed criteria and one to five search queries. Every
   candidate and criterion is marked unverified.
2. **Research** — at most two free keyless Exa searches (category and product) run on an explicit
   action. At most five leads are kept with URL, title, excerpt, receipt time and
   `unverified: true`. A partial search keeps what succeeded and names the failed query; both
   failing returns an error and stores nothing.
3. **Plan-time sources** — after the plan validates, one bounded free search runs on its first
   query and up to five unverified leads are saved in `plan.sources` with `sources_status`. A
   failed or empty search still saves the plan with `sources: []`; the typed outcome distinguishes
   `empty` from `no_usable_results`, `rate_limited`, `timeout` and the other failures. Reopening
   replays the stored plan and leads with `search_requests: 0`, never searching again.
4. **Local offers** — an optional, consented step accepts only a coarse city or postcode, never a
   street address or GPS. It runs one search, does not store the location or the offers, and a
   reload drops them.

### MCP

`POST /mcp` uses stateless Streamable HTTP with JSON responses. Browser, REST and MCP share one
dispatcher, so authorization and validation do not diverge. Reads and deterministic re-ranking
are open in the public snapshot; builds, challenges, exploration and local offers require the
operator bearer token or browser session.

## 3. Model boundary

`muse-ember-1.0` is the only runtime model, called through `crates/providers/src/ember_client.rs`
at `https://api.meta.ai/v1/responses`. It has three narrow jobs:

- plan an exploration,
- propose numeric facts from supplied source text,
- assess whether an excerpt supports a proposed correction.

It proposes unverified exploration candidates and criteria, but it does not select accepted
products, write guide prose, rank accepted facts or publish anything. A candidate remains a
suggestion, not a verified choice. There is no fallback model, embedding service or second
provider. Coding assistants and MCP clients bring
their own models and spend; the application does not call them.

Every request goes through the same client:

- **Reserve first** — the spend guard reserves a worst-case cost before transport.
- **Trace every real call** — the trace ledger records usage and cost before the result is used.
  Fake transports are labeled fixtures and never enter the operational trace as real spend.
- **Gate live mode** — live calls require `EMBER_MODE=live`, `ALLOW_LIVE_EMBER=1`, an approved
  bucket and an absolute `EMBER_TOTAL_CEILING`. Fake mode is the default everywhere, including
  CI.
- **Fail closed** — malformed or incomplete answers are rejected, not repaired into a result.

## 4. Data and persistence

`crates/core/src/store.rs` is an append-only event store on SQLite in WAL mode.

- Each stream has a revision; an append names the expected revision, so concurrent writers cannot
  silently overwrite each other.
- Idempotency keys make a repeated command replay its stored events instead of running again.
- Guide versions, exploration plans, research leads and correction decisions are events, not
  mutable rows. Public views are projections of those events.
- `trace.db` is a separate ledger for spend and real model calls. Public packaging ships a fresh,
  empty ledger and a snapshot containing only published guide versions.

Full source text is cached privately only when the registry grants `SnapshotOk`; `ExcerptOnly`
text stays in memory and unknown rights are refused. Operational databases, caches and traces are
not committed.

## 5. Trust boundaries

**Registry and rights.** `crates/sources/src/registry.rs` separates approved entries from
proposals. An entry with `Rights::Unknown` is refused before any network call, and a proposed
entry cannot be fetched until a person reviews it.

**Fetch sandbox.** `crates/sources/src/retriever.rs` allows only HTTP(S) on ports 80/443, refuses
credentials in URLs, resolves a host once, refuses private, loopback, link-local and metadata
addresses, re-validates every redirect hop against the allowlist, checks robots rules, and bounds
encoded and decompressed bodies. Redirects cannot widen an allowlisted path into a different
license or host.

**Discovery search.** `crates/sources/src/search.rs` makes one fixed request to Exa's official
keyless MCP endpoint, `web_search_exa`, with a fixed product-evidence objective. Query is bounded
at 512 characters, results at five, excerpts at 2,000 characters, the body at 1 MiB and the call
at 15 seconds. Result URLs are checked for HTTPS, credentials and local/private literal hosts as
presentation hygiene only; the module never fetches them, so this is not a DNS-public guarantee
and it does not weaken the retriever policy. Rate limits, timeouts, empty results, unusable URLs
and malformed responses are distinct typed errors, never a fabricated fallback.

**Validation gate.** Model output is a proposal. The excerpt gate in `crates/core/src/excerpt.rs`
checks the quote, subject, value, unit and scope against stored text. A model cannot promote a
community source or publish a correction by itself.

**Operator boundary.** Writes require a bearer token or a short-lived browser session. The public
Cloudflare snapshot has no operator token, no model key and no outbound internet from the
container, so write routes and paid calls fail closed.

## 6. Cost model

| Item | Unit cost | Observed / bound |
| --- | --- | --- |
| Ember input | $0.10 per 1M tokens ($0.004 cached) | One guide extraction recorded 10,866 input / 1,244 output tokens, $0.001709 |
| Ember output | $0.50 per 1M tokens | Correction assessment recorded $0.000390 |
| Long context | 3× the standard rates above 200K input tokens | Refused above the model's 200K input limit |
| Discovery search | $0 at the free keyless limit | At most 1 search per plan, 2 per research action; 1 per local-offer action |
| Ranking, validation, replay | $0 | Deterministic Rust, no model call |
| Hosting | Local $0; Cloudflare charges once deployed | Container measured 14–23 MiB RSS against the 256 MiB lite limit |

The spend guard reserves worst-case cost before each call and reconciles the ledger after it.
That ceiling holds for one preserved and reconciled authoritative ledger: a missing or replaced
ledger starts a fresh one, so this is not a provider-account-wide or global cap. The default
hackathon envelope is $10 total; the hosted Fly shape is explicitly configured for $25 and keeps
one ledger on a persistent volume. Concurrency and restart durability are covered by the ledger
tests, not yet by a live deployment. Search is free at the keyless limit but still rate-limited.

## 7. Deployment shapes

- **Local development** — `pnpm dev` builds the frontend and serves Axum on loopback. Live model
  work stays behind the provider gates.
- **Review portal** — the Amp service runs the explicitly synthetic fixture server. It cannot
  invoke paid inference, and its guides disappear on restart.
- **Cloudflare package** — a Worker routes one fixed Durable Object name to a container. The
  container has `enableInternet: false`, no operator token and no model key, serves only a
  snapshot of published guides, and writes are refused. The image, Worker path and 20 read/deny
  checks have been exercised locally; it is **not deployed**.

## 8. Current limits

- SQLite WAL is a single-host authority. Multiple API instances or high write concurrency would
  need a server database; that is not implemented.
- The free keyless search endpoint has no SLA and shared rate limits. Predictable coverage or an
  SLA may require a keyed paid plan; that is a recommendation, not implemented here.
- Ember's production availability and pricing are the gating unknown for scale. The
  `DecisionProvider` boundary allows an explicit replacement, but a silent runtime fallback is
  forbidden.
- Plan-time `plan.sources` leads are saved by the API and shown by the shipped exploration UI in
  its own plan-leads section, with the typed `sources_status` outcome. Research returns the
  canonical bounded view: category leads, then the plan's saved leads, then new product leads,
  URL-deduplicated and capped at five. The UI hides any research lead whose URL is already on the
  plan, so one page never appears twice. When research returns only pages already on the plan, the
  UI says there is nothing new to show rather than reporting a failed or empty search.
- The plan's one search is a single attempt with no retry; its typed `sources_status` records the
  outcome instead of retrying or failing the plan.
- Accepted correction publication, reputation, expert profiles, ads and payments are not
  implemented.
- No public deployment, signed-in Claude conversation, total-token-savings claim or
  decision-quality benchmark is established.

## 9. Where to look

- `crates/api/src/lib.rs` — routes, operator sessions, mode wiring.
- `crates/api/src/research.rs` — camera retrieval, extraction, validation, corrections.
- `crates/api/src/explore.rs` — planning, research, local offers, replay.
- `crates/core/src/store.rs` — append-only events, revisions and idempotency.
- `crates/core/src/excerpt.rs` — the fact/excerpt gate.
- `crates/core/src/ranking.rs` — deterministic scoring and coverage.
- `crates/providers/src/ember_client.rs` — the model client and provider gates.
- `crates/providers/src/spend_guard.rs` — reservations, ledger and ceilings.
- `crates/sources/src/registry.rs` — approved sources and rights.
- `crates/sources/src/retriever.rs` — the fetch sandbox.
- `crates/sources/src/search.rs` — free discovery search.
- `deploy/cloudflare/README.md` — the read-only hosting package.
