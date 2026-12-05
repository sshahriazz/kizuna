#!/usr/bin/env bash
# Restore the local dev secrets on a NEW DEVICE (or refresh them).
#
# Needs: Dokploy CLI authenticated (`dokploy auth ...`) and the OpenBao
# operator token from your password manager (asked for once, input hidden).
#
# Produces (all chmod 600) in ~/.kizuna/secrets/<env>/:
#   vault.env, storage.env, infra.env, identity.env, authz.env, db.env, mail.env,
#   backup.env (once kizuna-backup exists, slice 2.11) ← pulled from the Dokploy compose environments
#   openbao-operator.json               ← the operator token you paste (renewed on every run)
#   openbao-approle.json                ← a NEW AppRole secret-id issued for this device
#
# Usage: deploy/dokploy/scripts/pull-dev-secrets.sh [--force]
#   --force   overwrite existing env files with Dokploy's current values
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need curl python3 npm hostname nc
FORCE=0; [[ "${1:-}" == "--force" ]] && FORCE=1
secure_dir "$SECRETS_DIR"
echo "secrets dir: $SECRETS_DIR"

# 1. env files from Dokploy (the compose environment is the source of truth)
SERVICES="vault storage infra identity authz db"
[[ $KIZUNA_ENV == dev ]] && SERVICES="$SERVICES mail"   # Mailpit is dev only
SERVICES="$SERVICES backup"                              # backup job (slice 2.11), if deployed
for svc in $SERVICES; do
  f="$SECRETS_DIR/$svc.env"
  if [[ -s "$f" && $FORCE -eq 0 ]]; then echo "  keep  $svc.env (exists; use --force to refresh)"; continue; fi
  if [[ $svc == backup ]] && ! compose_ids | awk '{print $1}' | grep -qx kizuna-backup; then
    echo "  skip  backup.env (no kizuna-backup compose yet)"; continue
  fi
  id=$(compose_id "kizuna-$svc")
  dk GET compose.one "composeId=$id" | python3 -c '
import sys, json, os
c = json.loads(sys.stdin.read(), strict=False)
env = (c.get("env") or "").strip()
if not env: sys.exit("empty environment in Dokploy for " + sys.argv[2])
fd = os.open(sys.argv[1], os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, "w") as fh: fh.write(env + "\n")
n = sum(1 for l in env.splitlines() if "=" in l)   # (Python 3.9: no nested quotes in f-strings)
print(f"  pull  {sys.argv[2]}.env ({n} vars)")
' "$f" "$svc"
done

# dev: public HTTPS; prod: through the SSH tunnel (lib.sh).
need_access
VAULT_ADDR="$EP_VAULT"

# 2. operator token (from the password manager, once per device)
OPF="$SECRETS_DIR/openbao-operator.json"
if [[ ! -s "$OPF" ]]; then
  read -r -s -p "OpenBao operator token (password manager → 'Kizuna OpenBao operator token'): " T; echo
  [[ -n "$T" ]] || die "no token entered"
  python3 -c 'import json,os,sys; fd=os.open(sys.argv[1],os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600); os.write(fd,json.dumps({"token":sys.argv[2],"addr":sys.argv[3]}).encode())' "$OPF" "$T" "$VAULT_ADDR"
  unset T
fi
OPTOK=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["token"])' "$OPF")
code=$(curl -s -o /dev/null -w '%{http_code}' -X POST -H "X-Vault-Token: $OPTOK" "$VAULT_ADDR/v1/auth/token/renew-self")
[[ "$code" == 200 ]] || die "operator token rejected by OpenBao (HTTP $code). Remove $OPF and paste a valid token."
echo "  ok    operator token valid and renewed (30-day period restarts now)"

# 3. a fresh AppRole secret-id for THIS device (revocable individually)
APF="$SECRETS_DIR/openbao-approle.json"
python3 - "$APF" "$VAULT_ADDR" "$OPTOK" "$(hostname -s)" "$KIZUNA_ENV" <<'PY'
import json, os, sys, urllib.request
path, addr, tok, host, env = sys.argv[1:6]
def call(method, p, body=None):
    req = urllib.request.Request(f"{addr}/v1/{p}", method=method,
        data=json.dumps(body).encode() if body is not None else None,
        headers={"X-Vault-Token": tok, "content-type": "application/json"})
    return json.load(urllib.request.urlopen(req))
role_id = call("GET", f"auth/approle/role/kizuna-{env}-app/role-id")["data"]["role_id"]
sec = call("POST", f"auth/approle/role/kizuna-{env}-app/secret-id",
           {"metadata": json.dumps({"issued_for": host})})["data"]
fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, "w") as fh:
    json.dump({"role_id": role_id, "secret_id": sec["secret_id"],
               "secret_id_accessor": sec["secret_id_accessor"], "addr": addr}, fh)
print(f"  ok    new AppRole secret-id issued for host '{host}' -> openbao-approle.json")
PY

echo "done. Next: deploy/dokploy/scripts/verify.sh"
