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
#   project the project "Kizuna" in the org "Kizuna", with the role kizuna_admin
#           (server admins); roles are asserted in tokens. No authorization is
#           required to sign in (open sign-up, ADR 027).
#
#   desktop the app "Kizuna desktop": a native OIDC public client (PKCE, no
#           secret) with loopback redirects on any port (RFC 8252 §7.3), the
#           authorization-code and refresh-token grants, and the user's profile
#           and roles in the ID token, which the desktop hands to kizuna.
#           Its client ID is public: it goes in config/kizuna.<env>*.toml.
#
#   server  the service user "kizuna-server": read-only in the org (ORG_OWNER_VIEWER),
#           for kizuna's own lookups (docs/03 §5.2). Its JSON key (JWT profile,
#           valid one year) goes straight to OpenBao at kizuna/<env>/app/identity
#           (ZITADEL_SERVICE_KEY) with the operator token; never to disk. A new key
#           is made only when OpenBao has none for the current user, then the
#           user's older keys are deleted.
#
# Usage: KIZUNA_ENV=dev deploy/dokploy/scripts/zitadel-configure.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need python3
PAT="$SECRETS_DIR/zitadel-admin.pat"
[[ -s $PAT ]] || die "$PAT missing: run zitadel-bootstrap.sh token (or restore it from the password manager)"
OPERATOR="$SECRETS_DIR/openbao-operator.json"
[[ -s $OPERATOR ]] || die "$OPERATOR missing: run pull-dev-secrets.sh (see docs/DEV-SETUP.md)"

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

python3 - "https://$IDM_HOST" "$PAT" "$EP_VAULT" "$OPERATOR" "$KIZUNA_ENV" <<'PY'
import base64, datetime, json, sys, urllib.error, urllib.request
base, pat_file, vault, operator_file, env = sys.argv[1:6]
token = open(pat_file).read().strip()
bao_token = json.load(open(operator_file))["token"]
ORG, PROJECT, DESKTOP, SERVER = "Kizuna", "Kizuna", "Kizuna desktop", "kizuna-server"
KV = f"{vault}/v1/kizuna/data/{env}/app/identity"

def http(method, url, headers, body=None, ok404=False):
    req = urllib.request.Request(url, method=method, headers={"User-Agent": "kizuna-ops", **headers},
        data=None if body is None else json.dumps(body).encode())
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            raw = r.read()
            return json.loads(raw) if raw else {}
    except urllib.error.HTTPError as e:
        if ok404 and e.code == 404:
            return None
        msg = e.read().decode(errors="replace")[:300]
        if e.code == 400 and "COMMAND-1m88i" in msg:  # an update that changes nothing
            return {}
        sys.exit(f"{method} {url}: HTTP {e.code}: {msg}")

def z(service, method, body):  # ZITADEL v2 (Connect, JSON)
    return http("POST", f"{base}/zitadel.{service}/{method}",
                {"Authorization": "Bearer " + token, "Content-Type": "application/json",
                 "Connect-Protocol-Version": "1"}, body)

def bao(method, body=None):
    return http(method, KV, {"X-Vault-Token": bao_token, "Content-Type": "application/json"}, body, ok404=True)

# The org every self-registered person lands in.
orgs = z("org.v2.OrganizationService", "ListOrganizations",
         {"queries": [{"nameQuery": {"name": ORG, "method": "TEXT_QUERY_METHOD_EQUALS"}}]})
org = next(o["id"] for o in orgs.get("result", []) if o["name"] == ORG)

# Project and its roles.
projects = z("project.v2.ProjectService", "ListProjects",
             {"filters": [{"projectNameFilter": {"projectName": PROJECT}}]}).get("projects", [])
project = next((p for p in projects if p["name"] == PROJECT and p.get("organizationId") == org), None)
settings = {"projectRoleAssertion": True, "authorizationRequired": False, "projectAccessRequired": False}
if project:
    pid = project["projectId"]
    z("project.v2.ProjectService", "UpdateProject", {"projectId": pid, **settings})
    print(f"project: {PROJECT} up to date ({pid})")
else:
    pid = z("project.v2.ProjectService", "CreateProject", {"organizationId": org, "name": PROJECT, **settings})["projectId"]
    print(f"project: created {PROJECT} ({pid})")
