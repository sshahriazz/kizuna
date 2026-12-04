#!/usr/bin/env bash
# Gives the kizuna server container (compose kizuna-server) its own OpenBao
# AppRole secret-id and puts it in that compose's Dokploy environment.
#
#   KIZUNA_ENV=dev deploy/dokploy/scripts/server-credentials.sh
#
# Saves KIZUNA_ENV, OPENBAO_ROLE_ID and OPENBAO_SECRET_ID as the compose's
# environment and keeps a copy in $SECRETS_DIR/server.env (chmod 600).
# Running it again rotates: a new secret-id, then every earlier one issued
# for the container is destroyed (found by its metadata). Redeploy the compose afterwards. Prints no
# secret values; they never appear on a command line.
source "$(dirname "$0")/lib.sh"
need python3 curl
need_access

OPF="$SECRETS_DIR/openbao-operator.json"
[[ -s "$OPF" ]] || die "no operator token: run deploy/dokploy/scripts/pull-dev-secrets.sh first"
ENVF="$SECRETS_DIR/server.env"
COMPOSE_ID=$(compose_id kizuna-server)

python3 - "$OPF" "$ENVF" "$KIZUNA_ENV" "$EP_VAULT" "$COMPOSE_ID" "$(npm root -g)/@dokploy/cli/config.json" <<'PY'
import json, os, sys, urllib.request
opf, envf, env, vault, compose_id, dk_cfg = sys.argv[1:7]
tok = json.load(open(opf))["token"]
UA = {"user-agent": "kizuna-deploy-scripts"}
TAG = f"kizuna-{env}-server container"
role = f"kizuna-{env}-app"

def bao(method, path, body=None):
    req = urllib.request.Request(f"{vault}/v1/{path}", method=method,
        data=json.dumps(body).encode() if body is not None else None,
        headers={"X-Vault-Token": tok, "content-type": "application/json", **UA})
    with urllib.request.urlopen(req) as r:
        raw = r.read()
        return json.loads(raw) if raw else {}

def destroy(accessor):
    bao("POST", f"auth/approle/role/{role}/secret-id-accessor/destroy", {"secret_id_accessor": accessor})

role_id = bao("GET", f"auth/approle/role/{role}/role-id")["data"]["role_id"]
sec = bao("POST", f"auth/approle/role/{role}/secret-id",
          {"metadata": json.dumps({"issued_for": TAG})})["data"]
body = (f"KIZUNA_ENV={env}\n"
        f"OPENBAO_ROLE_ID={role_id}\n"
        f"OPENBAO_SECRET_ID={sec['secret_id']}\n")
print("  ok    new AppRole secret-id for the server container")

# Dokploy: the compose's environment (an .env file next to the compose).
if os.environ.get("DOKPLOY_URL") and os.environ.get("DOKPLOY_AUTH_TOKEN"):
    url, key = os.environ["DOKPLOY_URL"].rstrip("/"), os.environ["DOKPLOY_AUTH_TOKEN"]
else:
    cfg = json.load(open(dk_cfg)); url, key = cfg["url"].rstrip("/"), cfg["token"]
try:
    req = urllib.request.Request(f"{url}/api/compose.saveEnvironment", method="POST",
        data=json.dumps({"composeId": compose_id, "env": body, "createEnvFile": True}).encode(),
        headers={"x-api-key": key, "content-type": "application/json", **UA})
    urllib.request.urlopen(req).read()
except Exception as e:
    destroy(sec["secret_id_accessor"])
    sys.exit(f"error: saving to Dokploy failed ({e}); the new secret-id is destroyed")
print("  ok    saved as the kizuna-server compose environment")

fd = os.open(envf, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, "w") as fh:
    fh.write(body)
print(f"  ok    kept in {os.path.basename(envf)}")

# Every other secret-id issued for this container goes (earlier ones, failed runs).
try:
    accessors = bao("LIST", f"auth/approle/role/{role}/secret-id")["data"]["keys"]
except urllib.error.HTTPError as e:
    print(f"  note  can't list secret-ids (HTTP {e.code}): earlier ones for the container stay valid;"
          " rerun openbao-configure.sh (operator policy: list), then this script")
    accessors = []
gone = 0
for a in accessors:
    if a == sec["secret_id_accessor"]:
        continue
    meta = bao("POST", f"auth/approle/role/{role}/secret-id-accessor/lookup",
               {"secret_id_accessor": a})["data"].get("metadata") or {}
    if meta.get("issued_for") == TAG:
        destroy(a); gone += 1
print(f"  ok    {gone} earlier secret-id(s) for the server container destroyed")
PY
echo "done. Redeploy: dokploy compose deploy --composeId $COMPOSE_ID"
