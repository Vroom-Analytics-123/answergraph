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
# The notice ships as a served asset at /third-party-notices.txt as well as inside the image.
COPY THIRD_PARTY_NOTICES.md web/public/third-party-notices.txt
RUN pnpm exec vite build web

FROM rust:1.97.1-bookworm AS api
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
RUN cargo build --release --locked -p answergraph-api --bin answergraph-api

FROM debian:bookworm-slim
WORKDIR /app
RUN useradd --uid 10001 --create-home answergraph && mkdir /app/data && chown answergraph /app/data
COPY --from=api /build/target/release/answergraph-api /app/answergraph-api
COPY --from=web /build/web/dist /app/web/dist
COPY --chown=answergraph:answergraph deploy/cloudflare/snapshot/guides.db /app/data/guides.db
COPY --chown=answergraph:answergraph THIRD_PARTY_NOTICES.md /app/THIRD_PARTY_NOTICES.md
ENV BIND_ADDRESS=0.0.0.0 PORT=3000 ANSWERGRAPH_PRODUCTION=1 EMBER_MODE=live ALLOW_LIVE_EMBER=0 TRACE_DB=/app/data/trace.db
USER answergraph
EXPOSE 3000
CMD ["/app/answergraph-api"]
