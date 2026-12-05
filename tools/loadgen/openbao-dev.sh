#!/usr/bin/env bash
# Sets up a DEV-MODE OpenBao for the load test (slice 6.1; `just loadgen`, the
# CI `loadgen` job): the Transit engine with the key kizuna-loadgen-kek, a
# policy that may only encrypt and decrypt with it, and an AppRole holding
# that policy. Prints the AppRole's credentials as
#   OPENBAO_ROLE_ID=…
#   OPENBAO_SECRET_ID=…
# for the server's environment (kizuna reads them at startup, config/
# kizuna.loadgen.toml). Idempotent.
#
# Only ever for a throwaway `bao server -dev` on this machine: it needs that
# server's root token (BAO_TOKEN), which dev mode makes up at start.
#
# Usage: BAO_ADDR=http://127.0.0.1:8210 BAO_TOKEN=<dev root token> tools/loadgen/openbao-dev.sh
set -euo pipefail

ADDR=${BAO_ADDR:-http://127.0.0.1:8210}
TOKEN=${BAO_TOKEN:?set BAO_TOKEN to the dev server root token}
KEY=kizuna-loadgen-kek
ROLE=kizuna-loadgen-app

case "$ADDR" in
  http://127.0.0.1:*|http://localhost:*) ;;
  *) echo "openbao-dev.sh: $ADDR isn't a local dev server; refusing" >&2; exit 1 ;;
esac

# Wait for the dev server (it may still be starting).
for _ in $(seq 1 100); do
  curl -sf -o /dev/null "$ADDR/v1/sys/health" && break
  sleep 0.2
done

call() { # method path [json body] → body on stdout; fails on HTTP errors
  curl -sf -X "$1" -H "X-Vault-Token: $TOKEN" -H 'content-type: application/json' \
    ${3:+-d "$3"} "$ADDR/v1/$2"
}
field() { python3 -c 'import json,sys; print(json.load(sys.stdin)["data"][sys.argv[1]])' "$1"; }

call GET sys/mounts | grep -q '"transit/"' || call POST sys/mounts/transit '{"type":"transit"}' >/dev/null
call POST "transit/keys/$KEY" '{"type":"aes256-gcm96","exportable":false}' >/dev/null
POLICY=$(python3 -c 'import json,sys; print(json.dumps({"policy": sys.argv[1]}))' \
  "path \"transit/encrypt/$KEY\" { capabilities = [\"update\"] }
path \"transit/decrypt/$KEY\" { capabilities = [\"update\"] }")
call PUT "sys/policies/acl/$ROLE" "$POLICY" >/dev/null
call GET sys/auth | grep -q '"approle/"' || call POST sys/auth/approle '{"type":"approle"}' >/dev/null
call POST "auth/approle/role/$ROLE" \
  "{\"token_policies\":[\"$ROLE\"],\"token_ttl\":\"1h\",\"token_max_ttl\":\"4h\",\"token_type\":\"service\"}" >/dev/null
echo "OPENBAO_ROLE_ID=$(call GET "auth/approle/role/$ROLE/role-id" | field role_id)"
echo "OPENBAO_SECRET_ID=$(call POST "auth/approle/role/$ROLE/secret-id" | field secret_id)"
