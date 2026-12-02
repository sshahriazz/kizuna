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

# Dokploy API access. The Dokploy CLI (0.30.x) returns HTTP 400 on every
# read command, so reads go straight to the API using the CLI's own login
# (or DOKPLOY_URL + DOKPLOY_AUTH_TOKEN if set).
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
