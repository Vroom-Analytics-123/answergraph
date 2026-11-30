# Discovery API: product exploration planning, research and local offers

`POST /api/explore/plan` turns a free-form shopping query into a saved exploration plan, then runs
one bounded free search for its first query and keeps up to five unverified leads with it.
`POST /api/explore/{id}/research` then runs two free web searches for a saved plan and persists
further unverified leads. `POST /api/explore/{id}/local-offers` is a separate, explicit local
search that uses a coarse city/postcode and is never stored. Planning and research retrieve no
accepted prices or offers; every lead stays unverified.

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
- `plan.search_queries[]` — at most five bounded queries; the first is searched once during
  planning and the rest remain available to research.
- `sources[]` — up to five unverified leads from one free search of the plan's first query. Each
  carries `source_id`, `kind: "product_evidence"`, the `query`, `title`, `url`, a bounded `excerpt`,
  `observed_at` (the search receipt time), `unverified: true`, and `synthetic`. There are no price,
  stock or rating fields: a retailer or marketplace page is an unverified dated lead, never
  confirmed stock or price and never an authority ranking.
- `sources_status` — the typed outcome of that one search: `{"outcome", "query", "returned",
  "detail"}`. `ok` means usable leads; `empty` means a valid empty result set; `no_usable_results`
  means records arrived but none could be shown; `rate_limited`, `timeout`, `http_status`,
  `malformed_response`, `service_error`, `tool_error`, `response_too_large` and `transport` mean
  the search failed. A failed search still returns HTTP 200 with `sources: []`.
- `search_requests` — `1` when the plan was created; `0` on a replay, which runs no search.
- `local_offers` — always `{"status":"not_requested","offers":[]}`. The endpoint accepts no
  location; location is a separate, explicit local-offer action.
- `ember` — `model`, `purpose`, `mode`, `trace_id`, `cost_usd`, `network_attempts`, `retried`,
  `replayed`, `ok`. `mode: "synthetic"` means a recorded fixture replaced the model; it is not a
  live Ember result.
- `limits` — `max_model_requests: 1` counts logical planning requests; `max_network_attempts: 3`
  allows the existing client's one timeout/unreachable retry plus the single plan-time search; plus
  the product/criteria/query/source bounds. `ember.network_attempts` reports what actually
  happened.

`GET /api/explore/{exploration_id}` returns the same shape with `replayed: true` and
`search_requests: 0`; it never searches again. Both routes, and the MCP tool `plan_exploration`,
require the operator credential; a production snapshot without one refuses them.

## Research stage

`POST /api/explore/{id}/research` (empty body or `{}`, at most 1 KiB) and
`GET /api/explore/{id}/research` acquire or read bounded discovery leads for a saved plan. The MCP
tool `research_exploration {exploration_id}` calls the same code. Both routes and the tool require
the operator credential; a production snapshot without one refuses them.

Exactly two free searches run, never a model call and never a location:

1. the category query `"<category label> Wikipedia"`;
2. the plan's first `search_queries` entry (or `"<category label> review"` when the plan has none).

