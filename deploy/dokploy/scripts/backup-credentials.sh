#!/usr/bin/env bash
# Backup credentials of one environment (slice 2.11; deploy/backup/README.md).
#
#   KIZUNA_ENV=dev deploy/dokploy/scripts/backup-credentials.sh [--snapshot] [--r2]
#
#   --snapshot  issues the backup job's OpenBao AppRole secret-id
#               (kizuna-<env>-snapshot, made by openbao-configure.sh) into backup.env
#   --r2        LATER, to switch off-site on: asks (input hidden) for the
#               Cloudflare R2 account ID and the three R2 API tokens the owner
#               created (deploy/backup/README.md §5) and writes them into
#               db.env and backup.env. Off-site stays off until this is run and
#               kizuna-db and kizuna-backup are redeployed with the new values.
#   (neither: --snapshot, only if backup.env has no secret-id yet)
#
# Then mirrors the backup secrets to OpenBao KV kizuna/<env>/backup (operator
# token; the app's policy can't read it). Files stay chmod 600 in
# ~/.kizuna/secrets/<env>/. Push them to Dokploy with
# `dokploy compose save-environment` (deploy/backup/README.md §4). Never prints a value.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need python3 curl
DO_R2=0 DO_SNAP=0
for a in "$@"; do case $a in --r2) DO_R2=1;; --snapshot) DO_SNAP=1;; *) die "unknown option $a";; esac; done
DB="$SECRETS_DIR/db.env" BK="$SECRETS_DIR/backup.env"
for f in "$DB" "$BK"; do [[ -s $f ]] || die "missing $f: run generate-secrets.sh first"; done
has() { grep -q "^$1=." "$2"; }
if [[ $DO_R2 -eq 0 && $DO_SNAP -eq 0 ]]; then
  has OPENBAO_SNAPSHOT_SECRET_ID "$BK" || DO_SNAP=1
fi

# setkv FILE KEY VALUE (value from the environment variable named VALUE; replaces or appends)
setkv() { python3 - "$1" "$2" "$3" <<'PY'
import os, sys
path, key, var = sys.argv[1:4]
val = os.environ[var]
lines = [l for l in open(path).read().splitlines() if not l.startswith(key + "=")]
lines.append(f"{key}={val}")
fd = os.open(path + ".tmp", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, "w") as fh:
    fh.write("\n".join(lines) + "\n")
os.replace(path + ".tmp", path)
PY
}
ask() {  # ask VAR "prompt" [visible]
  local v
  if [[ ${3:-} == visible ]]; then read -r -p "$2: " v; else read -r -s -p "$2 (hidden): " v; echo; fi
  [[ -n $v ]] || die "nothing entered"
  export "$1=$v"
}

if [[ $DO_R2 -eq 1 ]]; then
  echo "R2 for $KIZUNA_ENV: buckets kizuna-$KIZUNA_ENV-pgbackrest and kizuna-$KIZUNA_ENV-offsite"
  ask V_ACCOUNT "R2 account ID (dashboard → R2 → Account details)" visible
  ask V_PG_ID  "token kizuna-$KIZUNA_ENV-pgbackrest: Access Key ID"
  ask V_PG_SK  "token kizuna-$KIZUNA_ENV-pgbackrest: Secret Access Key"
  ask V_OFF_ID "token kizuna-$KIZUNA_ENV-offsite: Access Key ID"
  ask V_OFF_SK "token kizuna-$KIZUNA_ENV-offsite: Secret Access Key"
  ask V_RO_ID  "token kizuna-$KIZUNA_ENV-readonly: Access Key ID"
  ask V_RO_SK  "token kizuna-$KIZUNA_ENV-readonly: Secret Access Key"
  setkv "$DB" R2_ACCOUNT_ID V_ACCOUNT
  setkv "$DB" R2_PGBACKREST_ACCESS_KEY_ID V_PG_ID
  setkv "$DB" R2_PGBACKREST_SECRET_ACCESS_KEY V_PG_SK
  setkv "$BK" R2_ACCOUNT_ID V_ACCOUNT
  setkv "$BK" R2_OFFSITE_ACCESS_KEY_ID V_OFF_ID
  setkv "$BK" R2_OFFSITE_SECRET_ACCESS_KEY V_OFF_SK
  setkv "$BK" R2_READONLY_ACCESS_KEY_ID V_RO_ID
  setkv "$BK" R2_READONLY_SECRET_ACCESS_KEY V_RO_SK
  unset V_ACCOUNT V_PG_ID V_PG_SK V_OFF_ID V_OFF_SK V_RO_ID V_RO_SK
  echo "  ok    R2 credentials written to db.env and backup.env"
fi

need_access
OPF="$SECRETS_DIR/openbao-operator.json"
[[ -s $OPF ]] || die "no operator token: run pull-dev-secrets.sh first"
python3 - "$OPF" "$EP_VAULT" "$KIZUNA_ENV" "$BK" "$DB" "$DO_SNAP" <<'PY'
import json, os, sys, urllib.request
opf, vault, env, bk, db, do_snap = sys.argv[1:7]
tok = json.load(open(opf))["token"]
def bao(method, path, body=None):
    req = urllib.request.Request(f"{vault}/v1/{path}", method=method,
        data=json.dumps(body).encode() if body is not None else None,
        headers={"X-Vault-Token": tok, "content-type": "application/json", "user-agent": "kizuna-deploy-scripts"})
    with urllib.request.urlopen(req) as r:
        raw = r.read()
        return json.loads(raw) if raw else {}
def load(p):
    return dict(l.rstrip("\n").split("=", 1) for l in open(p) if "=" in l and not l.startswith("#"))
def save(p, kv):
    fd = os.open(p + ".tmp", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w") as fh:
        fh.write("".join(f"{k}={v}\n" for k, v in kv.items()))
    os.replace(p + ".tmp", p)
if do_snap == "1":
    role = f"kizuna-{env}-snapshot"
    try:
        role_id = bao("GET", f"auth/approle/role/{role}/role-id")["data"]["role_id"]
    except Exception:
        sys.exit(f"error: AppRole {role} missing: re-run openbao-configure.sh with a temporary root token (DEV-SETUP §5)")
    sec = bao("POST", f"auth/approle/role/{role}/secret-id",
              {"metadata": json.dumps({"issued_for": f"kizuna-{env}-backup container"})})["data"]
    kv = load(bk); kv["OPENBAO_SNAPSHOT_ROLE_ID"] = role_id; kv["OPENBAO_SNAPSHOT_SECRET_ID"] = sec["secret_id"]
    save(bk, kv)
    print(f"  ok    new secret-id for AppRole {role} in backup.env")
# KV copy for operators (kizuna/<env>/backup); the app's policy can't read it.
keep = ("PGBACKREST_", "R2_", "OFFSITE_CRYPT_")
data = {k: v for k, v in {**load(db), **load(bk)}.items() if k.startswith(keep)}
bao("POST", f"kizuna/data/{env}/backup", {"data": data})
print(f"  ok    kv kizuna/{env}/backup ({len(data)} values)")
PY
echo "next: push db.env and backup.env to Dokploy and redeploy (deploy/backup/README.md \"Apply\")"
