#!/usr/bin/env bash
# Gives the kizuna server container (compose kizuna-server) its own OpenBao
# AppRole secret-id and puts it in that compose's Dokploy environment.
#
#   KIZUNA_ENV=dev deploy/dokploy/scripts/server-credentials.sh
#
# Writes $SECRETS_DIR/server.env (chmod 600: KIZUNA_ENV, OPENBAO_ROLE_ID,
# OPENBAO_SECRET_ID, and the secret-id's accessor) and saves it as the
# compose's environment. Running it again rotates: a new secret-id, then the
# previous one is destroyed. Redeploy the compose afterwards. Prints no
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

def bao(method, path, body=None):
    req = urllib.request.Request(f"{vault}/v1/{path}", method=method,
        data=json.dumps(body).encode() if body is not None else None,
        headers={"X-Vault-Token": tok, "content-type": "application/json"})
    with urllib.request.urlopen(req) as r:
        raw = r.read()
        return json.loads(raw) if raw else {}

old = {}
if os.path.exists(envf):
    old = dict(l.strip().split("=", 1) for l in open(envf) if "=" in l and not l.startswith("#"))

role = f"kizuna-{env}-app"
role_id = bao("GET", f"auth/approle/role/{role}/role-id")["data"]["role_id"]
sec = bao("POST", f"auth/approle/role/{role}/secret-id",
          {"metadata": json.dumps({"issued_for": f"kizuna-{env}-server container"})})["data"]
body = (f"KIZUNA_ENV={env}\n"
        f"OPENBAO_ROLE_ID={role_id}\n"
        f"OPENBAO_SECRET_ID={sec['secret_id']}\n"
        f"OPENBAO_SECRET_ID_ACCESSOR={sec['secret_id_accessor']}\n")
fd = os.open(envf, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, "w") as fh:
    fh.write(body)
print(f"  ok    new AppRole secret-id for the server container -> {os.path.basename(envf)}")

# Dokploy: the compose's environment (an .env file next to the compose).
if os.environ.get("DOKPLOY_URL") and os.environ.get("DOKPLOY_AUTH_TOKEN"):
    url, key = os.environ["DOKPLOY_URL"].rstrip("/"), os.environ["DOKPLOY_AUTH_TOKEN"]
else:
    cfg = json.load(open(dk_cfg)); url, key = cfg["url"].rstrip("/"), cfg["token"]
req = urllib.request.Request(f"{url}/api/compose.saveEnvironment", method="POST",
    data=json.dumps({"composeId": compose_id, "env": body, "createEnvFile": True}).encode(),
    headers={"x-api-key": key, "content-type": "application/json"})
urllib.request.urlopen(req).read()
print("  ok    saved as the kizuna-server compose environment")

accessor = old.get("OPENBAO_SECRET_ID_ACCESSOR")
if accessor and accessor != sec["secret_id_accessor"]:
    bao("POST", f"auth/approle/role/{role}/secret-id-accessor/destroy", {"secret_id_accessor": accessor})
    print("  ok    the previous secret-id is destroyed")
PY
echo "done. Redeploy: dokploy compose deploy --composeId $COMPOSE_ID"