At most five leads are kept. Category leads are reserved first (at most two), then the plan's saved
leads, then new product leads fill the budget; URLs are deduplicated, so one page never appears
twice. This makes `research.sources` the canonical API view, keeping saved plan evidence alongside
new research. The shipped UI shows `plan.sources` in its own plan-leads section with the typed
`sources_status` outcome and hides any research lead whose URL is already on the plan, so the same
page is not shown twice; research made only of plan pages reads as "nothing new to show", not a
failed search. Each lead carries `source_id`, `kind`
(`category_metadata` or `product_evidence`), the `query`, `title`, `url`, a bounded `excerpt`,
`observed_at` (the search receipt time, not the page's date), `unverified: true`, and `synthetic`.
There are no price, stock or rating fields. A record with a blank title or excerpt is dropped
rather than stored or filled in; if every record is unusable, `status` is `empty` and `sources`
is `[]`.

`status` is `complete` when both queries succeed, `partial` when one fails, and `empty` when both
succeed with no usable leads. Failures are disclosed in `queries[]` and `errors[]` with stable
kinds such as `rate_limited`, `timeout`, `malformed_response`, `http_status` and
`no_usable_results`; raw provider text is never returned. When both queries fail, the endpoint
returns `502 {"error":"search_failed"}` and persists nothing.

Research is one `exploration_sources_retrieved` event on the same `exploration:{id}` stream,
written with an idempotency key derived from the exploration id. A repeat POST or a GET replays
the stored view with `replayed: true` and `search_requests: 0`; it runs no further searches.

## Local offers

`POST /api/explore/{id}/local-offers` runs one free retailer search for a saved plan, only after
the caller explicitly consents. The MCP tool `search_local_offers` calls the same code. There is
no GET route: local search has no durable replay.

```json
{"city":"Oakland","postcode":"94612","country":"US","consent":true}
```

- `consent` must be `true`; otherwise `422 {"error":"consent_required"}`.
- `country` is required and must be a two-letter ISO code (case-insensitive).
- At least one of `city` or `postcode` is required. `city` is 2–64 letters, spaces, hyphens,
  apostrophes or periods. Postcodes are country-specific: US ZIP (`94612`) or ZIP+4
  (`94612-1234`), Canadian (`K1A 0B1`) and UK (`SW1A 1AA`) shapes. A postcode with an
  unsupported country is refused, but the caller may still search with city only. Arbitrary text
  is never treated as a validated postcode, so a numbered street address cannot travel in this
  field. Invalid input is `422 {"error":"invalid_location"}`; unknown fields and malformed bodies
  use the plan's `invalid_arguments`/`invalid_json`/`request_too_large` errors.
- Both routes and the tool require the operator credential; a production snapshot without one
  refuses them with `401 operator_sign_in_required`.
- Unknown or unsaved exploration: `404 {"error":"exploration_not_found"}`.

The request makes exactly one free search through the same fixed Exa endpoint as research, with
the category label plus the sanitized location. It makes no model call, fetches no result URL and
uses no location beyond that outbound query. Search failures return
`502 {"error":"local_search_failed","kind":"..."}` with the same stable kinds as research
(`rate_limited`, `timeout`, `malformed_response`, `http_status`, ...) and no provider text.

Response:

```json
{
  "exploration_id": "explore-...",
  "status": "ok",
  "synthetic": true,
  "sources": [
    {
      "source_id": "src-...",
      "kind": "retailer_lead",
      "title": "...",
      "url": "https://...",
      "excerpt": "...",
      "observed_at": "RFC3339 receipt time",
      "unverified": true,
      "synthetic": true,
      "price_cents": 27999,
      "currency": "USD"
    }
  ],
  "limits": {"max_search_requests": 1, "max_source_leads": 5},
  "search_requests": 1,
  "note": "Local leads are unverified snippets ..."
}
```

- At most five retailer leads, deduplicated by URL. `status` is `ok` or `empty`.
- Every lead is an unverified snippet with its original URL, title, excerpt and receipt time.
- `price_cents` and `currency` appear only when the title/excerpt carries exactly one explicit
  currency marker (`US$`/`CA$`/`USD`/`CAD`/`£`/`€`) and one parseable amount with at most two
  decimals. A bare `$` is ambiguous across USD/CAD/AUD and is omitted. Ranges (`$299-399`),
  recurring payments (`USD 249/month`), a second price and unsupported formats omit the price
  rather than guessing. Variants are not inferred, and no field claims stock, availability or a
  current/confirmed price.
- The response never echoes the location; the caller already has what it sent.

### No durable local-search replay

Local search appends no event, writes no model trace and logs no location or query. The location
exists only in the request body, the one outbound search query and the transient response. Repeating
the POST runs another free search; there is no stored result to replay. This is deliberate: a
location is personal data and must not enter the append-only store.

Fake mode uses a synthetic retailer transport through the real parser: two leads with explicit USD
prices, one with an explicit US$ range (omitted), one with a recurring USD amount (omitted) and one
with an explicit CAD price. Every lead is labeled `synthetic: true`; no request reaches Exa.

## Persistence and spend

A plan is one `exploration_planned` event on the `exploration:{id}` stream in the existing
EventStore. The id derives from the idempotency key; the event stores the request hash so a key
reuse with a different query conflicts instead of overwriting. Concurrent identical requests are
serialized by the existing research lock: the first persists, the others replay.

Fake mode is the default and serves only recorded fixture queries
(`cordless vacuum for pet hair under $300`, `dyson v15 detect vs shark stratos cordless vacuum`,
`robot vacuum under $400 for pet hair`, `cordless vacuum with no usable snippets`,
`cordless vacuum with no search leads`). Any other fake-mode query returns
`422 synthetic_fixture_unavailable` with no model call. Fake-mode planning and research also run a
synthetic search transport through the real parser, so every lead is marked `synthetic: true` and
no request reaches Exa. Live mode uses the existing traced `EmberClient` and the free keyless
search dependency; it was not exercised for this slice.

The plan's one search is a single attempt with no retry; its typed outcome is saved in
`sources_status` with the plan, so a replay never searches again. Old saved plans without
`sources`, `sources_status` or `search_requests` still read and research correctly.

The client allows one logical request but may retry a timeout or unreachable endpoint once, within
its own reservation. `ember.network_attempts` reports the actual attempts, so a retry is visible
rather than hidden.

## Deliberate boundaries and deviations

- The plan lives in its own exploration stream and event type rather than a guide version: it has no
  ranked result, evidence or publication decision, and mixing it into guide views would imply
  verification the plan does not have.
- Product candidates use `title`, not `name`, because the event store's privacy policy refuses any
  payload field named `name`. The policy is reused to refuse personal-data queries before spend.
- No offer or location code is included. Leads are snippets, not offers: a retailer snippet is an
  unverified price lead, and local offers remain a separate, explicit later action. Until then
  `local_offers` stays `not_requested` and no price is shown as accepted.
