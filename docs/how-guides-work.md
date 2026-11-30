# How AnswerGraph builds a guide

AnswerGraph is not a web crawler or a general search engine. A guide starts from a small, reviewed source set and is built by one model with a narrow job; deterministic Rust decides what is accepted and how candidates rank. This page follows one recorded guide from intent to saved version.

## 1. Intent first, without a model

`resolve_intent` turns a shopping sentence into camera constraints — primary use, priority and an optional budget — with no model call. When the request is ready, the guide id is a hash of those constraints, so the same request returns the saved guide (`reused: true`) without retrieving sources or calling Ember again.

The recorded example began with "A camera for photos; image quality matters most." No budget was supplied, so the guide records "no budget ceiling" as an assumption instead of inventing a price limit.

## 2. Sources come from a fixed allowlist, not discovery

`crates/api/src/research.rs` defines three cameras and exactly one source URL each:

| Camera | Source URL |
| --- | --- |
| Canon EOS R50 | `https://en.wikipedia.org/wiki/Canon_EOS_R50` |
| Sony a6700 | `https://en.wikipedia.org/wiki/Sony_%CE%B16700` |
| Fujifilm X-T5 | `https://en.wikipedia.org/wiki/Fujifilm_X-T5` |

`documents()` builds a separate `Registry::from_cameras` registry where each entry is `Review::Approved` with `Rights::SnapshotOk`, then calls the real `Retriever` on exactly those URLs. The fetch sandbox allows only registry hosts, checks `robots.txt`, refuses redirects (`max_redirects: 0`) so an article cannot widen into another path, and bounds time and body size. Full text is cached privately only because the rights are `snapshot_ok`.

Every source keeps its license (CC BY-SA 4.0), license policy, publisher, retrieval time, content hash and snapshot id; per-URL failures are returned as `source_errors` rather than hidden.

For guide retrieval, this is deliberately not:

- a search engine, sitemap walker, discovery service or link-following crawler;
- an LLM choosing which products or URLs to fetch;
- manufacturer specifications, independent tests or retailer offers. Those candidates live in `Registry::proposed()` as `Review::Proposed` with `Rights::Unknown`, and the retriever refuses them (`PendingReview`).

`find_guides` searches guides already saved in the event store, not the web. The separate exploration flow in the next section runs bounded free searches, but it never fetches a result URL and its leads never become guide facts.

## 3. Exploration is a separate flow

A query outside the fixed three-camera set goes to `/explore`, not to guide building. One planning request to `muse-ember-1.0` returns a category, up to eight candidate products, up to twelve criteria marked `query` (the shopper stated it) or `suggested`, and one to five search queries. Candidates and criteria are `verified: false`, and the plan contains no price, stock or measured specification.

A separate research action runs at most two searches through Exa's free keyless MCP endpoint — `"<category> Wikipedia"` and the plan's first product query — and keeps at most five leads. At most two are reserved for category context; product leads fill the rest of the five-lead budget, so all five can be product leads. It never fetches a lead's URL and makes no model call. Each lead stores its query, title, URL, a bounded excerpt and the search receipt time, and is marked `unverified`. Plans and leads persist; reopening replays them with zero searches.

Leads do not feed the guide. The three-camera accepted-fact guide above is a separate flow: nothing from exploration becomes a guide fact, a ranking input or an accepted price.

Local offers are an optional, explicit step in the browser, REST and MCP on a saved plan. The form stays disabled until consent; the API requires `consent: true`, accepts only a coarse city or postcode plus an ISO country (never a street address or GPS), and runs one free search with no model call. AnswerGraph does not store the location or the leads — no event, no replay — and a reload drops them. The search query goes to Exa, the outbound search provider. A price appears only from a snippet that states one exact amount, and it is not a stock guarantee.

Fake mode serves four recorded queries and a synthetic search transport; any other query is refused, and every response is labelled `synthetic`. No live exploration run is recorded. The UI demo is `docs/demos/explore-ui.gif`; the module-level `docs/demos/discovery-search.gif` replays two real free searches made without a key.

## 4. One Ember extraction request per new guide

A new guide makes one extraction request carrying up to 18,000 characters of each document to `muse-ember-1.0`. The instructions restrict it to three numeric predicates: weight in grams with an explicit battery/lens scope, sensor megapixels, and 4K frame rate with the exact recorded value. Prices, IBIS, inferred units, ambiguous scopes and facts from another camera are excluded. Documents are treated as untrusted data, and the schema allows at most 12 facts.

