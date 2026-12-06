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
#   admins  who holds kizuna_admin (may create workspaces while [directory]
#           workspace_creation = "admins"; slice 4.1): the user IDs or login
#           names in ~/.kizuna/secrets/<env>/server-admins, one per line (#
#           comments). That file is not in the repo: it names people. The role
#           is granted, never revoked, here; anyone else holding it is reported.
#
#   desktop the app "Kizuna desktop": a native OIDC public client (PKCE, no
#           secret) with loopback redirects on any port (RFC 8252 §7.3), the
#           authorization-code grant only (no refresh tokens: the app keeps no
#           identity-server tokens, slice 3.3), and the user's profile and
#           roles in the ID token, which the desktop hands to kizuna.
#           Its client ID is public: it goes in config/kizuna.<env>*.toml.
#
#   brand   the instance's look (sign-in, sign-up and its emails): Kizuna's colours
#           (light and dark, following the system), no watermark, no org suffix
#           on login names, and the app icon of this environment's channel
#           (deploy/desktop/icons/<env>/linux-256.png) as logo and icon; then the
#           preview is activated. People never see the identity server's name.
#           The images are uploaded once (KIZUNA_REBRAND=1 uploads them again).
#
#   policy  sign-in and sign-up rules (slice 3.2; owner decisions 2026-12-05):
#           open sign-up with a passkey or a password, ZITADEL's default password
#           rules (8+ characters with upper, lower, a number and a symbol), and NO
#           account lockout: with open sign-up a lockout (permanent until an admin
#           unlocks) would let anyone lock out a known account, so guessing is
#           limited per IP at the edge instead (kizuna-identity.compose.yml).
#           Email verification is enforced by the login UI (EMAIL_VERIFICATION).
#
#   server  the service user "kizuna-server": read-only in the org (ORG_OWNER_VIEWER),
#           for kizuna's own lookups (docs/03 §5.2), and read-only on the instance
#           (IAM_OWNER_VIEWER) for its event API (security activity, slice 3.5). Its JSON key (JWT profile,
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
                 "Accept": "application/json", "User-Agent": "kizuna-ops"})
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

ICON="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../desktop/icons/$KIZUNA_ENV" && pwd)/linux-256.png"
[[ -s $ICON ]] || die "$ICON missing"
python3 - "https://$IDM_HOST" "$PAT" "$ICON" "${KIZUNA_REBRAND:-}" <<'PY'
import json, sys, urllib.error, urllib.request, uuid
base, pat_file, icon_file, rebrand = sys.argv[1:5]
token = open(pat_file).read().strip()
AUTH = {"Authorization": "Bearer " + token, "User-Agent": "kizuna-ops"}

