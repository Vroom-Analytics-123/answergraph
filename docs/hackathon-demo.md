# AnswerGraph: 90-second demo and MCP-client walkthrough

## The pitch: expertise that compounds

**AnswerGraph turns product expertise into reusable buying intelligence—for people and their AI agents.**

For experts and influencers, the vision is a public track record of useful product knowledge: contribute experience, explain trade-offs and challenge outdated claims through the app or a compatible agent. Earn category-specific reputation and karma for contributions that survive evidence review, not simply for posting more. That reputation could eventually unlock early product trials; no brand partnerships or trial-access program exist today. Any gifted product, sponsorship or affiliate relationship should be disclosed separately from evidence quality.

For buyers and buying agents, the goal is curated, source-linked context that can be reused instead of researched from scratch. See what supports a recommendation, when evidence was checked, what is disputed and what remains unknown. Use the app or MCP tools to compare priorities without another AnswerGraph inference call. An agent still uses its own tokens to read and explain results; lower total token use, faster decisions and better coverage are hypotheses to benchmark, not guarantees that nothing important is missing.

**Hackathon framing:** “Experts earn credit for what they know. Buyers and their agents get evidence they can inspect and reuse.” Today's demo proves the source-to-guide, reuse, guarded-challenge and bounded exploration-planning foundation. Exploration turns a generic query into a saved plan and unverified leads; it does not feed the camera guide. Contributor profiles, reputation/karma awards, an expert review workflow, agent plugins, continuous freshness and product-trial rewards remain product vision, not demonstrated features. Only the app, MCP endpoint and local stdio bridge exist in this slice.

## Hackathon submission copy (draft, not submitted)

**Tagline:** Expert knowledge. Better buying decisions.

**The problem:** Buyers and their AI agents repeatedly research the same products, while useful product expertise is scattered across reviews and conversations. More confident-sounding answers do not tell buyers which evidence is current, what supports a claim or what is missing.

**Our approach:** AnswerGraph turns product knowledge into inspectable, reusable buying context. The hackathon prototype supports a bounded camera comparison: inspect sources, see missing evidence, save a versioned guide and change priorities without another AnswerGraph inference call. A separate `/explore` flow plans a broader product search and returns unverified leads with their search receipts; those leads never become guide facts. The same operations are available through the app and MCP tools for compatible clients. A public remote-agent deployment and a signed-in Claude demonstration are still pending; we do not claim universal client compatibility.

