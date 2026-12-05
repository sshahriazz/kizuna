#!/usr/bin/env bash
# Configure a freshly initialised OpenBao for one Kizuna environment (full rebuild only).
# Idempotent. Needs a ROOT token, normally the one in openbao-init.json right after
# `sys/init`. Revoke it afterwards (see docs/DEV-SETUP.md §4).
#
# Creates: transit/ + key kizuna-<env>-kek (non-exportable), kv-v2 at kizuna/,
#          policies kizuna-<env>-app / kizuna-<env>-operator / kizuna-<env>-snapshot,
#          AppRoles kizuna-<env>-app and kizuna-<env>-snapshot (the backup job's
#          raft snapshots, slice 2.11; its secret-id: scripts/backup-credentials.sh),
#          a 30-day periodic operator token, and stores storage/infra/authz/db credentials in KV.
# The declarative audit device comes from the compose config (OpenBao 2.7 forbids API-enabled audit).
#
# Usage: KIZUNA_ENV=dev deploy/dokploy/scripts/openbao-configure.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need curl python3 nc
need_access
E=$KIZUNA_ENV
A="$EP_VAULT"   # dev: public HTTPS; prod: through scripts/tunnel.sh
TOK=${BAO_TOKEN:-$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["root_token"])' "$SECRETS_DIR/openbao-init.json" 2>/dev/null || true)}
[[ -n "$TOK" ]] || die "no root token: set BAO_TOKEN or keep root_token in $SECRETS_DIR/openbao-init.json"
OUT="$SECRETS_DIR/.bao.out"; trap 'rm -f "$OUT"' EXIT

bao() { curl -s -o "$OUT" -w '%{http_code}' -X "$1" -H "X-Vault-Token: $TOK" -H 'content-type: application/json' ${3:+-d "$3"} "$A/v1/$2"; }
ok() { case "$1" in 2*) echo "  ok   $2";; *) echo "  FAIL $2 (HTTP $1): $(head -c 200 "$OUT")"; exit 1;; esac; }
policy_json() { python3 -c 'import json,sys;print(json.dumps({"policy":sys.stdin.read()}))'; }

bao GET sys/audit >/dev/null; grep -q '"to-stdout/"' "$OUT" && echo "  ok   audit device to-stdout (declarative)" || die "audit device missing, check kizuna-vault.compose.yml"

bao GET sys/mounts >/dev/null; MOUNTS=$(cat "$OUT")
grep -q '"transit/"' <<<"$MOUNTS" || ok "$(bao POST sys/mounts/transit '{"type":"transit"}')" "mount transit/"
grep -q '"kizuna/"'  <<<"$MOUNTS" || ok "$(bao POST sys/mounts/kizuna '{"type":"kv","options":{"version":"2"},"description":"Kizuna secrets + wrapped data keys"}')" "mount kizuna/ (kv-v2)"
ok "$(bao POST "transit/keys/kizuna-$E-kek" '{"type":"aes256-gcm96","exportable":false,"allow_plaintext_backup":false}')" "transit key kizuna-$E-kek"

ok "$(bao PUT "sys/policies/acl/kizuna-$E-app" "$(policy_json <<EOF
path "transit/encrypt/kizuna-$E-kek" { capabilities = ["update"] }
path "transit/decrypt/kizuna-$E-kek" { capabilities = ["update"] }
path "transit/rewrap/kizuna-$E-kek"  { capabilities = ["update"] }
path "kizuna/data/$E/keys/*"         { capabilities = ["create","read","update"] }
path "kizuna/destroy/$E/keys/*"      { capabilities = ["update"] }
path "kizuna/metadata/$E/keys/*"     { capabilities = ["read","list","delete"] }
path "kizuna/data/$E/app/*"          { capabilities = ["read"] }
path "sys/health"                    { capabilities = ["read","sudo"] }
EOF
)")" "policy kizuna-$E-app"

