# AnswerGraph

**Search anything. Get a mind map of the trade-offs, with every value cited.**

![Rust](https://img.shields.io/badge/rust-1.97-000000?logo=rust)
![React](https://img.shields.io/badge/react-19-087ea4?logo=react)
![Ember](https://img.shields.io/badge/model-muse--ember--1.0-6d28d9)

AnswerGraph is one page for four product guides — cameras, heaters, headphones and coffee machines. Type a sentence; Ember reads it into a category and a short list of priorities; the page draws a mind map you can weigh yourself.

- **Title:** the product you searched, filled from the words.
- **Left:** every filter, from your words and from the product itself, with ↑/↓ arrows that change how much each one counts. Price is always a filter.
- **Centre:** the fifty products found in that guide, scored from the current weights.
- **Right:** the selected product's value on each filter — green when it wins that filter, amber when it is a close second, red when it loses — each linking the manufacturer page it came from.
- **Bottom of the map:** the winners table. Change a weight and its scores move.
- **While searching:** the steps, timed, then a line for the free local ranking.
- **At the bottom of the page:** why Ember is used, and how it stays inexpensive.

200 products across the four guides, each with a manufacturer list price in USD and cited values. Prices are manufacturer list prices, not live quotes; check the linked page before buying.

## How a search runs

1. You type a sentence. Ember (`muse-ember-1.0`) parses it in one small JSON call into a category, a short priority list and a subject phrase. Without Ember, or in sample mode, the same parse runs as rules and says so.
2. The catalog answers with fifty products in that guide and their cited values.
3. Scores, winners and green/amber/red highlights are computed in the browser. Changing an arrow re-scores instantly, with no model call.

## The power of Ember

Ember does the one job that needs judgement — reading words into a category, priorities and a subject — in one small call, capped per call and by a hard spend ledger. Everything the buyer sees after that is deterministic code, so the model stays inexpensive but effective: small judgement, exact arithmetic. The page states the mode it is actually running in, and never presents a sample as live.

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