The model client can retry a timeout or an unavailable response, and every attempt is reserved and can cost; the recorded run made exactly one attempt. Ember returns a proposal. It may propose unverified exploration candidates, but it does not select accepted products, write the guide's prose or set the ranking. There is no fallback model, embedding service or second provider, and the coding assistant that wrote this repository is not part of the runtime.

## 5. Rust decides what is accepted

Each proposed fact must pass all of these checks before it becomes guide evidence:

- the subject id and source URL match the retrieved document;
- `observed_at` equals the build timestamp supplied to Ember — in the recording `2026-11-30T02:31:29Z`, not the sources' earlier `retrieved_at` (`2026-11-30T02:21:33Z`);
- the excerpt is at most 1,500 characters and contains the exact number next to the matching unit;
- weight is 100–3000 g and the excerpt says the figure includes the battery and excludes the lens;
- sensor resolution is 1–200 MP;
- 4K frame rate is 1–240 fps, the excerpt mentions 4K, and it is at most 30 fps or the excerpt mentions a crop; Sony above 100 fps also needs the stabilization-unavailable note.

One fact per subject and predicate is kept; duplicates and failures are counted as rejected proposals. Anything unsupported stays unknown — `null` in the catalog, with the coverage panel saying unknowns are not zero. Acceptance admits evidence; it does not independently verify the source.

### Worked example: one accepted, one rejected

The recorded `trc-00000000001c` output proposed seven facts. These two came from the same Canon EOS R50 article, verbatim:

```json
[
  { "subject_id": "canon-eos-r50-black", "predicate": "sensor_megapixels", "value": 24, "unit": "mp",
    "source_id": "https://en.wikipedia.org/wiki/Canon_EOS_R50",
    "source_excerpt": "6000×4000 pixels (24 megapixels)",
    "observed_at": "2026-11-30T02:31:29Z",
    "qualifiers": { "includes_battery": null, "includes_lens": null, "measurement_standard": null } },
  { "subject_id": "canon-eos-r50-black", "predicate": "weight", "value": 328, "unit": "g",
    "source_id": "https://en.wikipedia.org/wiki/Canon_EOS_R50",
    "source_excerpt": "328 g (11.6 oz) (body only)",
    "observed_at": "2026-11-30T02:31:29Z",
    "qualifiers": { "includes_battery": false, "includes_lens": false, "measurement_standard": null } }
]
```

**Accepted — 24 MP.** The subject and source URL match the Canon document, `observed_at` matches the build timestamp, the excerpt contains "24 megapixels", and 24 falls in the 1–200 MP range with empty qualifiers. The saved guide lists Canon at 24 MP.

**Rejected — 328 g.** The source table reads "Weight 328 g (11.6 oz) (body only) 375 g (13.2 oz) (including battery and memory card)". Ember proposed the 328 g figure with `includes_battery: false`; the comparable-weight gate requires `includes_battery: true`, `includes_lens: false` and excerpt wording for both scopes. "Body only" covers the lens scope, but the proposal does not claim the battery is included, so it is dropped. The app does not convert it to the 375 g figure, which Ember did not propose, and does not mix it with another camera's differently scoped weight, so Canon's weight stays unknown. That is a scope decision, not a claim that 328 g is wrong, and "body only" alone does not prove the battery is excluded.

The same output's other five proposals:

| Proposal | Excerpt | Outcome |
| --- | --- | --- |
| Canon 4K 29.97 fps | `4K UHD at up to 29.97 fps` | accepted — mentions 4K and is at most 30 fps |
| Fujifilm 40.2 MP | `40.20 megapixels` | accepted |
| Sony 26 MP | `6192 X 4128 (26MP)` | rejected — "26MP" has no space, so the exact number-next-to-unit check fails |
| Fujifilm 557 g | `557 g (20 oz) (1.228 lb) including battery and memory cards` | rejected — no lens-exclusion wording |
| Fujifilm 60 fps | `4K 60p` | rejected — above 30 fps without a crop note |

That is three accepted and four rejected, matching the guide's coverage counters.

## 6. Ranking is deterministic, without another AnswerGraph model call

