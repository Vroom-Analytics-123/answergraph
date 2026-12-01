# AnswerGraph

![Rust](https://img.shields.io/badge/rust-1.97-000000?logo=rust)
![React](https://img.shields.io/badge/react-19-087ea4?logo=react)
![Ember](https://img.shields.io/badge/model-muse--ember--1.0-6d28d9)
![MCP](https://img.shields.io/badge/MCP-10%20tools-0f766e)
![License](https://img.shields.io/badge/license-MIT-blue)

**Expert knowledge. Better buying decisions.** AnswerGraph turns product knowledge into reusable, source-linked buying guides that people and their AI agents can inspect and reuse.

Built for the [Muse Ember Hackathon](https://cerebralvalley.ai/e/muse-ember-hackathon/waiver). Live at **[answergraph.vroomanalytics.com](https://answergraph.vroomanalytics.com)**.

![AnswerGraph demo: ask, plan, compare, inspect evidence, re-rank, assess a correction](docs/assets/answergraph-demo.gif)

[Watch the MP4 with sound-free captions](docs/assets/answergraph-demo.mp4) · [How the demo was recorded](docs/demos/README.md#readme-demo) · The recording runs on labeled sample data with no paid calls.

![AnswerGraph architecture: one Rust process, one model, deterministic gates](docs/assets/architecture.svg)

## What it does

- **Ask in plain words.** A shopper query becomes a camera comparison, or a saved exploration plan with unverified leads.
- **See the evidence.** Inspect accepted facts and their source excerpts; saved guides also show source retrieval dates and licenses. Missing data stays a visible gap.
- **Re-rank without inference.** Changing priorities re-scores the shortlist in Rust with 0 model calls and $0.
- **Correct carefully.** Ember assesses whether a submitted excerpt supports a value; deterministic policy decides what may change. Nothing is published by the model.
- **Use it from an agent.** Ten MCP tools expose the same reads and writes over stateless HTTP.

## Try it

Open the [live app](https://answergraph.vroomanalytics.com) and ask for a camera, or connect an MCP client:

```json
{
  "mcpServers": {
    "answergraph": {
      "type": "http",
      "url": "https://answergraph.vroomanalytics.com/mcp"
    }
  }
}
```

Anonymous reads work. In the hosted shape, writes are open to visitors (`ANSWERGRAPH_PUBLIC_WRITES=1`) while the trace requires the operator token. See [current merged behavior](docs/deployment-handoff.md#current-merged-behavior) for auth and write boundaries; OAuth is not implemented.

## How a guide is built

1. **Fixed sources.** Three reviewed English Wikipedia articles — Canon EOS R50, Sony a6700, Fujifilm X-T5 — are fetched by exact URL with redirects refused.
2. **One model, a narrow job.** `muse-ember-1.0` proposes numeric facts from supplied source text. There is no fallback model, embedding service or second provider.
3. **Deterministic gates.** Rust validates every value, unit, scope and excerpt, ranks candidates and applies policy. Model output is a proposal, never a fact.
4. **Versioned output.** Accepted facts form an immutable `/g/<id>/v/<version>` guide; re-ranking preferences never mutates it.
5. **Separate exploration.** `/explore` plans a category with Ember, then runs at most two free keyless [Exa](https://exa.ai) searches for unverified leads. Result URLs are never fetched, and no lead enters a guide.

## What is real today

| Area | Status |
| --- | --- |
| Hosted app, live Ember, public writes | Live on Fly with a persistent volume |
| Camera guides and evidence | Live; three Wikipedia sources only |
| Exploration plans and leads | Live; leads unverified, no prices or stock |
| Correction assessment | Live; publication policy is deliberately bounded |
| MCP endpoint | Live; 10 tools, anonymous reads |
| Demo assets | Recorded against synthetic fixtures, labeled |

**Hosted spend:** the Fly app publishes a **$25 total** Ember ceiling including tests and retries — a hard ceiling, not a promise to spend it. The default for every other caller stays $10. See [deploy-fly.md](docs/deploy-fly.md) and [/api/trace](https://answergraph.vroomanalytics.com/api/trace) (operator token).

## Limitations

- **Bounded sources.** No retailer offers, prices, stock or independent-test evidence are acquired. Ambiguous facts remain unknown.
- **Bounded corrections.** Community-only proposals return `unsupported` without changing a guide. Authoritative accepted corrections and disputed-version publication are not implemented.
- **Unverified leads.** Exploration results are snippets with a receipt time; nothing is verified and no result page is read.
- **No benchmarks.** Token savings, decision quality and agent speed are outcomes to measure, not demonstrated results.
- **No OAuth.** Remote writes rely on the operator token or the hosted public-writes setting.
- **Demo data.** The recording shows the real UI in fixture mode; it is not live Ember output or a paid run.

## Future vision — not shipped

Expert profiles, category reputation and karma, plugins, continuous freshness, authoritative correction publication, and early product trials. Trials depend on future partnerships; gifted products, sponsorships and affiliate relationships would be disclosed.

## Docs

- [Under the hood](docs/under-the-hood.md) — components, request flows, trust boundaries, cost model
- [How guides work](docs/how-guides-work.md) — one recorded guide end to end
- [Discovery API](docs/discovery-api.md) · [Search](docs/search.md) · [Extraction](docs/extraction.md)
- [Deployment handoff](docs/deployment-handoff.md) · [Hackathon narrative](docs/hackathon-demo.md) · [Submission checklist](docs/submission-checklist.md)
- [Demos and provenance](docs/demos/README.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

## Local development

Node 24+, pnpm 10.34.9, Rust 1.97.1 via rustup, and ffmpeg on PATH.

```sh
pnpm install --frozen-lockfile
pnpm exec playwright install chromium
pnpm check && pnpm test && pnpm e2e
pnpm dev   # Axum + Vite on http://127.0.0.1:$PORT (default 3000)
```

Synthetic mode is the default and labels every response. Live Ember requires explicit gates and an approved budget: `EMBER_MODE=live ALLOW_LIVE_EMBER=1 EMBER_BUCKET=guide`, an absolute `EMBER_TOTAL_CEILING`, and a provider key. Never put credentials in Git or MCP prompts.

## License

MIT
