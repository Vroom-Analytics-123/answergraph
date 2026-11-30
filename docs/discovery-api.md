# Discovery API: product exploration planning

`POST /api/explore/plan` turns a free-form shopping query into a saved exploration plan. This is
the first discovery slice: planning only. It does not retrieve sources, prices or offers yet.

## Contract

Request (operator credential required, body at most 8 KiB, no unknown fields):

```json
{"query":"cordless vacuum for pet hair under $300","idempotency_key":"optional-1"}
```

- `query` is trimmed and its whitespace collapsed, then bounded to 3–512 characters. A query that
  looks like an email address or phone number is refused because the event store refuses personal
  data; it is refused before any model request.
- `idempotency_key` is optional, 1–128 characters of `[A-Za-z0-9_-]`. Without it the key is derived
  from the normalized query, so repeating a query replays the saved plan.
- The same key with a different query returns `409 idempotency_conflict`.

Response: see `docs/demos/discovery-api.gif` for the exact rendered shape. The important fields:

- `plan.category` — a slug and label.
- `plan.products[]` — candidate products to research. `title`, `kind` (`named_model` or
  `category_example`), `aliases`, `reason`, and always `verified: false`. There are no price,
  stock or rating fields anywhere in a plan.
- `plan.criteria[]` — typed criteria with `origin` (`query` = the shopper stated it, `suggested` =
  Ember proposed it) and always `verified: false`. `price_max` carries `amount_cents` and a
  three-letter `currency`; `numeric_min`/`numeric_max` carry `number` and `unit`; `use_case` and
  `feature` carry `text`.
- `plan.search_queries[]` — at most five bounded queries for the later retrieval stage.
- `sources` — always `[]` in this slice. Nothing is presented as Wikipedia-researched or otherwise
  sourced until retrieval returns source IDs and excerpts.
- `local_offers` — always `{"status":"not_requested","offers":[]}`. The endpoint accepts no
  location; location is a separate, explicit local-offer action.
- `ember` — `model`, `purpose`, `mode`, `trace_id`, `cost_usd`, `network_attempts`, `retried`,
  `replayed`, `ok`. `mode: "synthetic"` means a recorded fixture replaced the model; it is not a
  live Ember result.
- `limits` — `max_model_requests: 1` counts logical planning requests; `max_network_attempts: 2`
  allows the existing client's one timeout/unreachable retry; plus the product/criteria/query/source
  bounds. `ember.network_attempts` reports what actually happened.

`GET /api/explore/{exploration_id}` returns the same shape with `replayed: true`. Both routes, and
the MCP tool `plan_exploration`, require the operator credential; a production snapshot without one
refuses them.

## Persistence and spend

A plan is one `exploration_planned` event on the `exploration:{id}` stream in the existing
EventStore. The id derives from the idempotency key; the event stores the request hash so a key
reuse with a different query conflicts instead of overwriting. Concurrent identical requests are
serialized by the existing research lock: the first persists, the others replay.

Fake mode is the default and serves only recorded fixture queries
(`cordless vacuum for pet hair under $300`, `dyson v15 detect vs shark stratos cordless vacuum`).
Any other fake-mode query returns `422 synthetic_fixture_unavailable` with no model call. Live mode
uses the existing traced `EmberClient` and the same environment gates and spend caps as guide
building; it was not exercised for this slice.

The client allows one logical request but may retry a timeout or unreachable endpoint once, within
its own reservation. `ember.network_attempts` reports the actual attempts, so a retry is visible
rather than hidden.

## Deliberate boundaries and deviations

- The plan lives in its own exploration stream and event type rather than a guide version: it has no
  ranked result, evidence or publication decision, and mixing it into guide views would imply
  verification the plan does not have.
- Product candidates use `title`, not `name`, because the event store's privacy policy refuses any
  payload field named `name`. The policy is reused to refuse personal-data queries before spend.
- No search, offer, or location code is included. The `answergraph_sources::search` dependency and
  local-offer design land in later slices; until then `sources` stays empty and no price is shown.
