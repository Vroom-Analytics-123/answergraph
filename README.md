# AnswerGraph

**Search anything. Get a mind map of the trade-offs, with every value cited.**

![Rust](https://img.shields.io/badge/rust-1.97-000000?logo=rust)
![React](https://img.shields.io/badge/react-19-087ea4?logo=react)
![Ember](https://img.shields.io/badge/model-muse--ember--1.0-6d28d9)

AnswerGraph is one page for four curated product guides — cameras, heaters, headphones and coffee machines — plus 200 gift guides built from Google's Holiday 100 2026 and 52 guides built by Ember from trending Google searches and holiday gifts. Type a sentence; Ember reads it into a category and a short list of priorities for the curated guides, and any other search builds a new guide from real product pages; the page draws a mind map you can weigh yourself.

- **Title:** the product you searched, filled from the words.
- **Left:** every filter, from your words and from the product itself, with ↑/↓ arrows that change how much each one counts. Price is always a filter.
- **Centre:** the fifty products found in that guide, scored from the current weights.
- **Right:** the selected product's value on each filter — green when it wins that filter, amber when it is a close second, red when it loses — each linking the manufacturer page it came from.
- **Bottom of the map:** the winners table. Change a weight and its scores move.
- **While searching:** the steps, timed, then a line for the free local ranking.
- **At the bottom of the page:** how cheap Ember was, with the real guide-build spend, call count and running ledger, and what Ember alone decided.

200 curated products across the four guides, each with a manufacturer list price in USD and cited values; 1,197 gift products across the 200 saved gift guides, each with the price, rating and review count its Amazon product page listed; and 275 live products across the 52 Ember-built guides, each with the price, rating, review count and `/dp/` link read from its Amazon product page. Prices are snapshots, not live quotes; check the linked page before buying.

## Gift guides and new guides

- **200 saved gift guides.** 100 come straight from Google's Holiday 100 2026 trends (Olaplex, podcast microphone, ski mug, robot vacuum, and so on) and 100 cover gift occasions and categories. Each holds 3–6 real Amazon product pages with the price, rating and review count read on 2026-12-02, and each value links the page it came from.
- **Guides built by Ember.** `crates/api/data/ember-guides.json` holds guides built from trending Google searches and holiday gifts. For each one, Ember read the search into a subject and priorities and verified the scraped product facts in a single structured call; the price, rating and review count are the ones the linked Amazon page listed. The saved response is exactly what the API returned, trace and cost included, so opening the guide is a read with no model call. Build them with `node scripts/build-ember-guides.mjs` against a live API; it scrapes live Amazon search pages and asks the API to make the Ember call. The public build route is bounded by the same spend ledger as every other call; each call reserves its worst-case token cost and the published `$25` allowance is the hard cap. Only a validated answer is ever cached: a refused or failed call is settled in the trace and released, so the same subject is retried and built for real instead of being replayed as a permanent refusal — the last seven subjects here were built exactly that way.
- **A new guide for anything else.** A search that names no saved guide first matches the 1,197 saved products by its own words and builds a guide on the spot. If nothing matches (a sock or bin search, say), the server reads one bounded live search — Exa's MCP endpoint first when `EXA_API_KEY` is set, then Amazon's own search page, and the other way round without a key — keeping only product pages that list a price, a rating and a review count. If both live sources refuse, the page says the live search was unavailable rather than filling the grid with unrelated bestsellers.
- **No invented products.** Generated guides skip Ember and use deterministic rules for the subject and weights. Every product, price and rating is either in the committed snapshot or read from a live result. When the live search is rate limited or returns too few priced pages, the API still answers with a clearly labelled guide from the saved product index instead of an error page.

The 200-guide snapshot lives in `crates/api/data/live-guides.json` and is built by `scripts/seed-guides.mjs` from `scripts/gift-queries.json`. The Ember-built snapshot lives in `crates/api/data/ember-guides.json` and is built by `scripts/build-ember-guides.mjs`.

### What Ember actually cost for the 52 new guides

| | Measured |
| --- | --- |
| Guides built by one Ember call each | **52** |
| Live Amazon products kept | **275** |
| Ember calls with a trace id | **52** |
| Model spend for those guides | **$0.012484** |
| Average per guide | **$0.000240** |
| Share of the hosted $25 allowance | **0.05%** |
| Running ledger after the build | **$0.053867 across 119 calls** |

Every number comes from the saved responses and `/api/status`; the per-guide cost is the `cost` the Ember client settled in the trace, not an estimate. Ember's role here is not decoration: it turns a raw trending query or gift occasion into a usable guide subject and priorities, and verifies which of the supplied product facts are complete before Rust builds the map. Without it these 52 searches would not exist as guides; with it they cost about **one cent in total**. Everything after the call — filters, weights, scores, winners, highlights — is deterministic code, and opening a saved guide makes no model call. The builder scrapes live Amazon search pages and sends 3–8 real product facts; Ember never writes a product name, price, rating or URL, it only decides which supplied facts to keep.

## How a search runs

1. You type a sentence. Ember (`muse-ember-1.0`) parses it in one small JSON call into a category, a short priority list and a subject phrase. Without Ember, or in sample mode, the same parse runs as rules and says so.
2. The catalog answers with fifty products in that guide and their cited values.
3. A search that names no curated guide builds a gift guide from the 200 saved guides, then from one live product search; the steps say which happened and the page never presents a sample as live.
4. Scores, winners and green/amber/red highlights are computed in the browser. Changing an arrow re-scores instantly, with no model call.

## The power of Ember

Ember does the one job that needs judgement — reading words into a category, priorities and a subject, and verifying supplied product facts — in one small call, bounded by a hard spend ledger. Everything the buyer sees after that is deterministic code, so the model stays inexpensive but effective: small judgement, exact arithmetic. The page states the mode it is actually running in, and never presents a sample as live. The 52 Ember-built guides above are the proof at scale: **$0.012484** of model spend for 52 guides and 275 cited products, against the running **$0.053867** ledger.

## Development

Node 24+, pnpm 10.34.9, Rust 1.97.1 via rustup.

```sh
pnpm install --frozen-lockfile
pnpm exec playwright install chromium
pnpm check && pnpm test && pnpm e2e
pnpm dev   # Axum + Vite build on http://127.0.0.1:$PORT (default 3000)
```

Synthetic mode is the default and labels every response. Live Ember needs explicit gates and an approved budget: `EMBER_MODE=live ALLOW_LIVE_EMBER=1 EMBER_BUCKET=guide EMBER_TOTAL_CEILING=…` and `EMBER_API_KEY=…`. Never put credentials in Git.

## Deploy

The app runs on Fly with a persistent volume for the spend ledger. Merging to `main` runs `.github/workflows/fly-deploy.yml`, which deploys with the `FLY_API_TOKEN` repository secret.

## License

MIT
