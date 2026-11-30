# Deployment handoff

For the agent turning AnswerGraph into a hosted web app. It records the current merged behavior; the UI and `plan.sources` contracts are still changing, so re-read them at the final commit. No hosting provider is chosen or endorsed here, and nothing in this file authorizes a live model call.

## Real versus synthetic entry points

- The app is one Rust/Axum process serving the React SPA, REST, `/mcp` and the saved-guide pages. It is not a static site.
- `EMBER_MODE=fake` is the default. Fake mode serves recorded fixtures, labels responses `synthetic`, and is refused when `ANSWERGRAPH_PRODUCTION=1`.
- `EMBER_MODE=live` is real. It still refuses inference unless the approval gates below are set.
- [`deploy/cloudflare/`](../deploy/cloudflare/README.md) is a read-only packaging example: a locally built Linux/amd64 image and Worker path with 20 passing checks. It is **not** a deployment, has no credentials, and commits to no provider.

## Build and run

Use Node 24+, pnpm 10.34.9 and Rust 1.97.1.

```sh
pnpm install --frozen-lockfile
pnpm build                                  # tsc --noEmit && vite build web -> web/dist
cargo build --release -p answergraph-api --locked
BIND_ADDRESS=0.0.0.0 PORT=3000 ./target/release/answergraph-api
```

`web/dist` is served from the working directory by default; `BIND_ADDRESS` defaults to `127.0.0.1` and `PORT` to 3000.

**Health.** There is no `/health` endpoint today. The closest checks are `GET /` (SPA shell), `GET /api/research/status` (JSON with `authorized`, `writes_available`, `mode`, `model`, `mcp_path`) and `POST /mcp`. Add a dedicated health probe in the hosting layer or in a reviewed change; do not point a platform health check at `/mcp`.

**MCP.** `POST /mcp` is stateless Streamable HTTP, protocol `2025-11-25`, JSON responses, no SSE. Set `PUBLIC_ORIGIN` to the exact public origin so browser-origin checks pass; it must match scheme and host.

## State layout

| Path | Contents |
| --- | --- |
| `data/guides.db` | EventStore and published guide versions. |
| `data/trace.db` (or `TRACE_DB`) | Spend ledger, reservations, attempts and trace rows. |
| `data/research-cache/` | Private source snapshots; never publish. |

`data/` is gitignored. Persist it across restarts and mount it on durable storage.

**One authoritative ledger.** Exactly one `trace.db` must serve every instance. The `$10` total and `$7` guide caps are enforced from that ledger; a per-instance or per-restart copy lets concurrent instances each believe the full budget remains. Do not run multiple ledgers.

**Missing-ledger reset hazard — not yet solved.** If `TRACE_DB` is absent, the app creates a fresh empty ledger. Prior settled spend and retained reservations are then invisible, and the caps start over. There is no import or reconciliation path in this repository. Do not delete, rotate or "reset" the ledger; if it is lost, stop live inference and reconcile with the provider account first.

## Spend reconciliation before live use

Recorded live work is small but not zero:

- settled: **$0.005259**;
- uncertain retained reservations: **$0.029236**;
- committed: **$0.034495** against a self-imposed **$0.05** approval.

Reconcile the provider account and dashboard for the full date range before enabling live mode. Preserve uncertain reservations until resolved, and do not treat a rounded `$0.00` dashboard as zero spend. The hard cap is `$10` in total for the hackathon, including tests.

## Approval and environment gates

Live inference requires all of: `EMBER_MODE=live`, `ALLOW_LIVE_EMBER=1`, `EMBER_BUCKET=guide`, an absolute `EMBER_TOTAL_CEILING`, and `MODEL_API_KEY` or `EMBER_API_KEY`. Writes and trace access require `OPERATOR_TOKEN`. Browser sessions sign in through `/api/operator/sign-in`.

Keep fake mode and no key for CI, previews and any public snapshot. Do not set these gates just to make a page work.

## Security, auth and snapshot boundaries

- Anonymous reads: saved guides, intent resolution, comparison, and read-only MCP tools.
- Operator only: `build_guide`, `propose_challenge`, exploration planning/research, local offers, `/api/trace`, trace export, and all saved-exploration reads.
- The trace is operator-only and must never be public. Export it only through the reviewed exporter and redaction process.
- A public snapshot is built with `cargo run --locked -p answergraph-api --example export_public_guides -- --input data/guides.db --output <file>`; it contains published guide versions only. Run it against a consistent copy while private writes are stopped.
- A public process should have no `OPERATOR_TOKEN`, so writes, challenges and exploration are refused. `ANSWERGRAPH_PRODUCTION=1` refuses fake mode.
- There is no OAuth. Do not promise authenticated writes from every MCP client.
- Third-party notices ship at `web/public/third-party-notices.txt`; keep them served.

## Domain

`answergraph.vroomanalytics.com` is the user's target domain. It is not configured in this repository, DNS or any provider. Provision it, TLS and the `PUBLIC_ORIGIN` value as part of hosting.

## Current merged behavior

- `/` is the camera shopper: guide pages, evidence, re-ranking and correction assessment.
- `/explore` plans through Ember, runs bounded free searches, shows unverified leads and an optional consented local search. Plans and leads persist; local results do not.
- `/g/<id>` and `/g/<id>/v/<version>` serve saved guides.
- MCP exposes ten tools from `resolve_intent` to `search_local_offers`.

The UI and `plan.sources` contracts are changing; treat the merged code at the final integration commit as the source of truth. That exact commit is recorded in the private submission bundle metadata, not here.

## Acceptance checks the deployment agent must prove

1. Clean checkout builds with the pinned toolchain and serves the SPA at `/` with working assets.
2. `/api/research/status` reports the expected mode and `mcp_path`, and the chosen health probe returns success.
3. `/mcp` lists ten tools; public read tools work anonymously; `build_guide`, `propose_challenge`, exploration and local offers return 401 without the operator token.
4. A saved guide from the snapshot renders at `/g/<id>`; writes and `/api/trace` are denied.
5. The ledger survives a restart, a second instance shares the same `TRACE_DB`, and spend/reservations are unchanged by the restart.
6. Starting without an existing ledger is shown to be refused or reconciled; it is not silently reset into live use.
7. HTTPS on the target domain works, `PUBLIC_ORIGIN` matches exactly, and an unknown origin is rejected on `/mcp`.
8. No secrets appear in the image, environment dump or logs; the notices file is served.
9. Fake mode is off in production and the process refuses `ANSWERGRAPH_PRODUCTION=1` with fake mode.
10. Any live call is separately approved, reconciled against the provider account, and visible in the trace.