roles = {r["key"] for r in z("project.v2.ProjectService", "ListProjectRoles", {"projectId": pid}).get("projectRoles", [])}
for key, name in [("kizuna_admin", "Server admin")]:
    if key not in roles:
        z("project.v2.ProjectService", "AddProjectRole", {"projectId": pid, "roleKey": key, "displayName": name})
        print(f"project: added role {key}")

# The desktop app: a native public client.
oidc = {
    "applicationType": "OIDC_APP_TYPE_NATIVE",
    "authMethodType": "OIDC_AUTH_METHOD_TYPE_NONE",
    "responseTypes": ["OIDC_RESPONSE_TYPE_CODE"],
    "grantTypes": ["OIDC_GRANT_TYPE_AUTHORIZATION_CODE", "OIDC_GRANT_TYPE_REFRESH_TOKEN"],
    # Loopback without a port: ZITADEL accepts any port for native apps.
    "redirectUris": ["http://127.0.0.1/callback", "http://[::1]/callback"],
    "postLogoutRedirectUris": ["http://127.0.0.1/signed-out", "http://[::1]/signed-out"],
    "accessTokenType": "OIDC_TOKEN_TYPE_BEARER",
    "idTokenRoleAssertion": True,
    "idTokenUserinfoAssertion": True,
    "devMode": False,
}
apps = z("application.v2.ApplicationService", "ListApplications",
         {"filters": [{"projectIdFilter": {"projectId": pid}}]}).get("applications", [])
app = next((a for a in apps if a["name"] == DESKTOP), None)
if app:
    z("application.v2.ApplicationService", "UpdateApplication",
      {"projectId": pid, "applicationId": app["applicationId"], "oidcConfiguration": oidc})
    client_id = app["oidcConfiguration"]["clientId"]
    print(f"desktop: {DESKTOP} up to date")
else:
    made = z("application.v2.ApplicationService", "CreateApplication",
             {"projectId": pid, "name": DESKTOP, "oidcConfiguration": oidc})
    client_id = made["oidcConfiguration"]["clientId"]
    print(f"desktop: created {DESKTOP}")
print(f"desktop: client ID {client_id} (public; goes in config/kizuna.{env}*.toml)")

# kizuna's service user, read-only.
users = z("user.v2.UserService", "ListUsers",
          {"queries": [{"userNameQuery": {"userName": SERVER, "method": "TEXT_QUERY_METHOD_EQUALS"}}]}).get("result", [])
user = next((u for u in users if u.get("username") == SERVER), None)
if user:
    uid = user["userId"]
    print(f"server: service user {SERVER} exists ({uid})")
else:
    uid = z("user.v2.UserService", "CreateUser",
            {"organizationId": org, "username": SERVER,
             "machine": {"name": "Kizuna server", "description": "kizuna's own lookups (read-only)"}})["id"]
    print(f"server: created service user {SERVER} ({uid})")
admins = z("internal_permission.v2.InternalPermissionService", "ListAdministrators",
           {"filters": [{"inUserIdsFilter": {"ids": [uid]}}]}).get("administrators", [])
if not any("ORG_OWNER_VIEWER" in a.get("roles", []) for a in admins):
    z("internal_permission.v2.InternalPermissionService", "CreateAdministrator",
      {"userId": uid, "resource": {"organizationId": org}, "roles": ["ORG_OWNER_VIEWER"]})
    print("server: granted ORG_OWNER_VIEWER (read-only)")

stored = (bao("GET") or {}).get("data", {}).get("data", {})
if stored.get("ZITADEL_SERVICE_USER_ID") == uid and stored.get("ZITADEL_SERVICE_KEY"):
    print("server: key already in OpenBao")
else:
    expires = (datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(days=365)).strftime("%Y-%m-%dT%H:%M:%SZ")
    key = z("user.v2.UserService", "AddKey", {"userId": uid, "expirationDate": expires})
    stored.update({"ZITADEL_SERVICE_KEY": key["keyContent"], "ZITADEL_SERVICE_USER_ID": uid,
                   "ZITADEL_SERVICE_KEY_ID": key["keyId"]})
    bao("POST", {"data": stored})
    print(f"server: new key (expires {expires[:10]}) stored in OpenBao kizuna/{env}/app/identity")
    old = [k["id"] for k in z("user.v2.UserService", "ListKeys",
                              {"filters": [{"userIdFilter": {"id": uid}}]}).get("result", [])
           if k["id"] != key["keyId"]]
    for kid in old:
        z("user.v2.UserService", "RemoveKey", {"userId": uid, "keyId": kid})
    if old:
        print(f"server: removed {len(old)} older key(s)")
PY
