#!/usr/bin/env bash
# The load test on this machine (slice 6.1): `just loadgen`, `just loadgen-two-clients`.
#
# Starts its own throwaway services on ports of their own
# (config/kizuna.loadgen.toml), all on loopback and stopped at the end:
#   - SpiceDB, in memory (`spicedb serve`; brew install authzed/tap/spicedb);
#   - OpenBao in dev mode with Transit and an AppRole (`bao`, tools/loadgen/
#     openbao-dev.sh), unless OPENBAO_ROLE_ID and OPENBAO_SECRET_ID are set
#     already for an OpenBao listening on 127.0.0.1:8210;
#   - the server, a release build (`kizuna serve`, logs in target/loadgen/).
# Recreates the database LOADGEN_DATABASE_URL (default
# postgres://localhost:5432/kizuna_loadgen; it must be on this machine),
# migrates it, seeds it and runs loadgen. The report: target/loadgen/report.json.
#
# Usage: tools/loadgen/local.sh [connections] [rate] [duration]   (TWO_CLIENTS=1 for the human check)
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

connections=${1:-5000}
rate=${2:-200}
duration=${3:-60}
db=${LOADGEN_DATABASE_URL:-postgres://localhost:5432/kizuna_loadgen}
out=target/loadgen
server=http://127.0.0.1:7450
mkdir -p "$out"

need() { command -v "$1" >/dev/null || { echo "loadgen: needs \`$1\` on PATH ($2)" >&2; exit 2; }; }
need spicedb "brew install authzed/tap/spicedb"
need curl "curl"
need python3 "python3"
if [[ -z ${OPENBAO_ROLE_ID:-} || -z ${OPENBAO_SECRET_ID:-} ]]; then
  need bao "OpenBao: brew install openbao, or set OPENBAO_ROLE_ID/OPENBAO_SECRET_ID for an OpenBao on 127.0.0.1:8210"
fi
# Every connection is a file descriptor, on both sides (macOS: 10240 at most).
ulimit -n 10240 2>/dev/null || ulimit -n "$(ulimit -Hn)"

cargo build -q --release -p kizuna-server -p kizuna-loadgen

pids=()
trap 'kill "${pids[@]}" 2>/dev/null; wait 2>/dev/null' EXIT
random() { python3 -c 'import secrets; print(secrets.token_hex(16))'; }

# Local, made-up credentials: none of them exists anywhere else.
export LOADGEN_SPICEDB_KEY; LOADGEN_SPICEDB_KEY=$(random)
export LOADGEN_UNUSED=unused
spicedb serve --grpc-preshared-key "$LOADGEN_SPICEDB_KEY" --datastore-engine memory \
  --grpc-addr 127.0.0.1:50061 --metrics-enabled=false --telemetry-endpoint= \
  >"$out/spicedb.log" 2>&1 &
pids+=($!)

if [[ -z ${OPENBAO_ROLE_ID:-} || -z ${OPENBAO_SECRET_ID:-} ]]; then
  root=$(random)
  bao server -dev -dev-root-token-id="$root" -dev-listen-address=127.0.0.1:8210 >"$out/openbao.log" 2>&1 &
  pids+=($!)
  creds=$(BAO_ADDR=http://127.0.0.1:8210 BAO_TOKEN="$root" tools/loadgen/openbao-dev.sh)
  export OPENBAO_ROLE_ID OPENBAO_SECRET_ID
  OPENBAO_ROLE_ID=$(sed -n 's/^OPENBAO_ROLE_ID=//p' <<<"$creds")
  OPENBAO_SECRET_ID=$(sed -n 's/^OPENBAO_SECRET_ID=//p' <<<"$creds")
fi

export KIZUNA_CONFIG=config/kizuna.loadgen.toml
export KIZUNA__POSTGRES__URL="$db"
# Postgres.app trusts your own user; it owns the database loadgen makes.
export KIZUNA__POSTGRES__MIGRATOR_USER="${LOADGEN_DB_USER:-$(whoami)}"

./target/release/loadgen prepare-db --database-url "$db"
./target/release/kizuna migrate >"$out/migrate.log" 2>&1 || { cat "$out/migrate.log"; exit 2; }
./target/release/kizuna serve >"$out/serve.log" 2>&1 &
pids+=($!)
for _ in $(seq 1 100); do curl -sf -o /dev/null "$server/livez" && break; sleep 0.1; done
curl -sf -o /dev/null "$server/livez" || { echo "loadgen: the server didn't start (see $out/serve.log)" >&2; exit 2; }

if [[ -n ${TWO_CLIENTS:-} ]]; then
  ./target/release/loadgen seed --database-url "$db" --people 2 --workspace-size 2
  ./target/release/loadgen two-clients --server "$server" --rate "$rate" --duration "$duration" \
    --json "$out/report.json"
else
  ./target/release/loadgen seed --database-url "$db" --people "$connections" --workspace-size 50
  ./target/release/loadgen run --server "$server" --connections "$connections" --rate "$rate" \
    --duration "$duration" --json "$out/report.json"
fi
