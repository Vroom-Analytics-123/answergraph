# Architecture spine: AnswerGraph (hackathon build)

Decisions more than one epic must adopt. Each has an id (`AD-n`) that stories cite. Keep this short; detail belongs in code and tests.

## AD-1 Stack and layout

- TypeScript (strict), Node 22 LTS, pnpm, one SvelteKit app that serves both the UI and `/api/*`.
- Persistence: `better-sqlite3`, one file `data/answergraph.db`. Tests use a temp file per test.
- Validation: `zod`. JSON Schemas for Ember structured output are generated from the same zod schemas (`z.toJSONSchema`), so no schema exists twice.
- Ember transport: plain `fetch` to `https://api.meta.ai/v1/responses`. No SDK.
- Layout:

```
src/lib/core/        # deterministic, no I/O except the db handle: events, facts, policy, ranking, render, points
src/lib/ember/       # the only module that talks to Meta Model API: client, trace, spend guard, prompts
src/lib/sources/     # registry, retriever, cache, html→text
src/routes/          # SvelteKit pages + /api endpoints (thin: parse → core → respond)
tests/unit/          # vitest, one file per core module
tests/e2e/           # playwright functional specs
tests/demo/          # playwright *.demo.spec.ts that produce PR GIFs
tests/fixtures/      # source snapshots, Ember fake responses
```

The core boundary keeps the service MCP-ready later (source §3.2) without building MCP now.

## AD-2 Event log contract

Table `events(seq INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE, idem_key TEXT UNIQUE, type TEXT, schema_version INTEGER, ts TEXT, actor TEXT, payload JSON)`.

- `UPDATE` and `DELETE` raise errors through SQLite triggers. Corrections are new events.
- `append(events[], idemKey)` runs in one transaction. When an `idem_key` already exists, it returns the original result and writes nothing.
- `actor` is a pseudonymous contributor id. Display names and any operational data live in a separate mutable `operational_*` table, never in the log (source §3.2 "no private data").
- Event types (v1): `source_retrieved`, `fact_added`, `guide_created`, `guide_version_published`, `challenge_submitted`, `ember_verdict_recorded`, `decision_made`, `points_awarded`.
- `ts` is injected through a clock parameter, so tests and replay are deterministic.

Every read model (pool, states, guides, points) is a pure function of `events ORDER BY seq`. Materialized caches are allowed only if a replay test proves equality.

## AD-3 Typed fact

```ts
Fact = { fact_id, subject_id, predicate, value: number|string|boolean, unit: string|null,
         qualifiers: Record<string, string|number|boolean>, source_id, source_excerpt,
         observed_at, last_checked, freshness_class, claim_type }
```

- `predicate` comes from a closed per-category vocabulary (cameras: `weight`, `price`, `battery_shots_cipa`, `sensor_mp`, `video_max_res`, `video_max_fps`, `ibis`, `weather_sealed`, `mount`, ...). The vocabulary maps each predicate to a `claim_type` (spec / measured / price / availability / compatibility) and a `freshness_class`.
- Canonical units: g, mm, USD, shots, MP, fps. The normalizer converts oz, lb, in, and other currencies with fixed rates, recorded with the rate.
- Fact identity for dedup is `hash(subject_id, predicate, normalized value, unit, sorted qualifiers)`. Same identity from a new independent source adds corroboration, not a new fact.

## AD-4 Ember client contract

`ember.call({ purpose, schema, instructions, untrustedDocs[], maxOutputTokens, idemKey }) → { ok, data } | { ok:false, reason }`

- Model is hard-coded `muse-ember-1.0`. Reasoning effort is set explicitly (start `"low"`; spike 1.4 confirms).
- Structured output uses the zod-derived schema. The response is parsed with zod, so a schema mismatch counts as malformed.
- Order of operations: spend guard (pre-call worst case) → request with a timeout → write the trace row (including on failure) → validate. Malformed or timeout output gets one retry, then `{ok:false}`.
- Transport is injected: `live` (fetch) or `fake` (fixtures keyed by purpose and input hash). Only `live` writes to the submission trace (`data/trace.db`). `fake` writes to an in-memory trace so tests can assert on it (constraint C3).
- `EMBER_MODE=live` additionally requires `ALLOW_LIVE_EMBER=1`. CI never sets it.
- Untrusted documents are passed in a delimited data block, and instructions say the content is data. Injection resistance does **not** rely on the prompt: Ember output can only propose facts or verdicts, and code validates every proposal (AD-5, AD-6).

## AD-5 Evidence and publish policy

A pure function `policy(claim_type, existing_evidence[], new_evidence, verdict?) → decision`.

- Authority by claim type (HTML §2): spec → manufacturer domain; measured → registry domains tagged `independent_lab`; price → dated retailer listing; compatibility → manufacturer or reproducible test.
- Independence: different registrable domain **and** different normalized content hash (syndicated copies don't corroborate).
- State: Corroborated = an authoritative source, or 2+ independent sources agree. Disputed = a qualifying contradiction is unresolved. Otherwise Sourced.
- Decisions: `accepted`, `unsupported`, `disputed`, `abstained`. Policy version string `policy@1`.

## AD-6 Ranking and rendering

- `rank(pool, constraints, rankingPolicy) → ordered candidates with per-criterion scores and exclusion reasons`. Hard constraints filter (budget, max weight). The priority sets fixed weights. Ties break on `subject_id`. Version string `ranking@1`.
- `renderGuide(log, guideId, version?) → GuideView`. A guide is `{question, category, constraints, locale}` plus the facts the dependency index links to it.
- The dependency index is derived from the log: a guide depends on every fact about its candidate subjects for the predicates its ranking uses.
- `guide_version_published` stores the inputs (fact ids, `ranking@n`, `policy@n`) and the output pick, so replay can assert reproduction.

## AD-7 Points

`points(log) → Map<actor, {total, facts, edits}>`. Awards are emitted as `points_awarded` events on decisions, with `idem_key = decision id`. Totals are always recomputed from events. Values (`points@1`): new useful fact 10, correction 25, correction that changes a pick 50, duplicate, unsupported, or rejected 0.

## AD-8 Live updates

Build progress and version bumps reach the browser over Server-Sent Events from one `/api/stream` endpoint, carrying event-log rows. No websocket and no client state library.
