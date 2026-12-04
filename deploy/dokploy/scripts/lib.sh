#!/usr/bin/env bash
# Shared helpers for the Kizuna dev-infra scripts.
# Rule: these scripts NEVER print secret values. Secrets only move between
# Dokploy, OpenBao and owner-only (chmod 600) files under ~/.kizuna/secrets/.
set -euo pipefail

KIZUNA_ENV="${KIZUNA_ENV:-dev}"                                  # dev | prod
SECRETS_DIR="${KIZUNA_SECRETS_DIR:-$HOME/.kizuna/secrets/$KIZUNA_ENV}"
DOKPLOY_PROJECT="${DOKPLOY_PROJECT:-kizuna}"
DOKPLOY_ENVIRONMENT="${DOKPLOY_ENVIRONMENT:-development}"
SCRIPTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEPLOY_DIR="$(cd "$SCRIPTS_DIR/.." && pwd)"

# How an operator's machine reaches the services (ADR 032, owner decision
# 2026-12-04):
#   dev  → public: every service has an HTTPS hostname (<svc>-dev.bitbound.app)
#          with its own credentials, so local development and the dev server
#          share one set of infrastructure, Postgres included. Valkey stays internal.
#   prod → internal only: no hostnames except identity (ZITADEL); each service publishes
#          one port on the server's loopback, and scripts/tunnel.sh forwards
#          the same port here.
# The loopback ports must match the *_LOCAL_PORT values in the compose files.
BASE_DOMAIN="${KIZUNA_BASE_DOMAIN:-bitbound.app}"
case "$KIZUNA_ENV" in
  dev)  ACCESS=public
        PORT_OPENBAO=18200 PORT_S3=18333 PORT_OPENSEARCH=19200 PORT_OPENOBSERVE=15080 PORT_NATS=14222 PORT_VALKEY=16379 PORT_SPICEDB=15051 PORT_POSTGRES=15432
        IDM_HOST="idm-dev.$BASE_DOMAIN" ;;
  prod) ACCESS=tunnel
        PORT_OPENBAO=28200 PORT_S3=28333 PORT_OPENSEARCH=29200 PORT_OPENOBSERVE=25080 PORT_NATS=24222 PORT_VALKEY=26379 PORT_SPICEDB=25051 PORT_POSTGRES=25432
        IDM_HOST="idm.$BASE_DOMAIN" ;;
  *)    echo "error: KIZUNA_ENV must be dev or prod" >&2; exit 1 ;;
esac
TUNNEL_PORTS="$PORT_OPENBAO $PORT_S3 $PORT_OPENSEARCH $PORT_OPENOBSERVE $PORT_NATS $PORT_VALKEY $PORT_SPICEDB $PORT_POSTGRES"
SSH_HOST="${KIZUNA_SSH_HOST:-bitbound}"          # an ~/.ssh/config alias for the Dokploy server
# Public hostnames (dev only), one per exposed service.
host_of() { echo "$1-$KIZUNA_ENV.$BASE_DOMAIN"; }   # host_of vault → vault-dev.bitbound.app
if [[ $ACCESS == public ]]; then
  EP_VAULT="https://$(host_of vault)";   EP_S3="https://$(host_of s3)"
  EP_SEARCH="https://$(host_of search)"; EP_OBSERVE="https://$(host_of observe)"
  EP_NATS="wss://$(host_of nats)";       EP_SPICEDB="$(host_of authz):443"
  DB_ADDR="$(host_of db)";               DB_PORT=443          # Postgres STARTTLS → Traefik
else
  L=127.0.0.1
  EP_VAULT="http://$L:$PORT_OPENBAO";      EP_S3="http://$L:$PORT_S3"
  EP_SEARCH="http://$L:$PORT_OPENSEARCH";  EP_OBSERVE="http://$L:$PORT_OPENOBSERVE"
  EP_NATS="nats://$L:$PORT_NATS";          EP_SPICEDB="$L:$PORT_SPICEDB"
  DB_ADDR="$L";                            DB_PORT="$PORT_POSTGRES"