ok "$(bao PUT "sys/policies/acl/kizuna-$E-operator" "$(policy_json <<EOF
path "kizuna/*"                           { capabilities = ["create","read","update","delete","list"] }
path "transit/keys/kizuna-$E-*"           { capabilities = ["read","list","update"] }
path "auth/approle/role/kizuna-$E-*"      { capabilities = ["read","update","list"] }   # list: find the old secret-ids of a container
path "sys/policies/acl/kizuna-$E-*"       { capabilities = ["read","list"] }
path "sys/audit"                          { capabilities = ["read","sudo"] }
path "sys/health"                         { capabilities = ["read","sudo"] }
path "auth/token/lookup-self"             { capabilities = ["read"] }
path "auth/token/renew-self"              { capabilities = ["update"] }
# A temporary root token still needs 2 of the 3 recovery keys (DEV-SETUP.md §5);
# OpenBao 2.7 serves that only to an authenticated caller.
path "sys/generate-root-token/*"          { capabilities = ["create","read","update","delete"] }
path "sys/decode-token"                   { capabilities = ["update"] }
EOF
)")" "policy kizuna-$E-operator"

# The off-site copy job (compose kizuna-backup, slice 2.11): raft snapshots only.
ok "$(bao PUT "sys/policies/acl/kizuna-$E-snapshot" "$(policy_json <<EOF
path "sys/storage/raft/snapshot" { capabilities = ["read"] }
EOF
)")" "policy kizuna-$E-snapshot"

bao GET sys/auth >/dev/null; grep -q '"approle/"' "$OUT" || ok "$(bao POST sys/auth/approle '{"type":"approle"}')" "auth approle/"
# JSON bodies are built first: macOS's bash 3.2 mangles \" inside "$( … )".
ROLE_BODY=$(printf '{"token_policies":["kizuna-%s-app"],"token_ttl":"1h","token_max_ttl":"4h","secret_id_ttl":"0","token_type":"service"}' "$E")
ok "$(bao POST "auth/approle/role/kizuna-$E-app" "$ROLE_BODY")" "approle role kizuna-$E-app"
SNAP_BODY=$(printf '{"token_policies":["kizuna-%s-snapshot"],"token_ttl":"10m","token_max_ttl":"30m","secret_id_ttl":"0","token_type":"service"}' "$E")
ok "$(bao POST "auth/approle/role/kizuna-$E-snapshot" "$SNAP_BODY")" "approle role kizuna-$E-snapshot"

if [[ ! -s "$SECRETS_DIR/openbao-operator.json" ]]; then
  OP_BODY=$(printf '{"policies":["kizuna-%s-operator"],"period":"720h","display_name":"kizuna-%s-operator","no_parent":true}' "$E" "$E")
  ok "$(bao POST auth/token/create "$OP_BODY")" "operator token (30-day periodic)"
  python3 -c 'import json,os,sys; t=json.load(open(sys.argv[1]))["auth"]["client_token"]; fd=os.open(sys.argv[2],os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600); os.write(fd,json.dumps({"token":t,"addr":sys.argv[3]}).encode())' "$OUT" "$SECRETS_DIR/openbao-operator.json" "$A"
  echo "  → copy the operator token into your password manager now (see docs/DEV-SETUP.md)"
fi

for f in storage infra authz; do
  BODY=$(python3 -c 'import json,sys; print(json.dumps({"data":dict(l.strip().split("=",1) for l in open(sys.argv[1]) if "=" in l and not l.startswith("#"))}))' "$SECRETS_DIR/$f.env")
  ok "$(bao POST "kizuna/data/$E/app/$f" "$BODY")" "kv kizuna/$E/app/$f"
done
# The database: the two kizuna roles only; the superuser password stays in Dokploy.
if [[ -s "$SECRETS_DIR/db.env" ]]; then
  BODY=$(python3 -c 'import json,sys; print(json.dumps({"data":{k:v for k,v in (l.strip().split("=",1) for l in open(sys.argv[1]) if "=" in l and not l.startswith("#")) if k.startswith("KIZUNA_DB_")}}))' "$SECRETS_DIR/db.env")
  ok "$(bao POST "kizuna/data/$E/app/db" "$BODY")" "kv kizuna/$E/app/db"
fi
