#!/usr/bin/env bash
# End-to-end check of one Kizuna environment's infrastructure from this machine.
#   1. exposure: no raw service port answers on the server's public address
#      (only SSH and HTTP(S); not even the Dokploy panel's 3000); in prod, no
#      service hostname exists either
#   2. TLS: every public hostname has a verified Let's Encrypt certificate
#      (dev: all services but Valkey; prod: identity only)
#   3. services and credentials, at the environment's endpoints (scripts/lib.sh:
#      dev → public HTTPS; prod → the SSH tunnel, start it first: `just tunnel`)
# Read-only except for a tiny S3 probe object that is deleted again.
# Prints status codes only, never secrets.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
PGAPP=/Applications/Postgres.app/Contents/Versions/latest/bin
[[ -x $PGAPP/psql ]] && PATH="$PGAPP:$PATH"   # Postgres.app's psql (docs/DEV-SETUP.md §2)
need curl python3 openssl dig psql
for f in vault storage infra identity authz db; do [[ -s "$SECRETS_DIR/$f.env" ]] || die "missing $SECRETS_DIR/$f.env, run pull-dev-secrets.sh first"; done
S="$SECRETS_DIR/storage.env"; I="$SECRETS_DIR/infra.env"; A="$SECRETS_DIR/authz.env"
IDM="$IDM_HOST"
FAIL=0
check() { local name=$1 got=$2 want=$3; if [[ "$got" == "$want" ]]; then printf '  ok    %-40s %s\n' "$name" "$got"; else printf '  FAIL  %-40s got %s, want %s\n' "$name" "$got" "$want"; FAIL=1; fi; }
code() { curl -s -o /dev/null -w '%{http_code}' --max-time 15 "$@" || true; }
# Python, not nc: macOS nc ignores its timeout on filtered (dropped) ports.
open_port() { python3 -c 'import socket,sys
try: socket.create_connection((sys.argv[1], int(sys.argv[2])), timeout=4).close(); print("open")
except OSError: print("closed")' "$1" "$2"; }

IP=$(dig +short "$IDM" A | tail -1)
[[ -n "$IP" ]] || die "$IDM does not resolve"
echo "Exposure of $IP (from the internet):"
# SSH is rate-limited on the server, so an expected-open port gets a second try.
for p in 22 443; do check "port $p" "$(r=$(open_port "$IP" "$p"); [[ $r == open ]] || { sleep 3; r=$(open_port "$IP" "$p"); }; echo "$r")" open; done
for p in 3000 8200 8333 9200 5080 4222 8222 6379 50051 5432 8443 1025 8025 8080 \
         $PORT_OPENBAO $PORT_S3 $PORT_OPENSEARCH $PORT_OPENOBSERVE $PORT_NATS $PORT_VALKEY $PORT_SPICEDB $PORT_POSTGRES; do
  check "port $p" "$(open_port "$IP" "$p")" closed
done
PUBLIC_HOSTS=("$IDM")
if [[ $ACCESS == public ]]; then
  for h in vault s3 search observe nats authz; do PUBLIC_HOSTS+=("$(host_of $h)"); done
else
  for h in vault s3 search observe nats authz db; do
    check "$(host_of $h) has no DNS record" "$(dig +short "$(host_of $h)" A | head -1 | grep -q . && echo present || echo none)" none
  done
fi

echo "TLS (Let's Encrypt, verified):"
for h in "${PUBLIC_HOSTS[@]}"; do
  iss=$(echo | openssl s_client -connect "$h:443" -servername "$h" 2>/dev/null | openssl x509 -noout -issuer 2>/dev/null | grep -o "Let's Encrypt" || echo none)
  check "$h certificate" "$iss" "Let's Encrypt"
done

echo "Identity (ZITADEL):"
check "$IDM /debug/healthz" "$(code "https://$IDM/debug/healthz")" 200
check "http → https redirect" "$(code "http://$IDM/debug/healthz" | grep -E -q '^30[178]$' && echo yes || echo no)" yes
check "OIDC discovery (issuer, PKCE S256)" "$(curl -s --max-time 15 "https://$IDM/.well-known/openid-configuration" | python3 -c '
import sys, json
d = json.load(sys.stdin); want = "https://" + sys.argv[1]
print("yes" if d.get("issuer") == want and "S256" in d.get("code_challenge_methods_supported", []) else "no")' "$IDM" 2>/dev/null || echo down)" yes
check "login UI /ui/v2/login" "$(code -L "https://$IDM/ui/v2/login/healthy")" 200
check "sign-up open" "$(code "https://$IDM/ui/v2/login/register")" 200
check "user API rejects anonymous" "$(code -X POST -H 'content-type: application/json' -d '{}' "https://$IDM/v2/users")" 401

if [[ $KIZUNA_ENV == dev ]]; then
  echo "Dev mail (Mailpit):"
  [[ -s "$SECRETS_DIR/mail.env" ]] || die "missing $SECRETS_DIR/mail.env, run pull-dev-secrets.sh first"
  MAIL="$(env_get "$SECRETS_DIR/mail.env" MAIL_HOST)"
  check "$MAIL certificate" "$(echo | openssl s_client -connect "$MAIL:443" -servername "$MAIL" 2>/dev/null | openssl x509 -noout -issuer 2>/dev/null | grep -o "Let's Encrypt" || echo none)" "Let's Encrypt"
  check "mailpit UI rejects anonymous" "$(code "https://$MAIL/api/v1/info")" 401
  check "mailpit API with its password" "$(code -K <(printf 'user = "%s:%s"\n' "$(env_get "$SECRETS_DIR/mail.env" MAILPIT_UI_USER)" "$(env_get "$SECRETS_DIR/mail.env" MAILPIT_UI_PASSWORD)") "https://$MAIL/api/v1/info")" 200
  if [[ -s "$SECRETS_DIR/zitadel-admin.pat" ]]; then
    check "ZITADEL sends mail through Mailpit" "$(python3 - "https://$IDM" "$SECRETS_DIR/zitadel-admin.pat" <<'PY2'
import json, sys, urllib.request
tok = open(sys.argv[2]).read().strip()
r = urllib.request.Request(sys.argv[1] + "/admin/v1/email/_search", method="POST", data=b"{}",
    headers={"Authorization": "Bearer " + tok, "Content-Type": "application/json"})
try:
    res = json.load(urllib.request.urlopen(r, timeout=15)).get("result", [])
    act = [p for p in res if p.get("state") == "EMAIL_PROVIDER_ACTIVE"]
    print("yes" if act and act[0].get("smtp", {}).get("host") == "mail:1025" else "no")
except Exception:
    print("down")
PY2
)" yes
  fi