`rank()` scores the accepted facts against the stated priority using fixed weights. Missing criteria reduce coverage instead of being guessed, and a candidate below the 75% coverage minimum is labelled incomplete. `compare_products` returns `additional_model_calls: 0`, and it never mutates the saved version. That is no further AnswerGraph inference, not zero hosting or client cost: an agent reading and explaining the result still spends its own tokens.

## 7. The recorded example

| Step | Trace | Cost (USD) | Model calls |
| --- | --- | --- | --- |
| Extraction over the three articles | `trc-00000000001c` | 0.001709 | 1 |
| Reopening the saved guide | — | 0 | 0 |
| Priority change to Video | — | 0 | 0 |
| Correction assessment | `trc-000000000020` | 0.000390 | 1 |

The extraction proposed seven facts; validation accepted three:

- Canon 24 MP ("6000×4000 pixels (24 megapixels)") and 4K 29.97 fps ("4K UHD at up to 29.97 fps");
- Fujifilm 40.20 MP ("40.20 megapixels");
- Sony: nothing accepted, so its values stay unknown rather than zero.

Under Photo detail the saved guide shows Fujifilm at 40.8/100 (55% coverage) and Canon at 18.3/100 (70%). Switching to Video re-scores the same facts to 11.1/100 and 8.2/100 — 1113 and 816 on the API's 0–10,000 scale — with the order unchanged and no model call. Fujifilm earns only its image-quality share (7421 × 15%); Canon adds image-quality and video shares, which is not enough to overtake. Both remain below the 75% coverage minimum, so neither is an unconditional top pick.

## 8. Corrections: evidence support is not authority

`propose_challenge` takes a subject, predicate, value and one of the three approved source URLs. Ember evaluates whether the document explicitly supports the proposal and returns a short excerpt; Rust re-validates that excerpt. Policy then decides:

- community-only numeric claims return `unsupported` and leave the guide unchanged;
- lens-mount, sensor-format and weather-sealing claims return `human_review`;
- no path publishes an accepted correction in this slice.

In the recording, Sony's unknown IBIS was challenged with "5-axis optical in-body image stabilization with 5.5 stops of shake reduction." Ember marked the excerpt as supporting the value (`excerpt_validated: true`) for $0.000390, and policy still returned `unsupported`: a community source cannot promote itself to authority. The guide stayed at version 1.

## 9. Current limits

- The shopper guide uses the single extraction path above. Story 2.4's extraction worker (`crates/extract`) is merged and its runtime tests pass, but its structured-first ladder is not wired into `build_guide`, and the narrow regression replay does not establish the original whole-story tests-first/red provenance. Do not describe model-only gaps as active here.
- Exploration plans and leads are unverified. There is no comprehensive internet coverage, no guaranteed price or stock, no accepted offer, no ads or x402 payment.
- No accepted correction publication, propagation, IBIS ranking, independent-test corroboration or retailer offers in the guide.
- The camera guide does no general web search; exploration searches are bounded, free and rate-limited, and their leads never become facts.
- The Cloudflare package serves saved-guide reads and re-ranking only, with writes disabled and exploration refused. Its Linux/amd64 image and local Worker path passed 20 checks, but it is not deployed.
- No public deployment and no logged-in Claude conversation are demonstrated. MCP clients such as Claude or ChatGPT bring their own model and spend; no compatibility, speed or total-token-savings benchmark is claimed.
- No live exploration run is recorded or approved; the exploration demos are synthetic fixtures or a replay of two free searches.
- Expert profiles, category reputation, karma and product trials are future vision, not shipped features.

## Where to look

- `crates/api/src/research.rs` — `CAMERAS`, `documents()`, `build()`, `challenge()`, acceptance rules.
- `crates/api/src/explore.rs` — exploration planning, research and saved replay.
- `crates/sources/src/registry.rs` — proposed versus approved entries and rights.
- `crates/sources/src/retriever.rs` — the fetch sandbox, robots and caching.
- `crates/sources/src/search.rs` — the free keyless Exa search boundary.
- `crates/core/src/ranking.rs` — deterministic scoring and coverage.
- [`docs/discovery-api.md`](discovery-api.md) — the exploration contract and its limits.
- [`docs/under-the-hood.md`](under-the-hood.md) — runtime components, request flows, trust boundaries and cost model.
- [`docs/hackathon-demo.md`](hackathon-demo.md) — the recorded demo narrative and MCP walkthrough.
