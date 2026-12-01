# Deploy the read-only demo to Fly.io

One `shared-cpu-1x` 256MB Machine, no volume, no secrets. Public reads only:
builds, challenges, exploration and local search stay unauthorized. Cost is
~$2.19/mo compute plus pennies of egress, covered by the Free plan's $5.

## 0. Prerequisites

- Fly.io account on the **Free plan** with a card added. Without a card the account
  gets only a one-time $1 credit that expires after 7 days; adding a card gives $5
  of usage every month and keeps the organization on the Free plan, charged nothing
  while usage stays under $5. Each card can back only one Free organization, and
  only the personal organization can be on the Free plan.
- `flyctl` installed.
- An API token in `FLY_API_TOKEN`, exported in the shell only and never committed.
- The sanitized public snapshot, built from private data on the machine that has it:

```sh
cargo run --locked -p answergraph-api --example export_public_guides -- \
  --input data/guides.db --output deploy/cloudflare/snapshot/guides.db
node deploy/cloudflare/check-snapshot.mjs
```

The image build hard-copies `deploy/cloudflare/snapshot/guides.db`; without it the
build fails on purpose. Never substitute `cp data/guides.db`.

## 1. Create the app, a token, and addresses

App names are global; change `app` in `fly.toml` if this one is taken.

```sh
fly apps create answergraph-vroomanalytics
```

An app-scoped deploy token is the narrowest credential that can deploy this app,
and it can only be created once the app exists. Keep the whole printed value,
including the `FlyV1 ` prefix and the space after it, in the environment only:

```sh
fly tokens create deploy -a answergraph-vroomanalytics --name answergraph-hackathon --expiry 72h
export FLY_API_TOKEN='FlyV1 fm2_...'   # paste the value that command printed
fly tokens list -a answergraph-vroomanalytics
```

`fly tokens create org` also exists, but it can create apps and manage other
organization resources; a deploy does not need that much access.

```sh
fly ips allocate-v4 --shared -a answergraph-vroomanalytics
fly ips allocate-v6 -a answergraph-vroomanalytics
fly ips list -a answergraph-vroomanalytics
```

Shared IPv4, IPv6 and the first 10 single-hostname certificates are free.
Do **not** allocate a dedicated IPv4 ($2/mo), a volume, or Managed Postgres on
the Free plan.

## 2. Deploy one Machine

```sh
fly deploy --ha=false --remote-only -a answergraph-vroomanalytics
fly status -a answergraph-vroomanalytics
fly logs -a answergraph-vroomanalytics
```

`--ha=false` is load-bearing: without it `fly deploy` creates two Machines, which
nearly consumes the whole $5 allowance.

## 3. Certificate

```sh
fly certs add answergraph.vroomanalytics.com -a answergraph-vroomanalytics
fly certs setup answergraph.vroomanalytics.com -a answergraph-vroomanalytics
```

`certs setup` prints the exact A/AAAA values and (for proxied DNS) a
`_fly-ownership` TXT record. Use those values, not the placeholders below.

## 4. Cloudflare DNS (zone `vroomanalytics.com`)

Recommended first: DNS only, so Let's Encrypt validates directly.

| Type | Name | Content | Proxy |
| --- | --- | --- | --- |
| A | `answergraph` | shared IPv4 from `fly ips list` | DNS only |
| AAAA | `answergraph` | IPv6 from `fly ips list` | DNS only |

Wait, then confirm issuance:

```sh
fly certs check answergraph.vroomanalytics.com -a answergraph-vroomanalytics
```

To put Cloudflare's proxy in front instead (orange cloud), keep A/AAAA proxied,
add the `_fly-ownership.answergraph` TXT record, set SSL/TLS to **Full (strict)**
and enable **Always Use HTTPS**. If validation stalls, switch back to DNS only.
Leave Bot Fight Mode off for this hostname so MCP clients and `curl` aren't
challenged. DNS names are case-insensitive: always use lowercase `answergraph`.

## 5. Verify

```sh
curl -sS https://answergraph.vroomanalytics.com/api/research/status
curl -sS https://answergraph.vroomanalytics.com/api/find_guides
curl -sS -o /dev/null -w '%{http_code}\n' https://answergraph.vroomanalytics.com/api/trace   # expect 401
curl -sS -X POST https://answergraph.vroomanalytics.com/mcp \
  -H 'content-type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"curl","version":"1"}}}'
```

Expect `authorized:false`, `writes_available:false`, `mode:"live"`, the seeded
guides from `find_guides`, and a 401 on `/api/trace`. Check `/g/<guide_id>`
renders and `/trace` shows the signed-out shell.

## 6. Cost guardrails

- One 256MB Machine: $2.19/mo. Shared IPs and certs: $0. Egress: $0.02/GB.
- No volume, no second Machine, no dedicated IPv4, no Postgres.
- Watch usage at fly.io/dashboard → Billing. Crossing $5 moves the org to Pay As
  You Go and bills the whole month from the first cent (roughly $2.40 here).
- The app never stops, so there is no cold start for judges.

## 7. Teardown

```sh
fly apps destroy answergraph-vroomanalytics
```

There is no volume to delete. Revoke the token after the hackathon:

```sh
fly tokens list -a answergraph-vroomanalytics   # copy the token id
fly tokens revoke <token id>
```

## Troubleshooting

- Build: `.../guides.db: not found` — snapshot missing or not generated.
- Boot: guide database is not writable — only happens if a volume is mounted at
  `/app/data` (Fly volumes are root-owned); this config intentionally has none.
- Certificate stuck while proxied — missing `_fly-ownership` TXT or SSL mode not
  Full (strict); clear the proxy or import a Cloudflare Origin Certificate.
- Health check red — check `fly logs`; the app must listen on `0.0.0.0:3000`.