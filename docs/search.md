# Free discovery search

`answergraph_sources::search` adds bounded, keyless web discovery so a plan can find
product, review and price pages it did not know about. It is deliberately narrower
than a crawler: one fixed request per query, five leads, no key and no URL fetching.

## What it calls

- Exa's official free MCP endpoint, `https://mcp.exa.ai/mcp`, tool `web_search_exa` only.
  No Exa Agent, answers or summary tool, no paid API key, no configurable endpoint.
- The MCP schema requires both `query` and `objective`. Every call sends one fixed,
  narrow product-evidence objective: rank first-party specifications and independent
  reviews, and also allow retailer or marketplace offer pages as **unverified dated
  price leads**. Ranking does not grant source authority.
- Responses are SSE (`event: message` / `data: {json}`) JSON-RPC; plain JSON is also
  accepted. No `initialize` handshake is needed for this endpoint.

Free-tier rate limits still apply. A `429` is returned as `SearchError::RateLimited`;
this module does not retry, rotate keys or bypass limits.

## Public contract

```rust
use answergraph_sources::search::web_search;

let results = web_search("Fujifilm X-T5 body price and review").await?;
for result in &results {
    println!("{} {} {}", result.title, result.url, result.observed_at);
}
```

| `SearchResult` field | Meaning |
| --- | --- |
| `title` | Result title as returned by the service. |
| `url` | Public HTTPS link for presentation. Never fetched by this module. |
| `text` | Bounded excerpt of up to 2,000 characters; truncated text ends with `…`. |
| `observed_at` | RFC 3339 receipt time for the response, not the page's own date. |

Fixed bounds:

| Bound | Value |
| --- | --- |
| Query | 1–512 characters after trimming |
| Results | At most 5 per call |
| Excerpt | 2,000 characters |
| Response body | 1 MiB |
| Timeout | 15 seconds |
| Requests | Exactly one POST per call; no retry |

## Honest outcomes

| Outcome | Meaning |
| --- | --- |
| `Ok(vec![])` | Valid search, no matches. |
| `SearchError::NoUsableResults { returned }` | Records arrived, but none had a safe public HTTPS URL. Not the same as no matches. |
| `SearchError::MalformedResponse(reason)` | SSE/JSON-RPC/record parsing failed. |
| `SearchError::RateLimited` | HTTP 429 from the free endpoint. |
| `SearchError::Timeout` | The request timed out. |
| `SearchError::HttpStatus(status)` | Any other non-2xx response. |
| `SearchError::ServiceError { code, message }` | JSON-RPC error object. |
| `SearchError::ToolError(message)` | The tool reported `isError: true`. |
| `SearchError::ResponseTooLarge(limit)` | Body exceeded 1 MiB. |
| `SearchError::EmptyQuery` / `QueryTooLong` | Rejected before any request. |
| `SearchError::Transport(message)` | Network/client failure. |

## What a result is not

- It is **not** a licensed snapshot and not a verified specification. Treat every
  snippet as an unverified discovery lead until it is checked against a source.
- Prices and availability in a retailer snippet are leads, not guaranteed stock.
  They need their own source, currency, variant and observation-time validation
  before the product presents them as offers.
- `observed_at` is when this search received the response. The page's own publish
  date is not part of this contract.
- URL checks are presentation hygiene only: HTTPS, no credentials, and no
  localhost/private/link-local literal host. They are not a DNS-public guarantee.
  No result URL is fetched, and the registry/SSRF retriever policy is unchanged.
- Discovery is optional breadth, not a replacement for the curated registry.

## Demo

[`docs/demos/discovery-search.gif`](demos/discovery-search.gif) records the shipped
example (`cargo run -p answergraph-sources --example search -- "…"`) on a real free
call at **2026-11-30T07:42:20Z**. It shows the executed query, five real leads
(DPReview, T3, Fstoppers, Stuff, and an idealo price page), their URLs, excerpts and
the per-result `UNVERIFIED DISCOVERY LEAD` label. The GIF is a replay of that run's
actual output; excerpts are shortened for the recording and labeled as such.

Two free searches were used in this work: one response-shape probe and one example
run. No paid API, Ember call, key or rate-limit workaround was used.

## Not in this slice

Caching, persistence, authentication, spend accounting, city/postcode offer search
and structured price extraction belong to the API/UI slices. This module only
returns bounded leads.
