# Static assets are architecture-neutral; keep esbuild native on ARM build hosts.
FROM --platform=$BUILDPLATFORM node:24-bookworm-slim AS web
WORKDIR /build
RUN npm install --global pnpm@10.34.9
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
# Vite takes the automatic JSX runtime from this file; without it the bundle throws "React is not defined".
COPY tsconfig.json tsconfig.json
COPY web/index.html web/index.html
COPY web/src web/src
COPY web/public web/public
RUN pnpm exec vite build web

FROM rust:1.97.1-bookworm AS api
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
RUN cargo build --release --locked -p answergraph-api --bin answergraph-api

FROM debian:bookworm-slim
WORKDIR /app
RUN useradd --uid 10001 --create-home answergraph \
  && mkdir -p /app/data /app/seed \
  && chown answergraph /app/data
COPY --from=api /build/target/release/answergraph-api /app/answergraph-api
COPY --from=web /build/web/dist /app/web/dist
# The seed lives outside the volume mount so a mounted /app/data cannot hide it.
COPY --chown=answergraph:answergraph deploy/cloudflare/snapshot/guides.db /app/seed/guides.db
COPY --from=web /build/web/dist/third-party-notices.txt /app/THIRD_PARTY_NOTICES.md
COPY deploy/fly/entrypoint.sh /usr/local/bin/entrypoint.sh
RUN chmod 755 /usr/local/bin/entrypoint.sh
ENV BIND_ADDRESS=0.0.0.0 PORT=3000 ANSWERGRAPH_PRODUCTION=1 EMBER_MODE=live ALLOW_LIVE_EMBER=0 TRACE_DB=/app/data/trace.db
EXPOSE 3000
# The entrypoint fixes volume ownership, seeds guides.db once, then drops to uid 10001.
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