**Why Ember:** `muse-ember-1.0` plans an exploration from a shopper query, extracts candidate numeric facts from the supported Wikipedia articles and assesses submitted source excerpts. Validation and deterministic policy decide what can be used; model confidence alone cannot publish a correction or turn a discovery lead into a fact. Real planning, extraction and correction-assessment calls are traced. The recorded successful extraction cost $0.001709 and assessment cost $0.000390; all attempts, failures and retained reservations are accounted for separately in the [PR evidence](https://github.com/Vroom-Analytics-123/answergraph/pull/10). Saved reads and re-ranking make no additional AnswerGraph model calls, not a promise of zero client-agent tokens or zero hosting cost.

**Where this goes next—future vision, not shipped:** Experts and influencers contribute firsthand knowledge through the app or compatible agents, build category reputation and karma, and may eventually qualify for early product trials. Contributor profiles, these rewards, plugins, continuous freshness and authoritative correction publication are not implemented. Trial access depends on future partnerships, and gifted products, sponsorships and affiliate relationships should be disclosed. Faster buying decisions, lower total token spend and improved decision quality remain outcomes to measure, not demonstrated benchmarks.

**What we do not promise:** Pristine or exhaustive knowledge, comprehensive internet coverage, guaranteed prices or stock, or that a buyer is missing nothing. Exploration searches are bounded and its leads are unverified. The prototype makes gaps visible rather than filling them with confident guesses. The functional demo and its limitations follow.

## What the working demo proves

AnswerGraph turns a shopping intent into a versioned, source-linked guide: Ember extracts numeric facts from a bounded set of Wikipedia articles, only exact source-supported values are accepted, gaps stay visible, and saved reads and re-ranking cost nothing more. Only exploration planning, building a guide and assessing a correction call Ember.

Recorded live runs of `muse-ember-1.0` on 2026-11-30:

| Step | Trace | Cost (USD) | Model calls |
| --- | --- | --- | --- |
| `build_guide` extraction over 3 Wikipedia articles | `trc-00000000001c` | 0.001709 | 1 |
| `build_guide` again in the UI recording (generated a new key; reused the existing guide) | none | 0 | 0 |
| `compare_products` after a priority change | none | 0 | 0 (`additional_model_calls: 0`) |
| `propose_challenge` correction assessment | `trc-000000000020` | 0.000390 | 1 |
| `find_guides`, `get_guide`, `explain_claim` | none | 0 | 0 |

Raw responses: `.amp/in/artifacts/live-build-minimal.json`, `live-research-build_guide.json`, `live-research-compare_products.json`, `live-research-propose_challenge.json`; recording `live-research-demo.gif`. Earlier attempts failed and remain in the trace as `provider_rejected`, `malformed_output` and `upstream_unavailable`.

### Exploration: a generic query to unverified leads

`/explore` is a separate flow for queries outside the fixed camera set. One traced planning request returns a category, candidate products and typed criteria marked as stated by the shopper or suggested, plus search queries; a research action then runs at most two free, keyless Exa searches and saves at most five leads with their receipt time. Leads are unverified snippets: there is no price, stock or rating field, no result URL is fetched, and none becomes a guide fact. The plan and leads replay from the store with zero searches. A separate local-offer step ships in the browser, REST and MCP: it requires explicit consent, accepts a coarse city or postcode (never a street address or GPS), and AnswerGraph stores neither the place nor the leads. The search query goes to Exa, the outbound provider; a price comes only from a snippet stating one exact amount and is not a stock guarantee.

`docs/demos/explore-ui.gif` records the exploration UI in fake mode. The recording exercises the actual UI and API using scripted model and search fixtures, so the page says `synthetic` and the figures are not real model or search results. `docs/demos/discovery-search.gif` replays two real free searches made without a key, `docs/demos/explore-local.gif` records the local browser step in fake mode, and `docs/demos/discovery-local.gif` records the local-offer API in fake mode. No live exploration run was approved or recorded, and none of this is live Ember output.

## The 90-second narrative

Use the recorded live guide or the local synthetic service from the [README](../README.md); say "synthetic" whenever the screen shows synthetic data.

**0:00–0:10 — Intent.** "A camera for photos; image quality matters most." AnswerGraph asks only what is open — here, budget — and records "no budget ceiling" as an assumption rather than guessing.

**0:10–0:35 — Guide and evidence.** Retrieval covered Canon EOS R50, Sony a6700 and Fujifilm X-T5; one Ember extraction (`trc-00000000001c`, $0.001709) proposed numbers; validation accepted 3 and rejected 4:
- Canon 24 MP ("6000×4000 pixels (24 megapixels)") and 4K 29.97 fps ("4K UHD at up to 29.97 fps").
- Fujifilm 40.20 MP ("40.20 megapixels").
- Sony: nothing accepted, so its values stay unknown, not zero.

"Sources and provenance" shows CC BY-SA 4.0, retrieval time, content hash and snapshot per article — bounded retrieval from three named articles, **not general web search**.

**0:35–0:50 — Missing coverage.** Unknowns: fresh offers and budget eligibility, comparable IBIS measurements, independent test corroboration. The top pick is incomplete: Fujifilm 55% coverage (below the 75% minimum), Canon 70%. With a budget set, every candidate would be excluded: no price is verified.

**0:50–1:05 — Zero-call re-ranking.** Switching to video quality re-scores the saved facts locally with `additional_model_calls: 0`, leaving the saved version untouched. The order does not flip: Fujifilm stays first at 1113 (15% coverage, down from 4081 at 55% under image quality), Canon second at 816 (70% coverage). Canon has the only accepted 4K fact, but missing weighted criteria still count, and its low normalized video value does not outweigh Fuji's image-quality score at 15% weight — a re-rank without a model call, not a guaranteed answer change. Both remain below the 75% coverage minimum.

**1:05–1:25 — Correction assessment.** Challenge Sony's unknown IBIS with the excerpt "5-axis optical in-body image stabilization with 5.5 stops of shake reduction." Ember confirms the excerpt supports the value (`excerpt_validated: true`) for $0.000390 (`trc-000000000020`), and policy still returns `unsupported`; version stays 1. The model assesses source text, policy decides, nothing is published.

**1:25–1:30 — Saved guide via MCP.** The immutable `/g/<guide_id>/v/<version>` link is read and re-ranked by an agent with no further Ember call.

## MCP-client walkthrough

`POST /mcp` is stateless Streamable HTTP, protocol `2025-11-25`, JSON only; ten tools from `resolve_intent` to `search_local_offers`. Reads and re-ranking are public; `build_guide`, `propose_challenge`, `plan_exploration`, `research_exploration` and `search_local_offers` need the operator token. Setup: [README](../README.md#shopper-research-and-mcp).

**A. Local stdio client.** Start the app, then register the bridge with its loopback URL (default `http://127.0.0.1:3000`) and, for writes only, `ANSWERGRAPH_TOKEN`:

```json copy Copy Stdio Config
{ "mcpServers": { "answergraph": { "command": "/absolute/path/to/node",
  "args": ["/absolute/path/to/answergraph/scripts/mcp-stdio.mjs"],
  "env": { "ANSWERGRAPH_URL": "http://127.0.0.1:3000" } } } }
```

Check the client's docs for the config file; the bridge allows HTTPS or loopback HTTP only and cannot expose a local server to Claude's cloud. Prompt sequence: `find_guides` → `get_guide` v1 (coverage, unknowns, provenance) → `compare_products` for `video_quality` then `image_quality` → `explain_claim` for `sony-a6700-body`, where the agent should say the value is unknown.

**B. Claude custom connector.** Per Claude's [documentation](https://claude.com/docs/connectors/custom/remote-mcp), adding by URL works on all plans, and **Free allows one**. On Free: open https://claude.ai/customize/connectors, **Add → Add custom connector**, enter a name and `https://<public-host>/mcp`, keep the detected authentication, **Add**, then **Connect** if shown. Not yet in place: a public HTTPS endpoint (normally port 443; the Amp portal is not one, nothing is deployed) and a signed-in Claude account. No logged-in Claude conversation has been run; this is intended configuration, not an observed result. OAuth is not implemented.

## Not implemented or demonstrated

- The camera guide's Wikipedia acquisition is not web search, price discovery or retailer tracking. The separate exploration flow searches the open web but returns only unverified leads.
- Exploration is not comprehensive: no guaranteed price or stock, no accepted offer, and no ads or x402 payment.
- Story 2.4's extraction worker is merged, but its structured-first ladder is not wired into the shopper guide. Its runtime tests pass; what remains unestablished is the original whole-story tests-first/red attribution, which the narrow regression replay does not provide.
- No live exploration run has been approved or recorded; the exploration demos are synthetic fixtures or a replay of two free searches.
- Accepted or disputed correction publication is not implemented: community-only numeric proposals return `unsupported` and leave the guide unchanged; compatibility/weather claims need `human_review`.
- No public deployment, no signed-in Claude session, no speed/accuracy benchmark.
- Live mode needs budget approval (`EMBER_MODE=live`, `ALLOW_LIVE_EMBER=1`, absolute `EMBER_TOTAL_CEILING`); don't run it during the demo.

## Sources

`README.md`, `AGENTS.md`, `crates/api/src/mcp.rs`, `crates/api/src/research.rs`, `crates/api/src/explore.rs`, `crates/sources/src/search.rs`, `docs/discovery-api.md`, `scripts/mcp-stdio.mjs`, the `.amp/in/artifacts/live-*.json` responses above, `docs/demos/explore-ui.gif`, `docs/demos/discovery-search.gif`, and https://claude.com/docs/connectors/custom/remote-mcp (retrieved 2026-11-30).
