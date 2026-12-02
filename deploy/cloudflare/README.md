# Cloudflare hosting — prepared locally, not deployed

This packages the existing Rust/Axum server, React assets and **public saved-guide snapshot** in a Cloudflare Container, reached through a Worker and one named Durable Object. Workers alone cannot run the native process and SQLite filesystem unchanged. No token, Cloudflare resource, domain or live inference is required for the offline checks below.

## Public, read-only operation

- `BIND_ADDRESS=0.0.0.0`, `PORT=3000`; local Rust development still defaults to `127.0.0.1`.
- `EMBER_MODE=live` preserves real saved-guide labeling; **it does not authorize inference**. `ALLOW_LIVE_EMBER=0`, `ANSWERGRAPH_PRODUCTION=1`, no Ember/model API key, and **absent `OPERATOR_TOKEN`** keep builds/challenges disabled, including through MCP. The existing API authorization is the write boundary; no separate read-only flag is needed.
- `TRACE_DB=/app/data/trace.db` is a **fresh empty ledger created at startup**, never copied from operational storage. Guide reads use the adjacent `/app/data/guides.db`. Public guide views retain their saved excerpts, attribution, content hashes and per-guide trace metadata, not operational ledger exports or source caches.
- The Worker starts the container with `enableInternet: false`, only explicit nonsecret environment values, and forwards all HTTP methods so read-only MCP tools and comparison POSTs work. It never forwards Worker secrets into the container.
- Only fixed name `public-guides` is routed. The current `durable_object` policy does **not** support `max_instances`; the fixed name bounds this Worker's request routing, not an account-wide hard spending limit. `lite` is 256 MiB / 1⁄16 vCPU; the local measurement below is 14–23 MiB RSS, so it fits, but resize only after measuring on Cloudflare. Instances stop after five minutes of Durable Object inactivity. Hosting still incurs Cloudflare charges.
- SQLite needs a writable directory for startup migrations/WAL. This is **application-level read-only**, not an OS-read-only mount. Container filesystems are ephemeral; a restart restores the bundled snapshot and discards the fresh ledger. There is no persistent public write path or database synchronization.

## Prepare the safe build input (from repository root)

Requires the repository Rust toolchain and the `sqlite3` CLI. The repository exporter uses the EventStore public interface and writes only published guide versions into a fresh database; **do not replace this with `cp data/guides.db`**. Stop private writes while selecting the snapshot for a consistent export.

```sh
mkdir -p deploy/cloudflare/snapshot
cargo run --locked -p answergraph-api --example export_public_guides -- \
  --input data/guides.db --output deploy/cloudflare/snapshot/guides.db
node deploy/cloudflare/check-snapshot.mjs
node --test deploy/cloudflare/config.test.mjs
```

The exporter refuses an existing output. To refresh, deliberately remove only the previously generated `deploy/cloudflare/snapshot/guides.db` and re-export. Review the guides' public content and licensing before publication; automated checks cannot certify the absence of a secret embedded in free-form guide text. Synthetic/unlabeled views, empty snapshots, operational events/tables, identities, symlinks and WAL sidecars are rejected by the packaging check. `snapshot/` is gitignored except for `snapshot/guides.db`, which is committed so CI (the Fly deploy workflow) can build the image; regenerate and recommit it whenever published guides change.

The root `.dockerignore` denies all inputs by default, allows build source, the root `tsconfig.json` that sets Vite's JSX mode, manifests and exactly the staged snapshot, and keeps operational `data/`, credentials, caches, traces, reports, local dependencies and Git history out of the build context. Docker uses explicit COPY instructions; never change these to `COPY . .`. A missing staged snapshot makes the image build fail rather than silently shipping no guides.

## Local container and Worker verification — executed 2026-11-30

Run on Apple silicon with Homebrew `docker` and `docker-buildx`, Colima (ARM64 guest with Rosetta, 4 CPU / 4 GB / 20 GB), and the pinned Wrangler 4.169.1 under Node 24. The Docker CLI used a scratch `DOCKER_CONFIG` holding only the buildx plugin, so the shared Docker config was untouched. No Cloudflare credentials, account ID, token or upload were used.

### Image build

```sh
docker buildx build --load --platform linux/amd64 --provenance=false \
  -t answergraph-cloudflare:local .
```

