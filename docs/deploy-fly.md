# Deploy the hosted live app to Fly.io

This is the hosted shape: one Fly Machine with a persistent volume, live Ember planning and
extraction, live Exa search, and public explore/search/generation. The operator trace and its
export stay private behind `OPERATOR_TOKEN`. The published Ember allowance is **$25 total** for
this hosted app; every other caller keeps the **$10** default.

## What runs

- One `shared-cpu-1x` Machine in `iad`, never sleeping.
- One volume mounted at `/app/data` holding:
  - `guides.db` — the private guide store, seeded once from the image;
  - `trace.db` — the spend ledger, reservations and the private trace.
- Public visitors can plan, research sources, search local offers and build guides without an
  operator credential. They never receive one, and `/api/trace` plus its export still answer
  `401`.
- `OPERATOR_TOKEN` is still required for the trace console and export. Set it as a secret.

Exactly one Machine is load-bearing: the ledger is a single SQLite file, and two Machines would
each believe the full budget remained. `fly.toml` pins `min_machines_running = 1`,
`auto_stop_machines = "off"` and `auto_start_machines = false`; deploy with `--ha=false` and
never scale above one.

## Cost, honestly

At the [official Fly rates](https://fly.io/docs/about/pricing) checked December 1, 2026,
this 256 MB Machine in `iad` costs $2.19 per 30 days, plus $0.15 for its 1 GB volume
and $0.02/GB outbound traffic to North America/Europe. Eligible personal organizations on
the Free plan receive $5 usage/month after adding a card; confirm your plan in Billing.
This is not a hosting hard cap: usage can move the account to paid billing. The billable pieces are:

- one Machine running continuously (the dominant cost);
- one volume, billed per GB-month (1 GB is plenty for this app);
- egress (small for text pages and JSON);
- Ember inference, hard-capped at **$25 total** by the ledger;
- optional Exa usage if you supply `EXA_API_KEY`; the keyless endpoint is rate-limited and free
  to try, but it is not a production SLA.

The app itself refuses a live call once committed spend plus the next worst-case reservation would
exceed the published cap. That cap includes tests and retries, so it is a ceiling, not a promise
that $25 will be spent.

## 0. Prerequisites

- A Fly.io account with a card on file and `flyctl` installed.
- An API token in `FLY_API_TOKEN`, exported in the shell only and never committed.
- The sanitized public snapshot, built from private data on the machine that has it:

```sh
cargo run --locked -p answergraph-api --example export_public_guides -- \
  --input data/guides.db --output deploy/cloudflare/snapshot/guides.db
node deploy/cloudflare/check-snapshot.mjs
```

The image build hard-copies `deploy/cloudflare/snapshot/guides.db` into `/app/seed/guides.db`;
without it the build fails on purpose. Never substitute `cp data/guides.db`.

## 1. Create the app, volume and addresses

App names are global; change `app` in `fly.toml` if this one is taken.

```sh
fly apps create answergraph-vroomanalytics
fly volumes create answergraph_data --region iad --size 1 -a answergraph-vroomanalytics
fly ips allocate-v4 --shared -a answergraph-vroomanalytics
fly ips allocate-v6 -a answergraph-vroomanalytics
fly ips list -a answergraph-vroomanalytics
```

A deploy token is the narrowest credential that can deploy this app. Keep the whole printed value,
including the `FlyV1 ` prefix and the space after it, in the environment only:

```sh
fly tokens create deploy -a answergraph-vroomanalytics --name answergraph-hosted --expiry 72h
export FLY_API_TOKEN='FlyV1 fm2_...'   # paste the value that command printed
```

Do **not** allocate a dedicated IPv4 (billed separately) or Managed Postgres.

## 2. Set the secrets

Use an existing Fly CLI login or an app deploy token. Never write secret values to `fly.toml`,
Git, command arguments or shell history. In Bash, securely enter the model key through stdin:

```sh
read -r -s -p 'Ember API key: ' EMBER_API_KEY; printf '\n'
printf 'EMBER_API_KEY="%s"\n' "$EMBER_API_KEY" | fly secrets import --stage -a answergraph-vroomanalytics
unset EMBER_API_KEY
printf 'OPERATOR_TOKEN=%s\n' "$(openssl rand -hex 32)" | fly secrets import --stage -a answergraph-vroomanalytics
```

Store the operator token in your password manager if you need to sign in to `/trace`; alternatively
generate it into a protected local file and import from that file. The initial deployment stages
secrets without restarting any existing Machine. The configured deployment uses keyless Exa.

- `EMBER_API_KEY` (or `MODEL_API_KEY`) is the server-side Ember key. It is never sent to a browser.
- `OPERATOR_TOKEN` protects `/api/trace` and the trace export. It is not the same thing as public
  write access and is never handed to visitors.
- `EXA_API_KEY` is optional. The search client sends it as the `x-api-key` header to
  `mcp.exa.ai/mcp`. Keyless search works at a free rate limit and requires a direct IPv4 path;
  an Exa key moves usage to your Exa plan and is billed by Exa at its current rates.

Check what is set without printing values:

```sh
fly secrets list -a answergraph-vroomanalytics
```

## 3. Deploy exactly one Machine

```sh
fly deploy --ha=false --remote-only -a answergraph-vroomanalytics
fly status -a answergraph-vroomanalytics     # expect exactly one Machine
fly logs -a answergraph-vroomanalytics
```

`--ha=false` is load-bearing: without it `fly deploy` can create two Machines, splitting the
ledger and nearly doubling cost.

On first boot the entrypoint:

1. creates `/app/data` if the volume is empty;
2. `chown`s it to uid/gid 10001 (Fly volumes mount root-owned, while the app runs unprivileged);
3. copies `/app/seed/guides.db` to `/app/data/guides.db` only when that file is absent;
4. drops from root to uid 10001 with `setpriv` and execs the API.

The app never rewrites the seed. Restarts and redeploys keep the volume, so guides, traces and
spend survive. Do not delete or recreate the volume to "reset" the app; that also resets the
ledger and can let spend start over.

## 4. Budget configuration

The default published caps remain `$10` total and `$7` guide envelope for every caller that does
not opt in. The hosted app opts in explicitly:

| Variable | Meaning |
| --- | --- |
| `ANSWERGRAPH_HOSTED_BUDGET_USD` | Published total for this process. Omitted or empty means `$10`. Maximum `$25.00`. |
| `ANSWERGRAPH_HOSTED_GUIDE_USD` | Guide envelope inside the total. Defaults to the total, so the advertised total is reachable. Must not exceed the total. |
| `EMBER_TOTAL_CEILING` | The per-request absolute ceiling. It is tightened against the published caps and can never widen them. |

`fly.toml` sets both the hosted budget and `EMBER_TOTAL_CEILING` to `25.00`. The trace summary
(`/api/trace`) and `/api/research/status` report the caps actually in force. A guide-bucket
reservation is bounded by the guide envelope; setting it to the total is what makes the advertised
`$25` accurate instead of an unreachable headline.

To lower the cap later, change both values and redeploy, or set `EMBER_TOTAL_CEILING` as a secret
to a lower value. Lowering is always safe; the ledger keeps prior spend.

## 5. Public access and auth

`ANSWERGRAPH_PUBLIC_WRITES=1` opens the research surface — explore planning, source research,
local offers, guide building and correction proposals — to callers without `OPERATOR_TOKEN`. It
does not open the trace: `/api/trace` and `/api/trace/export.jsonl` still require the operator
credential. The browser never receives that credential.

`/api/research/status` reports:

```json
{
  "authorized": false,
  "public_writes": true,
  "writes_available": true,
  "mode": "live",
  "caps": { "total": "25.000000", "guide": "25.000000" }
}
```

Set `ANSWERGRAPH_PUBLIC_WRITES=0` to close public writes while keeping the live operator path.

There is no per-IP request limiter. Public spend is bounded by the `$25` ledger cap and by the
existing search and model request limits, not by a per-visitor quota. If abuse becomes a concern,
close public writes or lower the cap.

## 6. Certificate and DNS

```sh
fly certs add answergraph.vroomanalytics.com -a answergraph-vroomanalytics
fly certs setup answergraph.vroomanalytics.com -a answergraph-vroomanalytics
```

`certs setup` prints the exact A/AAAA values and (for proxied DNS) a `_fly-ownership` TXT record.
Use those values, not placeholders.

Recommended first: DNS only, so Let's Encrypt validates directly.

| Type | Name | Content | Proxy |
| --- | --- | --- | --- |
| A | `answergraph` | shared IPv4 from `fly ips list` | DNS only |
| AAAA | `answergraph` | IPv6 from `fly ips list` | DNS only |

```sh
fly certs check answergraph.vroomanalytics.com -a answergraph-vroomanalytics
```

To proxy through Cloudflare instead, keep A/AAAA proxied, add the `_fly-ownership.answergraph` TXT
record, set SSL/TLS to **Full (strict)**, enable **Always Use HTTPS**, and leave Bot Fight Mode off
so MCP clients and `curl` are not challenged. DNS names are case-insensitive: use lowercase
`answergraph`.

Until DNS is ready, use `https://answergraph-vroomanalytics.fly.dev`. `PUBLIC_ORIGIN` starts at
that address for browser MCP requests. After custom-domain TLS validates, change it to
`https://answergraph.vroomanalytics.com` and redeploy (or set that non-secret environment value
on Fly). Ordinary same-origin REST requests work on either hostname.

## 7. Verify

```sh
curl -sS https://answergraph.vroomanalytics.com/api/research/status
curl -sS https://answergraph.vroomanalytics.com/api/find_guides
curl -sS -o /dev/null -w '%{http_code}\n' https://answergraph.vroomanalytics.com/api/trace   # expect 401
curl -sS -X POST https://answergraph.vroomanalytics.com/mcp \
  -H 'content-type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"curl","version":"1"}}}'
```

Expect `mode:"live"`, `public_writes:true`, `caps.total:"25.000000"`, seeded guides from
`find_guides`, and a `401` on `/api/trace`. Check `/g/<guide_id>` renders and `/trace` shows the
signed-out shell. A public plan against `/api/explore/plan` should return a real plan and one
trace row visible only through the operator console.

Confirm one Machine and one volume:

```sh
fly status -a answergraph-vroomanalytics
fly volumes list -a answergraph-vroomanalytics
```

## 8. Kill switch

Any of these stops paid work without destroying state:

```sh
# Stop all live Ember calls; reads and saved guides keep working.
fly secrets set ALLOW_LIVE_EMBER=0 -a answergraph-vroomanalytics

# Close public planning/search/generation while keeping the operator path.
fly secrets set ANSWERGRAPH_PUBLIC_WRITES=0 -a answergraph-vroomanalytics

# Stop the Machine entirely; the volume and ledger stay intact.
fly scale count 0 -a answergraph-vroomanalytics
```

`ALLOW_LIVE_EMBER=0` is checked at the network boundary on every attempt, so it takes effect after
the restart that `fly secrets set` triggers. Lowering `EMBER_TOTAL_CEILING` also refuses further
spend once committed reservations reach it.

## 9. Teardown

```sh
fly apps destroy answergraph-vroomanalytics
fly volumes list -a answergraph-vroomanalytics   # delete the volume if the app did not
```

Revoke the deploy token after the hackathon:

```sh
fly tokens list -a answergraph-vroomanalytics   # copy the token id
fly tokens revoke <token id>
```

## Troubleshooting

- **Build: `.../guides.db: not found`** — snapshot missing or not generated.
- **Boot: guide database is not writable** — the entrypoint could not `chown` the volume. Confirm
  the container starts as root and that `setpriv` exists (it does in `debian:bookworm-slim`).
- **Seed missing after a redeploy** — `/app/data/guides.db` already exists, so the seed is not
  recopied. That is intentional; deleting it reseeds on the next boot but does not touch the
  ledger.
- **`budget_exhausted` before $25** — check the guide envelope and prior spend in `/api/trace`.
  The `$25` total includes outstanding reservations and any reconciled prior spend.
- **`ember_key_required` / `absolute_ceiling_required`** — a secret or the hosted budget env is
  missing; live mode refuses rather than guessing.
- **Certificate stuck while proxied** — missing `_fly-ownership` TXT or SSL mode not
  Full (strict); clear the proxy or import a Cloudflare Origin Certificate.
- **Health check red** — check `fly logs`; the app must listen on `0.0.0.0:3000`.

## Limitations

- One writer, one Machine. There is no multi-instance ledger or shared budget.
- The volume is not a backup. Snapshot it before changing the app if the trace matters.
- Public writes have no per-visitor quota; the `$25` ledger cap is the spend guard.
- Keyless Exa search is rate-limited and needs a direct IPv4 path; use `EXA_API_KEY` for
  production limits.
