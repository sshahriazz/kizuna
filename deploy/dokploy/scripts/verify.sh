#!/usr/bin/env bash
# End-to-end check of the Kizuna dev infrastructure from this machine.
# Read-only except for a tiny S3 probe object that is deleted again.
# Prints status codes only, never secrets.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need curl python3 openssl
V="$SECRETS_DIR/vault.env"; S="$SECRETS_DIR/storage.env"; I="$SECRETS_DIR/infra.env"
for f in "$V" "$S" "$I"; do [[ -s "$f" ]] || die "missing $f, run pull-dev-secrets.sh first"; done

VAULT="https://$(env_get "$V" VAULT_HOST)"; S3="https://$(env_get "$S" S3_HOST)"
SEARCH="https://$(env_get "$I" SEARCH_HOST)"; OBS="https://$(env_get "$I" OBSERVE_HOST)"; NATS="https://$(env_get "$I" NATS_HOST)"
FAIL=0
check() { local name=$1 got=$2 want=$3; if [[ "$got" == "$want" ]]; then printf '  ok    %-34s %s\n' "$name" "$got"; else printf '  FAIL  %-34s got %s, want %s\n' "$name" "$got" "$want"; FAIL=1; fi; }
code() { curl -s -o /dev/null -w '%{http_code}' --max-time 15 "$@" || true; }

echo "TLS (Let's Encrypt, verified):"
for u in "$VAULT" "$S3" "$SEARCH" "$OBS" "$NATS"; do
  h=${u#https://}
  iss=$(echo | openssl s_client -connect "$h:443" -servername "$h" 2>/dev/null | openssl x509 -noout -issuer 2>/dev/null | grep -o "Let's Encrypt" || echo none)
  check "$h certificate" "$iss" "Let's Encrypt"
done

echo "Services:"
check "openbao unsealed" "$(curl -s --max-time 15 "$VAULT/v1/sys/health" | python3 -c 'import sys,json;d=json.load(sys.stdin);print("yes" if d["initialized"] and not d["sealed"] else "no")')" yes
check "openobserve /healthz" "$(code "$OBS/healthz")" 200
check "opensearch rejects anonymous" "$(code "$SEARCH/")" 401
OSPW=$(env_get "$I" OPENSEARCH_ADMIN_PASSWORD)
check "opensearch cluster status" "$(curl -s --max-time 15 -u "admin:$OSPW" "$SEARCH/_cluster/health" | python3 -c 'import sys,json;print(json.load(sys.stdin).get("status"))' 2>/dev/null || echo down)" green
check "nats websocket upgrade" "$(code --http1.1 -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' --max-time 5 "$NATS/")" 101
check "s3 rejects anonymous" "$(code "$S3/kizuna-$KIZUNA_ENV-files/x")" 403

echo "S3 scoping:"
s3() { local who=$1 m=$2 p=$3 data=${4:-}; local -a extra=(); [[ -n "$data" ]] && extra=(--data-binary "$data")
  curl -s -o /dev/null -w '%{http_code}' --max-time 15 --aws-sigv4 "aws:amz:us-east-1:s3" \
    --user "$(env_get "$S" "S3_${who}_ACCESS_KEY"):$(env_get "$S" "S3_${who}_SECRET_KEY")" \
    -X "$m" ${extra[@]+"${extra[@]}"} -H "x-amz-content-sha256: UNSIGNED-PAYLOAD" "$S3/$p" || true; }
B="kizuna-$KIZUNA_ENV"
check "app can write own bucket"        "$(s3 APP PUT "$B-files/.verify" ok)" 200
check "app cannot write backups"        "$(s3 APP PUT "$B-backups/.verify" no)" 403
check "backup cannot read files"        "$(s3 BACKUP GET "$B-files/.verify")" 403
s3 APP DELETE "$B-files/.verify" >/dev/null

if [[ -s "$SECRETS_DIR/openbao-approle.json" ]]; then
  echo "OpenBao app identity:"
  check "approle login + transit roundtrip" "$(python3 - "$SECRETS_DIR/openbao-approle.json" "$VAULT" <<'PY'
import json, sys, urllib.request, base64
c = json.load(open(sys.argv[1])); a = sys.argv[2]
def call(p, body, tok=None):
    h = {"content-type": "application/json"}
    if tok: h["X-Vault-Token"] = tok
    r = urllib.request.Request(f"{a}/v1/{p}", data=json.dumps(body).encode(), headers=h, method="POST")
    raw = urllib.request.urlopen(r).read()
    return json.loads(raw) if raw else {}          # e.g. revoke-self answers 204 No Content
try:
    t = call("auth/approle/login", {"role_id": c["role_id"], "secret_id": c["secret_id"]})["auth"]["client_token"]
    ct = call("transit/encrypt/kizuna-dev-kek", {"plaintext": base64.b64encode(b"verify").decode()}, t)["data"]["ciphertext"]
    pt = base64.b64decode(call("transit/decrypt/kizuna-dev-kek", {"ciphertext": ct}, t)["data"]["plaintext"])
    call("auth/token/revoke-self", {}, t)
    print("ok" if pt == b"verify" else "mismatch")
except Exception as e:
    print("error")
PY
)" ok
fi

[[ $FAIL -eq 0 ]] && echo "ALL CHECKS PASSED" || { echo "SOME CHECKS FAILED"; exit 1; }
