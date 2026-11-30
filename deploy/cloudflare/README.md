# Cloudflare hosting — prepared locally, not deployed

This packages the existing Rust/Axum server, React assets and **public saved-guide snapshot** in a Cloudflare Container, reached through a Worker and one named Durable Object. Workers alone cannot run the native process and SQLite filesystem unchanged. No token, Cloudflare resource, domain or live inference is required for the offline checks below.

## Public, read-only operation

- `BIND_ADDRESS=0.0.0.0`, `PORT=3000`; local Rust development still defaults to `127.0.0.1`.
- `EMBER_MODE=live` preserves real saved-guide labeling; **it does not authorize inference**. `ALLOW_LIVE_EMBER=0`, `ANSWERGRAPH_PRODUCTION=1`, no Ember/model API key, and **absent `OPERATOR_TOKEN`** keep builds/challenges disabled, including through MCP. The existing API authorization is the write boundary; no separate read-only flag is needed.
- `TRACE_DB=/app/data/trace.db` is a **fresh empty ledger created at startup**, never copied from operational storage. Guide reads use the adjacent `/app/data/guides.db`. Public guide views retain their saved excerpts, attribution, content hashes and per-guide trace metadata, not operational ledger exports or source caches.
- The Worker starts the container with `enableInternet: false`, only explicit nonsecret environment values, and forwards all HTTP methods so read-only MCP tools and comparison POSTs work. It never forwards Worker secrets into the container.
- Only fixed name `public-guides` is routed. The current `durable_object` policy does **not** support `max_instances`; the fixed name bounds this Worker's request routing, not an account-wide hard spending limit. `lite` is 256 MiB / 1⁄16 vCPU; resize only after measuring. Instances stop after five minutes of Durable Object inactivity. Hosting still incurs Cloudflare charges.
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

The exporter refuses an existing output. To refresh, deliberately remove only the previously generated `deploy/cloudflare/snapshot/guides.db` and re-export. Review the guides' public content and licensing before publication; automated checks cannot certify the absence of a secret embedded in free-form guide text. Synthetic/unlabeled views, empty snapshots, operational events/tables, identities, symlinks and WAL sidecars are rejected by the packaging check. `snapshot/` is gitignored; regenerate it on the deployment machine. No snapshot is committed.

The root `.dockerignore` denies all inputs by default, allows build source/manifests and exactly the staged snapshot, and keeps operational `data/`, credentials, caches, traces, reports, local dependencies and Git history out of the build context. Docker uses explicit COPY instructions; never change these to `COPY . .`. A missing staged snapshot makes the image build fail rather than silently shipping no guides.

## Local container verification — after installing tools

Docker and Wrangler were not installed during preparation. These commands are a future local verification workflow, **not evidence already run**:

```sh
docker build --platform linux/amd64 -t answergraph-cloudflare .
docker run --rm --platform linux/amd64 -p 127.0.0.1:3000:3000 answergraph-cloudflare
```

In another terminal, inspect `/`, `/api/find_guides`, a returned `/g/<guide_id>` and `/api/get_guide/<guide_id>`, and POST read tools to `/mcp`. Check `/api/research/status` reports `authorized:false`, `writes_available:false`, `mode:"live"`; build/challenge attempts and trace routes must deny access. The image never receives your shell credentials automatically; do not use `--env-file`, pass API keys or mount private `data/`.

For the real local Worker-to-container path, use a running Docker-compatible engine, then run from `deploy/cloudflare/`:

```sh
npm install
npm run check
CLOUDFLARE_LOAD_DEV_VARS_FROM_DOT_ENV=false npm run dev
```

This is a separate tooling package pinned to Wrangler 4.169.1, not part of the root pnpm workspace; no tooling install or lockfile has been generated yet. Commit/review its generated lockfile when installing. Cloudflare requires `linux/amd64` images (this Mac is arm64); Wrangler builds for that target, while direct Docker builds must specify it. The Docker frontend stage uses the root frozen pnpm lockfile and Vite; run the repository TypeScript/test checks separately before release.

## Deployment later — requires fresh explicit approval

**Do not deploy yet.** Before any upload: finish local Docker/Worker smoke tests, inspect the image contents, verify Cloudflare Workers Paid/Containers availability and pricing, select the account and worker name, and recheck the current CLI/schema. Keep the eventual `CLOUDFLARE_API_TOKEN` only in the deployment shell or approved secret store; it is a deploy credential, never an app variable or Docker build argument. Do not paste it into config or a committed file.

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