fi

# nats_says USER PASSWORD COMMANDS: after logging in as USER and sending
# COMMANDS (NATS protocol), "refused" if NATS answered with a permissions
# violation, "allowed" if not, "login refused" if it rejected the user.
# Raw TCP through the tunnel (prod), its WebSocket listener in public dev.
nats_says() {
  python3 - "$ACCESS" "$(host_of nats)" "${PORT_NATS:-0}" "$1" "$2" "$3" <<'PY'
import base64, json, os, socket, ssl, sys
access, host, port, user, password, commands = sys.argv[1:7]
if access == "public":
    raw = socket.create_connection((host, 443), timeout=8)
    s = ssl.create_default_context().wrap_socket(raw, server_hostname=host)
    key = base64.b64encode(os.urandom(16)).decode()
    s.sendall(("GET / HTTP/1.1\r\nHost: " + host + "\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
               "Sec-WebSocket-Key: " + key + "\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
    head = b""
    while b"\r\n\r\n" not in head:
        head += s.recv(1)
    if b" 101 " not in head.split(b"\r\n")[0]:
        sys.exit("no websocket upgrade")
    def exact(n):
        out = b""
        while len(out) < n:
            chunk = s.recv(n - len(out))
            if not chunk:
                raise EOFError
            out += chunk
        return out
    def send(data):
        mask, n = os.urandom(4), len(data)
        size = bytes([0x80 | n]) if n < 126 else bytes([0x80 | 126]) + n.to_bytes(2, "big")
        s.sendall(bytes([0x82]) + size + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))
    def recv():
        h = exact(2)
        n = h[1] & 0x7F
        if n == 126:
            n = int.from_bytes(exact(2), "big")
        elif n == 127:
            n = int.from_bytes(exact(8), "big")
        return exact(n)
else:
    s = socket.create_connection(("127.0.0.1", int(port)), timeout=8)
    send, recv = s.sendall, lambda: s.recv(4096)
s.settimeout(4)
heard = recv()                                   # INFO
login = json.dumps({"user": user, "pass": password, "verbose": False, "pedantic": False})
send(("CONNECT " + login + "\r\n" + commands.replace("\\r\\n", "\r\n") + "PING\r\n").encode())
try:
    while b"PONG" not in heard and b"Authorization Violation" not in heard:
        heard += recv()
except (socket.timeout, EOFError, OSError):
    pass
if b"Authorization Violation" in heard:
    print("login refused")
elif b"Permissions Violation" in heard:
    print("refused")
else:
    print("allowed")
PY
}

echo "Services ($ACCESS):"
need_access
check "openbao unsealed" "$(curl -s --max-time 15 "$EP_VAULT/v1/sys/health" | python3 -c 'import sys,json;d=json.load(sys.stdin);print("yes" if d["initialized"] and not d["sealed"] else "no")' 2>/dev/null || echo down)" yes
check "openobserve /healthz" "$(code "$EP_OBSERVE/healthz")" 200
check "opensearch rejects anonymous" "$(code "$EP_SEARCH/")" 401
OSPW=$(env_get "$I" OPENSEARCH_ADMIN_PASSWORD)
check "opensearch cluster status" "$(curl -s --max-time 15 -u "admin:$OSPW" "$EP_SEARCH/_cluster/health" | python3 -c 'import sys,json;print(json.load(sys.stdin).get("status"))' 2>/dev/null || echo down)" green
if [[ $ACCESS == tunnel ]]; then
check "nats rejects no credentials" "$(python3 - 127.0.0.1 "$PORT_NATS" <<'PY'
import socket, sys
s = socket.create_connection((sys.argv[1], int(sys.argv[2])), timeout=5)
s.recv(4096)                                   # INFO
s.sendall(b'CONNECT {"verbose":false,"pedantic":false}\r\nPING\r\n')
print("rejected" if b"Authorization Violation" in s.recv(4096) else "accepted")
PY
)" rejected
check "nats accepts kizuna user" "$(python3 - 127.0.0.1 "$PORT_NATS" "$(env_get "$I" NATS_PASSWORD)" <<'PY'
import json, socket, sys
s = socket.create_connection((sys.argv[1], int(sys.argv[2])), timeout=5)
s.recv(4096)
s.sendall(b"CONNECT " + json.dumps({"user": "kizuna", "pass": sys.argv[3], "verbose": False}).encode() + b"\r\nPING\r\n")
print("ok" if b"PONG" in s.recv(4096) else "rejected")
PY
)" ok
check "valkey requires a password" "$(python3 - 127.0.0.1 "$PORT_VALKEY" <<'PY'
import socket, sys
s = socket.create_connection((sys.argv[1], int(sys.argv[2])), timeout=5)
s.sendall(b"PING\r\n")
print("yes" if s.recv(256).startswith(b"-NOAUTH") else "no")
PY
)" yes
else
check "nats websocket upgrade" "$(code --http1.1 -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' --max-time 5 "https://$(host_of nats)/")" 101
fi
# One user per role (ADR 032): each is refused what it doesn't own.
NPW=$(env_get "$I" NATS_PASSWORD); NOPS=$(env_get "$I" NATS_OPS_PASSWORD)
check "nats: kizuna may publish its own subjects" "$(nats_says kizuna "$NPW" 'PUB kizuna.verify 2\r\nok\r\n')" allowed
check "nats: kizuna refused the system account" "$(nats_says kizuna "$NPW" 'SUB $SYS.> 1\r\n')" refused
check "nats: ops refused publishing events" "$(nats_says ops "$NOPS" 'PUB kizuna.verify 2\r\nno\r\n')" refused
check "nats: wrong password refused" "$(nats_says kizuna not-the-password '')" "login refused"
if [[ $ACCESS == public ]]; then SPICE="https://$EP_SPICEDB"; H2=(--http2); else SPICE="http://$EP_SPICEDB"; H2=(--http2-prior-knowledge); fi
# gRPC status of an empty ReadSchema call. The 5-byte empty frame is piped in:
# bash strings can't hold NUL bytes. Wrong key → 7 (PermissionDenied) or 16.
spicedb_status() { printf '\0\0\0\0\0' | curl -s -o /dev/null -D - "${H2[@]}" --max-time 10 \
  -H 'content-type: application/grpc' -H 'te: trailers' -H "authorization: Bearer $1" \
  --data-binary @- "$SPICE/authzed.api.v1.SchemaService/ReadSchema" 2>/dev/null \
  | tr -d '\r' | grep -i -m1 '^grpc-status:' | awk '{print ($2==7||$2==16)?"rejected":"ok"}' || true; }
