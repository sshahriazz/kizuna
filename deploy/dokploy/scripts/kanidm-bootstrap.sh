#!/usr/bin/env bash
# First-time Kanidm setup for one Kizuna environment (full rebuild only).
# Resets the passwords of Kanidm's two built-in admin accounts on the server
# and stores them in ~/.kizuna/secrets/<env>/kanidm-admin.json (chmod 600).
# Never prints a password.
#   admin      → Kanidm's own configuration (domain, OAuth2 clients)
#   idm_admin  → people and groups (and kizuna's onboarding service account)
#
# Needs SSH to the Dokploy server (alias in KIZUNA_SSH_HOST, default "bitbound")
# with sudo for `docker exec`. Running it again rotates both passwords.
#
# Usage: KIZUNA_ENV=dev deploy/dokploy/scripts/kanidm-bootstrap.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need ssh python3
secure_dir "$SECRETS_DIR"
OUT="$SECRETS_DIR/kanidm-admin.json"
TMP="$(mktemp "$SECRETS_DIR/.kanidm.XXXXXX")"; trap 'rm -f "$TMP"' EXIT

for acct in admin idm_admin; do
  # The container belongs to the Dokploy compose "kizuna-identity" of this environment.
  ssh -o BatchMode=yes "$SSH_HOST" "sudo docker exec \$(sudo docker ps -q \
      --filter label=com.docker.compose.service=kanidm \
      --filter name=kizuna-$KIZUNA_ENV-identity | head -1) kanidmd recover-account $acct 2>/dev/null" \
    | python3 -c '
import re, sys
m = re.search(r"new_password: \"([^\"]+)\"", sys.stdin.read())
if not m: sys.exit("recover-account printed no password")
print(sys.argv[1] + "\t" + m.group(1))' "$acct" >> "$TMP"
  echo "  ok    $acct password reset"
done

python3 - "$TMP" "$OUT" "https://$IDM_HOST" <<'PY'
import json, os, sys
tmp, out, url = sys.argv[1:4]
creds = dict(line.rstrip("\n").split("\t", 1) for line in open(tmp) if "\t" in line)
fd = os.open(out, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, "w") as fh:
    json.dump({"url": url, "admin": creds["admin"], "idm_admin": creds["idm_admin"]}, fh)
print(f"  wrote {os.path.basename(out)} → put it in the password manager NOW ('Kizuna Kanidm admins ({os.environ.get('KIZUNA_ENV', 'dev')})')")
PY