fi
VAULT_ADDR_LOCAL="$EP_VAULT"   # kept for older callers

# Tunnel environments: fail early (with the fix) when the tunnel isn't up.
need_access() {
  [[ $ACCESS == tunnel ]] || return 0
  nc -z -G 2 127.0.0.1 "$PORT_OPENBAO" 2>/dev/null || nc -z -w 2 127.0.0.1 "$PORT_OPENBAO" 2>/dev/null \
    || die "the SSH tunnel isn't running: start it in another terminal with \`KIZUNA_ENV=$KIZUNA_ENV just tunnel\`"
}
need_tunnel() { need_access; }

die() { echo "error: $*" >&2; exit 1; }
need() { for c in "$@"; do command -v "$c" >/dev/null 2>&1 || die "missing command: $c"; done; }

secure_dir() { umask 077; mkdir -p "$1"; chmod 700 "$1"; }

# Read KEY from a KEY=VALUE env file without echoing anything else.
env_get() {
  python3 - "$1" "$2" <<'PY'
import sys
path, key = sys.argv[1], sys.argv[2]
for line in open(path):
    line = line.strip()
    if line and not line.startswith('#') and '=' in line:
        k, v = line.split('=', 1)
        if k == key:
            print(v); break
else:
    sys.exit(f"{key} not found in {path}")
PY
}

# Dokploy API access for reads. The Dokploy CLI 0.30.x sends read parameters
# without tRPC's {"json": …} wrapper, so its read commands fail with HTTP 400;
# these scripts call the API directly with the CLI's own login instead (or
# DOKPLOY_URL + DOKPLOY_AUTH_TOKEN if set).
_dokploy_cfg() {
  if [[ -n "${DOKPLOY_URL:-}" && -n "${DOKPLOY_AUTH_TOKEN:-}" ]]; then
    printf '%s\n%s\n' "${DOKPLOY_URL%/}" "$DOKPLOY_AUTH_TOKEN"; return
  fi
  local cfg; cfg="$(npm root -g 2>/dev/null)/@dokploy/cli/config.json"
  [[ -f "$cfg" ]] || die "Dokploy CLI not authenticated. Run: dokploy auth -u <dokploy-url> -t <api-key>"
  python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d["url"].rstrip("/")); print(d["token"])' "$cfg"
}

# dk GET  <router.procedure> [query-string]
# dk POST <router.procedure> [json-body]
dk() {
  local method=$1 proc=$2 arg=${3:-} url tok
  { read -r url; read -r tok; } < <(_dokploy_cfg)
  if [[ $method == GET ]]; then
    curl -fsS -H "x-api-key: $tok" -H 'accept: application/json' "$url/api/$proc?$arg"
  else
    curl -fsS -X POST -H "x-api-key: $tok" -H 'content-type: application/json' "$url/api/$proc" -d "$arg"
  fi
}

# Prints "<compose-name> <composeId>" for every compose service in the
# configured Dokploy project/environment.
compose_ids() {
  dk GET project.all "" | python3 -c '
import sys, json
project, env = sys.argv[1], sys.argv[2]
for p in json.loads(sys.stdin.read(), strict=False):
    if p["name"] != project: continue
    for e in p.get("environments", []):
        if e["name"] != env: continue
        for c in e.get("compose", []) or []:
            print(c["name"], c["composeId"])
' "$DOKPLOY_PROJECT" "$DOKPLOY_ENVIRONMENT"
}

compose_id() {  # compose_id kizuna-vault
  local id; id=$(compose_ids | awk -v n="$1" '$1==n{print $2}')
  [[ -n "$id" ]] || die "compose service '$1' not found in $DOKPLOY_PROJECT/$DOKPLOY_ENVIRONMENT"
  echo "$id"
}