- Manifest `sha256:0d259f1f…`, 32.8 MB image. Inside: an 11 MB `/app/answergraph-api`, `/app/web/dist/index.html` plus `assets/`, `/app/data/guides.db` (65,536 B) and **no** `trace.db` before the first start; runs as uid 10001 with only the explicit `BIND_ADDRESS`/`PORT`/`ANSWERGRAPH_PRODUCTION`/`EMBER_MODE`/`ALLOW_LIVE_EMBER`/`TRACE_DB` values.
- The first browser load caught a packaging defect: without the root `tsconfig.json`, Vite emits classic JSX and the page dies with `React is not defined`. The deny-all `.dockerignore` had kept that file out of the build context; it now allowlists `!tsconfig.json` and the web stage copies it after `pnpm install`, so the repository file is the single source of truth. The corrected bundle is 249,376 B and boots; the earlier 250,487 B bundle was the broken one.
- The final image is digest-identical to the intermediate build that supplied the JSX mode inline (`sha256:0d259f1f…`, `index-CH0_9jyK.js`), so nothing else moved. Every check and measurement below was re-run against this final image.
- The amd64 Rust release compile took 18 m 36 s under QEMU. The web stage builds natively because the Dockerfile pins it to `$BUILDPLATFORM`. That pin is load-bearing, not cosmetic: when the whole build was forced to amd64, esbuild died with `fatal error: concurrent map read and map write` inside Vite before any Rust compiled.
- `wrangler deploy --dry-run --outdir …` from `deploy/cloudflare/` built the same manifest `sha256:0d259f1f…` as the image run below and reported `Total Upload: 2.28 KiB / gzip: 1.03 KiB`, the `env.ANSWERGRAPH` Durable Object binding and the `AnswerGraph` container, then deleted its temporary image. The executable image was therefore rebuilt from cache with the identical digest.

### Runtime — direct container

`docker run --memory=256m --memory-swap=256m -p 127.0.0.1:$PORT:3000 answergraph-cloudflare:local`, supervised with `amp orb service`. All 20 checks passed:

- `/` 200 HTML; `/assets/index-CH0_9jyK.js` 200 `text/javascript` (249,376 B) and an unknown asset 404; `/g/<guide_id>` 200.
- A headless Chromium load of `/` (Playwright) renders the landing page with no page errors and no 4xx responses, through the direct container and through the Worker.
- `/api/research/status` → `{authorized:false, writes_available:false, mode:"live", model:"muse-ember-1.0", mcp_path:"/mcp"}`.
- `/api/find_guides` returns exactly the one published guide, `render_hash 65dba94c…`; `/api/get_guide/<id>` and `/api/get_guide/<id>/v/1` 200 with `view.synthetic:false`.
- Denied without a credential: `POST /api/build_guide` 401 `operator_sign_in_required`, `POST /api/propose_challenge` 401, `GET /api/trace` 401 with `WWW-Authenticate: Bearer`, `POST /api/trace/export.jsonl` 401. `/trace` is the public SPA shell only.
- `/mcp` lists exactly 7 tools and serves all five read tools (`resolve_intent`, `find_guides`, `get_guide`, `compare_products`, `explain_claim`); `build_guide` and `propose_challenge` return HTTP 401 with JSON-RPC `isError:true` and "Operator authorization is required"; an unsupported `mcp-protocol-version` is 400.

### Runtime — Wrangler Worker → Durable Object → container

`wrangler dev` from `deploy/cloudflare/` against the same Docker socket built the same manifest as the image above (tag `cloudflare-dev/answergraph-base-…`) and pulled `cloudflare/proxy-everything` for egress restriction. The same 20 checks passed through the Worker. 40 requests at concurrency 20 all returned 200 in 0.17 s total (max 0.13 s).

Measured:

- Cold start at lite-equivalent size (1/16 vCPU, 256 MiB): **7.2 s** from `docker run` to the first 200, inside the Worker's readiness budget.
- Worker cold path: after `docker stop` of the running container, the next request through the Worker recreated it and returned 200 in **1.03 s** at full host CPU. This is a local figure, not a Cloudflare cold-start measurement.
- Memory: **14 MiB idle to 23 MiB after the full check suite**, 3–6 pids, against the 256 MiB limit; no OOM and no restart. Wrangler does not apply instance sizing locally, so the limit was imposed with `--memory`.
- Ledger: the started container creates a fresh `trace.db`. The inspected copy has `calls=0`, `reservations=0`, `attempts=0`, `adjustments=0`, `trace_ids=0`, `dedupe=0` and one `circuit_state` row — no denied request is traced.
- Egress: `enableInternet:false` is enforced locally. The app container joins the proxy sidecar's network namespace, where DNS resolution fails and direct-IP TLS is dropped.
- Origin gate: the Worker forwards to `http://container/…` and deletes `Host`, so the app's loopback-origin fallback cannot match a browser `Origin`. Through the Worker, `Origin: http://127.0.0.1:8787` is 403 until the Worker var `PUBLIC_ORIGIN` equals it exactly (then 200); `https://evil.example` stays 403; headerless MCP clients work either way. Set `PUBLIC_ORIGIN` before a browser client is expected.

### Demo recording