check "spicedb rejects a wrong key"        "$(spicedb_status wrong)" rejected
check "spicedb accepts the preshared key"  "$(spicedb_status "$(env_get "$A" SPICEDB_PRESHARED_KEY)")" ok
# Postgres: TLS verified against the system CAs (dev: Let's Encrypt via Traefik's
# STARTTLS; the tunnel is plain TCP over SSH). The password goes in via the environment.
if [[ $ACCESS == public ]]; then PGSSL="sslmode=verify-full sslrootcert=system"; else PGSSL="sslmode=disable"; fi
pg() { PGPASSWORD="$2" PGCONNECT_TIMEOUT=10 psql -X -A -t -v ON_ERROR_STOP=1 \
  "host=$DB_ADDR port=$DB_PORT dbname=${4:-kizuna_$KIZUNA_ENV} user=$1 $PGSSL" -c "$3" 2>&1 || true; }
D="$SECRETS_DIR/db.env"
check "postgres: kizuna_app logs in (TLS)" "$(pg kizuna_app "$(env_get "$D" KIZUNA_DB_APP_PASSWORD)" 'select current_user' | head -1)" kizuna_app
check "postgres: version 18" "$(pg kizuna_app "$(env_get "$D" KIZUNA_DB_APP_PASSWORD)" "select current_setting('server_version_num')::int / 10000" | head -1)" 18
check "postgres: migrator owns the database" "$(pg kizuna_migrator "$(env_get "$D" KIZUNA_DB_MIGRATOR_PASSWORD)" "select pg_get_userbyid(datdba) from pg_database where datname = current_database()" | head -1)" kizuna_migrator
check "postgres: superuser refused over the network" "$(pg postgres "$(env_get "$D" POSTGRES_SUPERUSER_PASSWORD)" 'select 1' | grep -q 'pg_hba.conf rejects' && echo refused || echo allowed)" refused
check "postgres: wrong password refused" "$(pg kizuna_app wrong 'select 1' | grep -q 'password authentication failed' && echo refused || echo allowed)" refused
ZPW=$(env_get "$SECRETS_DIR/identity.env" ZITADEL_DB_PASSWORD)
check "postgres: zitadel owns its database" "$(pg zitadel "$ZPW" "select pg_get_userbyid(datdba) from pg_database where datname = current_database()" zitadel | head -1)" zitadel
check "postgres: zitadel can't open kizuna's" "$(pg zitadel "$ZPW" 'select 1' | grep -q 'CONNECT privilege' && echo refused || echo allowed)" refused
check "postgres: kizuna_app can't open zitadel's" "$(pg kizuna_app "$(env_get "$D" KIZUNA_DB_APP_PASSWORD)" 'select 1' zitadel | grep -q 'CONNECT privilege' && echo refused || echo allowed)" refused
check "s3 rejects anonymous" "$(code "$EP_S3/kizuna-$KIZUNA_ENV-files/x")" 403

