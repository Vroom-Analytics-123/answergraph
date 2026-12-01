# Deployment handoff

For the agent turning AnswerGraph into a hosted web app. Architecture, request flows and trust boundaries are in [under-the-hood.md](under-the-hood.md); this page covers only what hosting must do. The UI and `plan.sources` contracts are still changing, so re-read them at the final commit. No hosting provider is chosen or endorsed here, and nothing in this file authorizes a live model call.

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
EMBER_MODE=fake BIND_ADDRESS=0.0.0.0 PORT=3000 ./target/release/answergraph-api
```

Set the mode explicitly in every launch command so a production gate is never enabled by accident. `web/dist` is served from the working directory by default; `BIND_ADDRESS` defaults to `127.0.0.1` and `PORT` to 3000.

**Health.** There is no `/health` endpoint today. The closest checks are `GET /` (SPA shell), `GET /api/research/status` (JSON with `authorized`, `writes_available`, `mode`, `model`, `mcp_path`) and `POST /mcp`. Add a dedicated health probe in the hosting layer or in a reviewed change; do not point a platform health check at `/mcp`.

**MCP.** `POST /mcp` is stateless Streamable HTTP, protocol `2025-11-25`, JSON responses, no SSE. Set `PUBLIC_ORIGIN` to the exact public origin so browser-origin checks pass; it must match scheme and host.

## State layout

| Path | Contents |
| --- | --- |
| `data/guides.db` | EventStore and published guide versions. |
| `data/trace.db` (or `TRACE_DB`) | Spend ledger, reservations, attempts and trace rows. |
| `data/research-cache/` | Private source snapshots; never publish. |

`data/` is gitignored. Persist it across restarts and mount it on durable storage.

**One writer, one ledger.** The current supported shape is a single writer on a single machine. Exactly one `trace.db` serves that writer; the default `$10` total and `$7` guide caps are enforced from it. A hosted deployment may publish an explicit cap up to `$25` with `ANSWERGRAPH_HOSTED_BUDGET_USD`; the default for every other caller stays `$10`. Do not run multiple API instances or per-instance/per-restart copies of the ledger: each would believe the full budget remains.

**Missing-ledger reset hazard — not yet solved.** If `TRACE_DB` is absent, the app creates a fresh empty ledger. Prior settled spend and retained reservations are then invisible, and the caps start over. The ledger does expose `Ledger::prior_spend(amount, note)` in `crates/providers/src/spend_guard.rs`, an internal adjustment that reduces remaining budget and stays out of the export. That is not a turnkey operator migration, backup/restore or reconciliation workflow. Do not delete, rotate or reset the ledger; if it is lost, stop live inference and reconcile with the provider account first.

## Spend reconciliation before live use

Recorded live work is small but not zero:

- settled: **$0.005259**;
- uncertain retained reservations: **$0.029236**;
- committed: **$0.034495** against a self-imposed **$0.05** approval.

Reconcile the provider account and dashboard for the full date range before enabling live mode. Preserve uncertain reservations until resolved, and do not treat a rounded `$0.00` dashboard as zero spend. The default hard cap is `$10` in total for the hackathon, including tests; the hosted Fly app is explicitly configured for a `$25` total with `ANSWERGRAPH_HOSTED_BUDGET_USD=25.00`, which replaces the `$10` limit only for that process.

## Approval and environment gates

Live inference requires all of: `EMBER_MODE=live`, `ALLOW_LIVE_EMBER=1`, `EMBER_BUCKET=guide`, an absolute `EMBER_TOTAL_CEILING`, and `MODEL_API_KEY` or `EMBER_API_KEY`. Trace access requires `OPERATOR_TOKEN`; browser sessions sign in through `/api/operator/sign-in`. A hosted deployment may also set `ANSWERGRAPH_HOSTED_BUDGET_USD` (up to `25.00`) and `ANSWERGRAPH_HOSTED_GUIDE_USD`, and may open the research surface to visitors with `ANSWERGRAPH_PUBLIC_WRITES=1`. Public writes never open the trace.

Fake mode is for local work and CI where `ANSWERGRAPH_PRODUCTION` is unset. A production process (`ANSWERGRAPH_PRODUCTION=1`) refuses fake mode, so a read-only public snapshot runs `EMBER_MODE=live` with `ALLOW_LIVE_EMBER=0`, no model key and no operator token. Do not enable the live gates just to make a page work.

## Security, auth and snapshot boundaries

- Anonymous reads: saved guides, intent resolution, comparison, and read-only MCP tools.
- Operator only: `/api/trace`, trace export, and operator sign-in.
- Default shape: `build_guide`, `propose_challenge`, exploration planning/research, local offers
  and saved-exploration reads also require the operator credential.
- Hosted public shape (`ANSWERGRAPH_PUBLIC_WRITES=1`): the research surface is open to visitors
  without the operator credential; the trace and export remain operator-only.
- The trace is operator-only and must never be public. Export it only through the reviewed exporter and redaction process.
- A public snapshot is built with `cargo run --locked -p answergraph-api --example export_public_guides -- --input data/guides.db --output <file>`; it contains published guide versions only. Run it against a consistent copy while private writes are stopped.
- **Read-only snapshot shape:** no `OPERATOR_TOKEN` and no model key; writes, challenges and exploration are refused.
- **Hosted live shape:** configures a private `OPERATOR_TOKEN` for the trace and may open public research with `ANSWERGRAPH_PUBLIC_WRITES=1`. Do not force a tokenless process or deny authenticated writes when live operation is intended.
- There is no OAuth. Do not promise authenticated writes from every MCP client.
- Third-party notices ship at `web/public/third-party-notices.txt`; keep them served.

## Domain

`answergraph.vroomanalytics.com` is the user's target domain. It is not configured in this repository, DNS or any provider. Provision it, TLS and the `PUBLIC_ORIGIN` value as part of hosting.

## Current merged behavior

- `/` is the product home: an intent entry that hands a typed query to `/explore` in this tab's memory, never the URL.
- `/cameras` is the camera guide flow: guide pages, evidence, re-ranking and correction assessment.
- `/explore` plans through Ember, runs bounded free searches, shows unverified leads and an optional consented local search. Plans and leads persist; local results do not.
- `/g/<id>` and `/g/<id>/v/<version>` serve saved guides; `/trace` is the operator console.
- MCP exposes ten tools from `resolve_intent` to `search_local_offers`.

The UI and `plan.sources` contracts are changing, including an open API-owner change to `under-the-hood.md`; treat the merged code at the final integration commit as the source of truth. That exact commit is recorded in the private submission bundle metadata, not here.

## Acceptance checks the deployment agent must prove

1. Clean checkout builds with the pinned toolchain and serves the SPA at `/` (product home), `/cameras` and `/explore` with working assets.
2. `/api/research/status` reports the expected mode and `mcp_path`, and the chosen health probe returns success.
3. `/mcp` lists ten tools and public read tools work anonymously. In the default shape, unauthenticated writes return 401. In the hosted live shape, public writes work without the operator credential when `ANSWERGRAPH_PUBLIC_WRITES=1`, and an authenticated operator can still build, challenge and explore; in the read-only snapshot shape, those writes stay denied.
4. A published guide renders at `/g/<id>` from the configured state, and `/api/trace` is denied to anonymous callers in both shapes.
5. The ledger survives a restart with spend and reservations unchanged. The supported shape is one writer on one machine; do not use multiple instances sharing SQLite as proof.
6. Starting without an existing ledger is shown to fail closed for live use or to be explicitly reconciled; it is not silently reset into live use.
7. HTTPS on the target domain works, `PUBLIC_ORIGIN` matches exactly, and an unknown origin is rejected on `/mcp`.
8. No secrets appear in the image, environment dump or logs; the notices file is served.
9. The deployed process matches its chosen shape: production refuses fake mode, and a read-only snapshot runs live mode with `ALLOW_LIVE_EMBER=0` and no key.
10. Any live call is separately approved, reconciled against the provider account, and visible in the trace.
11. Acceptance covers the shape actually deployed, not only a read-only snapshot.
