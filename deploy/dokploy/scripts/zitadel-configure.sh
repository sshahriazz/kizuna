#!/usr/bin/env bash
# Configure ZITADEL for one Kizuna environment through its API, as code.
# Idempotent: run it after every change here, or after a rebuild (after
# `zitadel-bootstrap.sh token`). Uses the automation token
# ~/.kizuna/secrets/<env>/zitadel-admin.pat; never prints a secret.
#
#   email   the SMTP provider ZITADEL sends sign-up verification, password reset
#           and passkey links through, then activated:
#             dev  → Mailpit (kizuna-mail) at mail:1025 on the private network,
#                    which catches everything and delivers nothing
#             prod → the real relay (to be chosen; until then this step fails)
#
# Usage: KIZUNA_ENV=dev deploy/dokploy/scripts/zitadel-configure.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need python3
PAT="$SECRETS_DIR/zitadel-admin.pat"
[[ -s $PAT ]] || die "$PAT missing: run zitadel-bootstrap.sh token (or restore it from the password manager)"

case "$KIZUNA_ENV" in
  dev)  SMTP_HOST="mail:1025" SMTP_TLS=false SENDER="no-reply@$BASE_DOMAIN" SENDER_NAME="Kizuna (dev)" ;;
  *)    die "no SMTP relay chosen for $KIZUNA_ENV yet (ADR 027): add it here" ;;
esac

python3 - "https://$IDM_HOST" "$PAT" "$SMTP_HOST" "$SMTP_TLS" "$SENDER" "$SENDER_NAME" <<'PY'
import json, sys, urllib.error, urllib.request
base, pat_file, host, tls, sender, sender_name = sys.argv[1:7]
token = open(pat_file).read().strip()
MARK = "kizuna: managed by zitadel-configure.sh"

def call(method, path, body=None):
    req = urllib.request.Request(base + path, method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={"Authorization": "Bearer " + token, "Content-Type": "application/json",
                 "Accept": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            raw = r.read()
            return json.loads(raw) if raw else {}
    except urllib.error.HTTPError as e:
        msg = e.read().decode(errors="replace")[:300]
        sys.exit(f"{method} {path}: HTTP {e.code}: {msg}")

smtp = {"senderAddress": sender, "senderName": sender_name, "tls": tls == "true",
        "host": host, "description": MARK, "none": {}}
providers = call("POST", "/admin/v1/email/_search", {}).get("result", [])
ours = [p for p in providers if p.get("description") == MARK]
if ours:
    pid = ours[0]["id"]
    call("PUT", f"/admin/v1/email/smtp/{pid}", smtp)
    print(f"email: updated SMTP provider ({host})")
else:
    pid = call("POST", "/admin/v1/email/smtp", smtp)["id"]
    print(f"email: added SMTP provider ({host})")
state = next((p.get("state") for p in call("POST", "/admin/v1/email/_search", {}).get("result", [])
              if p.get("id") == pid), None)
if state != "EMAIL_PROVIDER_ACTIVE":
    call("POST", f"/admin/v1/email/{pid}/_activate", {})
    print("email: activated")
else:
    print("email: already active")
PY