echo "S3 scoping:"
s3() { local who=$1 m=$2 p=$3 data=${4:-}; local -a extra=(); [[ -n "$data" ]] && extra=(--data-binary "$data")
  curl -s -o /dev/null -w '%{http_code}' --max-time 15 --aws-sigv4 "aws:amz:us-east-1:s3" \
    --user "$(env_get "$S" "S3_${who}_ACCESS_KEY"):$(env_get "$S" "S3_${who}_SECRET_KEY")" \
    -X "$m" ${extra[@]+"${extra[@]}"} -H "x-amz-content-sha256: UNSIGNED-PAYLOAD" "$EP_S3/$p" || true; }
B="kizuna-$KIZUNA_ENV"
check "app can write own bucket"        "$(s3 APP PUT "$B-files/.verify" ok)" 200
check "app cannot write backups"        "$(s3 APP PUT "$B-backups/.verify" no)" 403
check "backup cannot read files"        "$(s3 BACKUP GET "$B-files/.verify")" 403
s3 APP DELETE "$B-files/.verify" >/dev/null
if grep -q '^S3_READER_ACCESS_KEY=' "$S"; then   # the read-only identity of the backup job and the drill (slice 2.11)
  check "reader can list the ledger"      "$(s3 READER GET "$B-ledger?list-type=2&max-keys=1")" 200
  check "reader cannot write files"       "$(s3 READER PUT "$B-files/.verify" no)" 403
fi

if [[ -s "$SECRETS_DIR/openbao-approle.json" ]]; then
  echo "OpenBao app identity:"
  check "approle login + transit roundtrip" "$(python3 - "$SECRETS_DIR/openbao-approle.json" "$EP_VAULT" "$KIZUNA_ENV" <<'PY'
import json, sys, urllib.request, base64
c = json.load(open(sys.argv[1])); a = sys.argv[2]; env = sys.argv[3]
def call(p, body, tok=None):
    h = {"content-type": "application/json"}
    if tok: h["X-Vault-Token"] = tok
    r = urllib.request.Request(f"{a}/v1/{p}", data=json.dumps(body).encode(), headers=h, method="POST")
    raw = urllib.request.urlopen(r).read()
    return json.loads(raw) if raw else {}          # e.g. revoke-self answers 204 No Content
try:
    t = call("auth/approle/login", {"role_id": c["role_id"], "secret_id": c["secret_id"]})["auth"]["client_token"]
    ct = call(f"transit/encrypt/kizuna-{env}-kek", {"plaintext": base64.b64encode(b"verify").decode()}, t)["data"]["ciphertext"]
    pt = base64.b64decode(call(f"transit/decrypt/kizuna-{env}-kek", {"ciphertext": ct}, t)["data"]["plaintext"])
    call("auth/token/revoke-self", {}, t)
    print("ok" if pt == b"verify" else "mismatch")
except Exception:
    print("error")
PY
)" ok
fi

[[ $FAIL -eq 0 ]] && echo "ALL CHECKS PASSED" || { echo "SOME CHECKS FAILED"; exit 1; }
