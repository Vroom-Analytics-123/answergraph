#!/bin/sh
# A Fly volume mounts root-owned at /app/data and hides the image's seed database. Fix ownership,
# seed the guide store once, then drop from root to the unprivileged app user (uid 10001).
set -eu

data=/app/data
mkdir -p "$data"
if [ "$(id -u)" = "0" ]; then
  chown -R 10001:10001 "$data"
fi
if [ ! -f "$data/guides.db" ]; then
  cp /app/seed/guides.db "$data/guides.db"
  chown 10001:10001 "$data/guides.db" 2>/dev/null || true
fi

if [ "$(id -u)" = "0" ]; then
  exec setpriv --reuid=10001 --regid=10001 --init-groups /app/answergraph-api
fi
exec /app/answergraph-api