`docs/demos/cloudflare-local.gif` (10.7 s, 960×785, 3.6 MB) was recorded through this local Wrangler Worker on 2026-11-30. It opens the saved guide `camera-live-cf533039…`, changes the priority so the top preference fit re-scores 40.8 → 11.1, then opens the source-linked evidence and the provenance panel. This is a local Worker recording, not a public deployment: it reuses the already-published saved guide and made **no new model calls or paid requests** — the only requests were `/api/research/status`, `/api/get_guide/<id>` and `/api/compare_products`. The guide's earlier Ember extraction is shown as saved provenance, not as a call made during the recording.

Not verified locally: Cloudflare's own runtime, image push/pull, HTTPS routing, Durable Object SQLite persistence, paid-plan/Containers availability, Cloudflare cold-start and lite-CPU behavior, and any external MCP client connecting to a deployed origin.

### Tooling

This is a separate package pinned to Wrangler 4.169.1, not part of the root pnpm workspace. Installing it generated `deploy/cloudflare/package-lock.json`; commit that lockfile with this change. Cloudflare requires `linux/amd64` images (this Mac is arm64); Wrangler builds for that target, and direct Docker builds must pass `--platform linux/amd64`. The web stage uses the root frozen pnpm lockfile and Vite; run the repository TypeScript/test checks separately before release.

## Deployment later — requires fresh explicit approval

**Do not deploy yet.** The local Docker image and Worker-to-container smoke tests above are done; the remaining gates are all external:

- Verify Workers Paid/Containers availability and current pricing for the selected account.
- Choose the account and worker name, and recheck the current CLI/schema and container limits.
- Decide the canonical public HTTPS origin and set it as the Worker var `PUBLIC_ORIGIN` before any browser-origin MCP client is expected.
- Recheck the snapshot on the deployment machine (regenerate it there; it is not committed) and review its public content.
- Obtain explicit approval for the upload itself, then verify the public HTTPS route, saved-guide reads, write denials and one real MCP client against the deployed origin.

Keep the eventual `CLOUDFLARE_API_TOKEN` only in the deployment shell or approved secret store; it is a deploy credential, never an app variable or Docker build argument. Do not paste it into config or a committed file.

After the user authorizes deployment, an operator can supply `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` and run `npx wrangler deploy` from `deploy/cloudflare/` using its installed, pinned tooling. This is intentionally not a package script or CI workflow. `workers_dev:true` publishes a public HTTPS endpoint; no custom domain is configured. For browser-origin MCP clients, set the exact canonical HTTPS origin as the Worker's nonsecret `PUBLIC_ORIGIN` variable (forwarded explicitly); headerless remote MCP clients do not need it. No CORS wildcard is added.

Deployment is not transactional: Worker activation can precede a failed image build/push. Do not use deploy as a build test. With `durable_object` scheduling, existing instances keep their old image until they stop; this minimal app adopts the updated digest on the next cold start (normally after five idle minutes), not immediate forced rollout. Continuous traffic can keep the previous snapshot running; arrange an explicit maintenance stop if an immediate refresh is required. Verify the public HTTPS route, saved guide and write denials after any authorized deployment. Durable Object Workers do not provide full-app Version URLs.

## Official API/config sources checked 2026-11-30

- [Durable Object Container API](https://developers.cloudflare.com/containers/api/durable-object-container/): `start`, `images`, `getTcpPort`, `setInactivityTimeout`; startup does not imply readiness.
- [Stateless example](https://developers.cloudflare.com/containers/examples/stateless/): shared startup promise, readiness polling, request rewrite and fixed named instance routing.
- [Scheduling policies](https://developers.cloudflare.com/containers/configuration/scheduling-policy/): current `durable_object` beta policy; `default` deprecated; no `max_instances` for this policy.
- [Wrangler configuration](https://developers.cloudflare.com/containers/configuration/wrangler/) and [image management](https://developers.cloudflare.com/containers/guides/image-management/): named `images.base` with `dockerfile`/`build_context`, SQLite `exports` declaration (not legacy migrations).
- [Migration from Container class](https://developers.cloudflare.com/containers/guides/migrate-to-durable-object-container-api/): `@cloudflare/containers` deprecated; this Worker uses the native API and needs no package wrapper.
- [Get started](https://developers.cloudflare.com/containers/get-started/) and [deploy behavior](https://developers.cloudflare.com/containers/guides/deploy/): Paid plan, Docker and amd64 requirements, nontransactional activation and first-deploy delays.

Offline tests check packaging contracts and proxy logic with a stub DurableObject base; they do **not** validate the actual Cloudflare runtime, Docker image, account permissions, resource availability, HTTPS routing, cold-start latency or memory sufficiency. No deployment or paid inference has been performed.
