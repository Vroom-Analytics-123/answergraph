# AnswerGraph

**Expert knowledge. Better buying decisions.** AnswerGraph turns product knowledge into reusable buying intelligence for people and their AI agents. Our vision: experts earn credit for what they know; buyers and their agents get evidence they can inspect and reuse.

**Available in this hackathon prototype:** source-linked camera comparisons, visible evidence gaps and retrieval dates, saved guides, deterministic re-ranking without another AnswerGraph model call, and MCP tools for compatible clients. **Future vision—not available today:** expert profiles, category reputation, karma, plugins, continuous freshness and potential early product trials. Trial access would depend on future partnerships; sponsorships and gifted products should be disclosed. Total token savings and decision-quality improvements have not been benchmarked.

See the [hackathon submission copy and demo narrative](docs/hackathon-demo.md) for the pitch, Ember's role, measured results and limitations.

The [submission checklist](docs/submission-checklist.md) tracks the remaining release gates against the [official hackathon rules](https://cerebralvalley.ai/e/muse-ember-hackathon/waiver): a public repository, a three-minute video and a prompt/token trace are required. The repository is public; the video and trace are not published, so this is a draft, not a submitted entry. Contributor and security information: [CONTRIBUTING](CONTRIBUTING.md), [SECURITY](SECURITY.md).

AnswerGraph combines a Rust/Axum evidence engine with a React shopper UI. The shopper supports a curated comparison, versioned research guides, source inspection, correction evaluation, a separate product-exploration flow that turns a generic query into a saved plan and unverified discovery leads, and an MCP endpoint. The review portal, CI and exploration demos use synthetic mode; live research and live discovery require explicit budget approval and provider gates.

For the runtime map — components, request flows, the model and search boundaries, persistence, trust boundaries and the cost model — see [Under the hood](docs/under-the-hood.md).

## How a guide is built

The guide path is not a crawler or a general search engine. A guide starts from a fixed, reviewed source set and is built by one model with a narrow job; deterministic Rust decides what is accepted and how candidates rank.

- **Ember's job.** `muse-ember-1.0` plans an exploration from a query, proposes numeric facts from supplied source text (`build_guide`) and assesses whether a source excerpt supports a proposed correction (`propose_challenge`). Rust validates every plan, value, unit, scope and excerpt, ranks deterministically and applies policy. Ember does not write the guide's prose or publish anything.
- **No other AI at runtime.** There is no fallback model, embedding service or second provider. Scripted fake transports in tests are fixtures, not a model. Coding assistants and MCP clients such as Claude or ChatGPT bring their own models and spend; the app does not call them.
- **Sources, not crawling.** Guide retrieval fetches exactly three approved English Wikipedia articles by fixed URL, with redirects refused and provenance kept. Product exploration is a separate flow: it runs at most two bounded free web searches for unverified leads, never fetches a result URL, and never feeds a guide fact. An explicit local search accepts only a consented coarse city/postcode, never a street address or GPS, and AnswerGraph does not store the place. `find_guides` searches guides already saved in the store, not the web.

The [guide walkthrough](docs/how-guides-work.md) follows one recorded example end to end, including what stays unknown.

## Product exploration

`/explore` handles a query outside the fixed camera set. One traced `muse-ember-1.0` planning request returns a category, up to eight candidate products, up to twelve criteria marked as stated by the shopper or suggested, and one to five search queries; every candidate and criterion is `verified: false`. A separate research action then runs at most two free, keyless Exa searches, keeps at most five leads and saves them with their receipt time.

- Leads are unverified snippets, not facts: no price, stock or rating field exists, no result URL is fetched, and no lead enters the camera guide, its accepted facts or its ranking.
- The plan and leads persist on the exploration stream; reopening replays them with zero searches. A partial search keeps what succeeded and names the failed query.
- Local offers are an optional, explicit step in the browser, REST and MCP. The form appears only after a saved plan and stays disabled until consent; the API requires `consent: true`. It accepts only a coarse city or postcode, never a street address or GPS. AnswerGraph does not store the location or the leads, and a reload drops them; the search query goes to Exa, the outbound search provider.
- The flow needs an operator token. A public read-only snapshot refuses exploration, including saved plans.
- Fake mode serves only recorded fixtures and labels every response `synthetic`. No live exploration run is recorded or approved.

Contracts: [discovery API](docs/discovery-api.md) and [search](docs/search.md). Demos: `docs/demos/explore-ui.gif` (synthetic), `docs/demos/discovery-search.gif` (two real free searches, no key), `docs/demos/explore-local.gif` (local browser search, synthetic) and `docs/demos/discovery-local.gif` (local search API in fake mode).

## Local setup

Use Node 24 or newer, the pinned pnpm version (10.34.9), Rust 1.97.1 via rustup, and ffmpeg on PATH. Install pnpm with Corepack if needed (`corepack enable pnpm`), then:

```sh
pnpm install --frozen-lockfile
pnpm exec playwright install chromium
pnpm check
pnpm test
pnpm e2e
```

`pnpm test` runs the Rust workspace and Node tooling contracts, even if the Rust run fails. Stable cargo output is checked against its summary totals; no nightly Rust JSON output is required. `proptest` is available in the core crate. Zero Rust domain tests at scaffold stage is reported as zero, not extra passing checks. Playwright runs the built React app served by real Axum at desktop and 390×844 phone sizes.

`pnpm dev` builds Vite assets, watches frontend changes and runs Axum on loopback at `$PORT` (default 3000). Reload after frontend edits; restart after Rust edits. The Amp service manifest instead runs the explicitly synthetic fixture server for the review portal; use `amp orb services ensure` and sign in with the displayed demo token. Restart it after code changes. Its guides disappear on restart and cannot invoke paid inference. Persistent live application data belongs under the ignored `data/` directory on local disk, not an ephemeral serverless filesystem.

## Story evidence

The runner must work before recording a behavioral red revision. Commit a tests-first `test(<story>): … [red]` revision, then implement and commit the candidate. `.tdd/<story>.json` records the base, red SHA, replay command and exact case identifiers with expected assertion or specifically named missing public module failures. Story 1.1 declares the missing public Node tooling entrypoints; a missing package, compiler, dependency download, unrelated build failure or extra undeclared failure is not red proof.

```sh
pnpm check
pnpm test
pnpm e2e
pnpm red:check 1.1
pnpm demo 1.1
# Inspect docs/demos/1.1.gif, then commit it.
# Rerun test, e2e and red:check at the new candidate SHA.
pnpm pr:evidence 1.1
```

Evidence commands reject stale reports and dirty candidates. Reports under `.reports/current/` include commands, SHA, outcomes, skipped cases and duration. Red replay uses a disposable detached worktree and retains `.reports/<story>/red.txt` and `red.json`. The red checker recognizes Node and Rust assertion failures. For Rust compile-red, stable compiler JSON diagnostics must match the declared source file, missing API symbol and one specific code (`E0425`, `E0432`, `E0433` or `E0599`); any other compiler failure is rejected. No-new-behavior exceptions use `exception: { "kind": "documentation|refactor|infrastructure|live-validation", "reason": "specific justification" }`; every head suite must still be green. The reason is reviewable, not a machine proof that a refactor preserves behavior.

`pnpm demo 1.1` records the real home page, executed Rust/Node/Playwright report panels and summary at 390×844, then uses ffmpeg palette conversion to write a 25-second `docs/demos/1.1.gif` under 8 MB. Screenshots, raw video and recording provenance remain under `.reports/1.1/`. `--check` writes the regenerated GIF there instead of modifying the committed demo. Generation cannot certify human inspection.

`pnpm pr:evidence 1.1` lists every executed case in each new or modified test file (a deliberate superset of changed cases), full-suite counts and outcomes, red proof, zero story-1.1 spend, and a commit-pinned GIF embed. Use its output with `.github/pull_request_template.md`; attach actual CI links and the GIF inspection note. GitHub links resolve only after the commits are pushed.

CI checks the exact PR head, never enables paid calls, reruns red proof, validates the committed GIF size, exercises demo regeneration and uploads SHA-named reports. `STORY` in the workflow identifies the current story; update it with the next story PR. CI itself has not run until a push/PR is authorized.

## Source registry (story 2.1)

`crates/sources/src/registry.rs` holds the acquisition rules. `Registry::proposed()` lists manufacturer, retailer and independent-test candidates for the human sanity check that story 2.1 still needs: every entry is `Review::Proposed` with `Rights::Unknown`, so the retriever refuses it (`PendingReview`) and none of them is acquired.

The shopper research slice does not use those proposals. `crates/api/src/research.rs` builds a separate `Registry::from_cameras` registry containing only the three Wikipedia articles, each `Review::Approved` with `Rights::SnapshotOk`, and retrieves exactly those URLs with redirects disabled. Coverage gaps (for example, a missing independent test or dated retailer offer) are listed per camera instead of invented. Synthetic fixtures are labeled `SYNTHETIC` in their filename and content; no source content is redistributed.

The retriever caches full text privately under the configured cache directory only for `snapshot_ok`. `excerpt_only` text stays in memory, unknown rights are refused, and `data/` is gitignored.

## Story-scoped checks (after 1.2 tooling)

The CI workflow and local commands take the story from the branch (`story/<ref>`), so parallel story PRs never share a constant; on `main` set `STORY` explicitly. `node scripts/story.ts <branch>` prints the selection.

`node scripts/run-suite.ts cargo <name-filter>...` runs selected Rust tests and writes `.reports/current/cargo-filtered.json`, so a red revision is judged only on the cases it declares. `pnpm red:check <story>` replays the declared command at the `[red]` commit; it runs unchanged inside a fresh checkout.

`pnpm demo <story> [--check] [--capture] [--path <route>] [--panel <panel>] [--env NAME=VALUE]...` records at 390×844: a story route added with `--capture` first (with `--env` passed to the local fake-mode server only), then one panel per executed suite report listing every case, then a summary that is only rendered when `pnpm test`/`pnpm e2e` reports at this clean HEAD are green. `--panel` records just one report panel; `--check` writes `.reports/<story>/demo.gif` instead of the committed path.

`pnpm pr:evidence <story>` prints the PR body from the current clean HEAD only: reports, red proof, diff and GIF must all belong to it.

Run `pnpm e2e` (ports 4173/4174) only after coordinating: the demo recorder reuses 4174 and leaves no process behind.

## Shopper research and MCP

The browser, REST endpoints, and `POST /mcp` share the same operations: `resolve_intent`, `find_guides`, `get_guide`, `compare_products`, `explain_claim`, `build_guide`, `propose_challenge`, `plan_exploration`, `research_exploration` and `search_local_offers`. MCP uses stateless Streamable HTTP, protocol `2025-11-25`, JSON responses, and no SSE subscription. Public reads and deterministic re-ranking incur no additional model calls. Builds, challenges, both exploration tools and local offers require the configured operator bearer token or browser session.

The camera guide path retrieves only the Canon EOS R50, Sony a6700, and Fujifilm X-T5 English Wikipedia articles. It creates a separate, licensed community-source registry; it does **not** approve the manufacturer/retailer entries described above. Attribution, license, retrieval time, content hash, source failures, and accepted excerpts remain visible. Guide retrieval is bounded retrieval and saved-guide search, **not general web search**; the separate exploration flow adds bounded free web search for unverified leads, and no lead becomes an accepted fact. No fresh retailer offers or independent-test evidence are acquired. Ambiguous facts remain unknown.

Live model work — exploration planning, extraction and source assessment — uses only `muse-ember-1.0` through the traced Ember client. Set `EMBER_MODE=live`, `ALLOW_LIVE_EMBER=1`, `EMBER_BUCKET=guide`, `MODEL_API_KEY` (or `EMBER_API_KEY`), `OPERATOR_TOKEN`, and an **absolute** `EMBER_TOTAL_CEILING`. Reconcile prior provider spend first; the ceiling is prior committed spend plus the approved additional allowance, not a per-request allowance. Never put credentials in Git or MCP prompts. Synthetic mode uses temporary databases and explicitly labeled fixtures; live guides persist beside the trace database. Live discovery uses Exa's free keyless endpoint, not a paid key; its rate limits still apply and are surfaced as errors rather than retried in a loop.

Current correction support is deliberately bounded: community-only ordinary proposals return `unsupported` without changing the guide; compatibility/weather claims require `human_review`. Authoritative accepted corrections and disputed-version publication are **not implemented** in this slice. A saved guide has an immutable `/g/<id>/v/<version>` link; preference re-ranking does not mutate that version.

The Cloudflare package has been built and exercised locally: a Linux/amd64 image, the Worker-to-container path and 20 checks covering saved-guide reads plus denied writes and trace access, without credentials. It is **not deployed**; public HTTPS, a public `/mcp` endpoint and a signed-in Claude session remain open. A hosting agent should start from [docs/deployment-handoff.md](docs/deployment-handoff.md) for entry points, state, the single-ledger requirement and acceptance checks.

### Claude Free and other MCP clients

[Claude's remote connector documentation](https://claude.com/docs/connectors/custom/remote-mcp) currently permits one custom connector on Free. In Claude, add the public HTTPS `/mcp` URL under **Customize → Connectors → Add custom connector**. Claude's cloud needs a publicly reachable HTTPS endpoint, normally port 443. An Amp-authenticated runner portal is **not** such an endpoint. A public deployment and a signed-in Claude account are still required to demonstrate this path; neither has been provisioned by this change. Anonymous tools can search/read existing guides; writes remain operator-authorized. OAuth is not implemented, so do not promise authenticated remote writes from every client.

For a local stdio-capable client, `node /absolute/path/to/answergraph/scripts/mcp-stdio.mjs` bridges stdin/stdout to the app. Configure `ANSWERGRAPH_URL` with its loopback address (default `http://127.0.0.1:3000`), optionally `ANSWERGRAPH_TOKEN` for writes, and an absolute Node executable path if the desktop client cannot resolve Node. The bridge accepts HTTPS or loopback HTTP only and does not spend independently of the backend. It does not make a loopback server reachable from Claude's cloud.

MCP makes the same source-backed tools available to compatible agents; it does not establish that ChatGPT, Claude, or another agent is faster or more accurate. Those claims require a controlled comparison. The current automated proof exercises MCP protocol/tool calls and the desktop/phone shopper flow with synthetic transport, not a logged-in Claude conversation.

To record working functionality, run `DEMO_URL=<running-app-url> DEMO_OPERATOR_TOKEN=<operator-token> node scripts/research-demo.ts`. It captures guide creation, evidence, re-ranking, correction assessment and saved-guide/MCP controls into `.amp/in/artifacts/research-demo.gif`, plus desktop/phone screenshots. Live recording additionally requires `DEMO_ALLOW_LIVE=1` and the separately approved server budget gates; this is not an authorization to spend. Synthetic attempts/costs are labeled scripted/simulated, not real network calls or charges.