def call(method, path, body=None, data=None, content_type="application/json"):
    if body is not None:
        data = json.dumps(body).encode()
    req = urllib.request.Request(base + path, method=method, data=data,
        headers={**AUTH, "Content-Type": content_type, "Accept": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            raw = r.read()
            return json.loads(raw) if raw else {}
    except urllib.error.HTTPError as e:
        msg = e.read().decode(errors="replace")[:300]
        if e.code == 400 and ("COMMAND-1m88i" in msg or "INSTANCE-28fHe" in msg):
            return {}  # an update that changes nothing
        sys.exit(f"{method} {path}: HTTP {e.code}: {msg}")

# Kizuna's design tokens (client/ui-kit/src/tokens.rs): accent-solid, danger-solid,
# bg-app and text-primary, light and dark.
brand = {
    "primaryColor": "#5b5ee3", "warnColor": "#ca3235",
    "backgroundColor": "#ffffff", "fontColor": "#212327",
    "primaryColorDark": "#5b5ee3", "warnColorDark": "#ca3235",
    "backgroundColorDark": "#15171d", "fontColorDark": "#eceef4",
    "hideLoginNameSuffix": True, "disableWatermark": True, "themeMode": "THEME_MODE_AUTO",
}
call("PUT", "/admin/v1/policies/label", brand)
print("brand: colours, no watermark, no login-name suffix")

def upload(path):
    boundary = uuid.uuid4().hex
    png = open(icon_file, "rb").read()
    body = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"kizuna.png\"\r\n"
            f"Content-Type: image/png\r\n\r\n").encode() + png + f"\r\n--{boundary}--\r\n".encode()
    call("POST", "/assets/v1" + path, data=body, content_type=f"multipart/form-data; boundary={boundary}")

preview = call("GET", "/admin/v1/policies/label/_preview").get("policy", {})
if rebrand or not preview.get("logoUrl"):
    for path in ["/instance/policy/label/logo", "/instance/policy/label/logo/dark",
                 "/instance/policy/label/icon", "/instance/policy/label/icon/dark"]:
        upload(path)
    print("brand: logo and icon uploaded")
    preview = call("GET", "/admin/v1/policies/label/_preview").get("policy", {})
else:
    print("brand: logo and icon already there")

active = call("GET", "/admin/v1/policies/label").get("policy", {})
same = lambda p: {k: v for k, v in p.items() if k not in ("details", "isDefault")}
if same(preview) != same(active):
    call("POST", "/admin/v1/policies/label/_activate", {})
    print("brand: activated")
else:
    print("brand: already active")
PY

python3 - "https://$IDM_HOST" "$PAT" <<'PY'
import json, sys, urllib.error, urllib.request
base, pat_file = sys.argv[1:3]
token = open(pat_file).read().strip()
# "… has not been changed": the policy already says this.
UNCHANGED = ("COMMAND-1m88i", "INSTANCE-28fHe", "has not been changed")

def call(method, path, body=None):
    req = urllib.request.Request(base + path, method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={"Authorization": "Bearer " + token, "Content-Type": "application/json",
                 "Accept": "application/json", "User-Agent": "kizuna-ops"})
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            raw = r.read()
            return json.loads(raw) if raw else {}
    except urllib.error.HTTPError as e:
        msg = e.read().decode(errors="replace")[:300]
        if e.code == 400 and any(u in msg for u in UNCHANGED):
            return {}
        sys.exit(f"{method} {path}: HTTP {e.code}: {msg}")

def assert_policy(name, get_path, put_path, wanted):
    current = call("GET", get_path).get("policy", {})
    # The API leaves zero and false out of its JSON.
    if all(str(current.get(k, type(v)())).lower() == str(v).lower() for k, v in wanted.items()):
        print(f"policy: {name} already set")
        return
    call("PUT", put_path, wanted)
    print(f"policy: {name} set")

assert_policy("sign-in (open sign-up, passkey or password)", "/admin/v1/policies/login", "/admin/v1/policies/login", {
    # The rest of the policy as it is (the update replaces it whole).
    **{k: v for k, v in call("GET", "/admin/v1/policies/login").get("policy", {}).items()
       if k not in ("details", "isDefault", "multiFactors", "secondFactors", "idps")},
    "allowRegister": True, "allowUsernamePassword": True,
    "passwordlessType": "PASSWORDLESS_TYPE_ALLOWED",
})
assert_policy("password rules (8+, upper, lower, number, symbol)", "/admin/v1/policies/password/complexity",
              "/admin/v1/policies/password/complexity",
              {"minLength": 8, "hasUppercase": True, "hasLowercase": True, "hasNumber": True, "hasSymbol": True})
assert_policy("no account lockout (edge rate limits instead)", "/admin/v1/policies/lockout",
              "/admin/v1/policies/password/lockout",
              {"maxPasswordAttempts": 0, "maxOtpAttempts": 0})
PY

python3 - "https://$IDM_HOST" "$PAT" "$EP_VAULT" "$OPERATOR" "$KIZUNA_ENV" "$SECRETS_DIR/server-admins" <<'PY'
import base64, datetime, json, os, sys, urllib.error, urllib.request
base, pat_file, vault, operator_file, env, admins_file = sys.argv[1:7]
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

# Server admins: the people in admins_file (kept beside the secrets, never in
# the repo: it names people) hold kizuna_admin. Added, never taken away here:
# anyone else holding it is reported, and removed by hand in the console.
ADMIN = "kizuna_admin"
def user_id(line):
    if line.isdigit():
        return line
    found = z("user.v2.UserService", "ListUsers",
              {"queries": [{"loginNameQuery": {"loginName": line, "method": "TEXT_QUERY_METHOD_EQUALS"}}]}).get("result", [])
    return found[0]["userId"] if found else None
wanted = []
if os.path.exists(admins_file):
    for raw in open(admins_file):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        uid_ = user_id(line)
        if uid_ is None:
            sys.exit(f"admins: line {line!r} of {admins_file} is no user here")
        wanted.append(uid_)
else:
    print(f"admins: no {admins_file}: nobody added (one user ID or login name per line)")
holding = z("authorization.v2.AuthorizationService", "ListAuthorizations",
            {"filters": [{"projectId": {"id": pid}}]}).get("authorizations", [])
by_user = {a["user"]["id"]: a for a in holding}
for who in wanted:
    have = by_user.get(who)
    keys = [r["key"] for r in (have or {}).get("roles", [])]
    if have and ADMIN in keys:
        print(f"admins: {who} is a server admin")
    elif have:
        z("authorization.v2.AuthorizationService", "UpdateAuthorization",
          {"id": have["id"], "roleKeys": sorted({*keys, ADMIN})})
        print(f"admins: made {who} a server admin")
    else:
        z("authorization.v2.AuthorizationService", "CreateAuthorization",
          {"userId": who, "projectId": pid, "organizationId": org, "roleKeys": [ADMIN]})
        print(f"admins: made {who} a server admin")
for who, a in by_user.items():
    if who not in wanted and any(r["key"] == ADMIN for r in a.get("roles", [])):
        print(f"admins: WARNING {who} holds {ADMIN} but isn't in {admins_file}")

# The desktop app: a native public client.
oidc = {
    "applicationType": "OIDC_APP_TYPE_NATIVE",
    "authMethodType": "OIDC_AUTH_METHOD_TYPE_NONE",
    "responseTypes": ["OIDC_RESPONSE_TYPE_CODE"],
    "grantTypes": ["OIDC_GRANT_TYPE_AUTHORIZATION_CODE"],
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
# Reading ZITADEL's event API for security activity (slice 3.5) needs the
# instance's read-only role.
if not any("IAM_OWNER_VIEWER" in a.get("roles", []) for a in admins):
    z("internal_permission.v2.InternalPermissionService", "CreateAdministrator",
      {"userId": uid, "resource": {"instance": True}, "roles": ["IAM_OWNER_VIEWER"]})
    print("server: granted IAM_OWNER_VIEWER (read-only, for the event API)")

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
