#!/usr/bin/env bash
# Generate a fresh set of secrets for a NEW environment (full rebuild only).
# Never overwrites an existing file. Never prints values.
#
# Usage: KIZUNA_ENV=dev deploy/dokploy/scripts/generate-secrets.sh <base-domain> [admin-email]
#   e.g. KIZUNA_ENV=dev deploy/dokploy/scripts/generate-secrets.sh bitbound.app
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need python3
DOMAIN=${1:?usage: generate-secrets.sh <base-domain> [admin-email]}
EMAIL=${2:-admin@$DOMAIN}
secure_dir "$SECRETS_DIR"
python3 - "$SECRETS_DIR" "$KIZUNA_ENV" "$DOMAIN" "$EMAIL" <<'PY'
import os, secrets, string, sys
d, env, dom, email = sys.argv[1:5]
alnum = string.ascii_letters + string.digits
def pw(n=28, special="-_.~"):
    # strong; no '$', quotes or backslashes (safe in compose, HCL and JSON)
    while True:
        s = ''.join(secrets.choice(alnum + special) for _ in range(n))
        if (any(c.islower() for c in s) and any(c.isupper() for c in s)
                and any(c.isdigit() for c in s) and any(c in special for c in s)):
            return s
ak = lambda: 'KZ' + ''.join(secrets.choice(string.ascii_uppercase + string.digits) for _ in range(18))
sk = lambda: ''.join(secrets.choice(alnum) for _ in range(40))
files = {
 "vault.env": {"KIZUNA_ENV": env, "VAULT_HOST": f"vault-{env}.{dom}",
               "OPENBAO_SEAL_KEY_ID": f"kizuna-{env}-seal-1", "OPENBAO_SEAL_KEY": secrets.token_hex(32)},
 "storage.env": {"KIZUNA_ENV": env, "S3_HOST": f"s3-{env}.{dom}",
               "S3_ADMIN_ACCESS_KEY": ak(), "S3_ADMIN_SECRET_KEY": sk(),
               "S3_APP_ACCESS_KEY": ak(), "S3_APP_SECRET_KEY": sk(),
               "S3_BACKUP_ACCESS_KEY": ak(), "S3_BACKUP_SECRET_KEY": sk(),
               "S3_LEDGER_ACCESS_KEY": ak(), "S3_LEDGER_SECRET_KEY": sk()},
 "infra.env": {"KIZUNA_ENV": env, "SEARCH_HOST": f"search-{env}.{dom}", "OBSERVE_HOST": f"observe-{env}.{dom}",
               "NATS_HOST": f"nats-{env}.{dom}", "OPENSEARCH_ADMIN_PASSWORD": pw(),
               "OPENOBSERVE_ROOT_EMAIL": email, "OPENOBSERVE_ROOT_PASSWORD": pw(),
               "OPENOBSERVE_RETENTION_DAYS": "14", "NATS_PASSWORD": pw(32, "-_"), "VALKEY_PASSWORD": pw(32, "-_")},
}
for name, kv in files.items():
    p = os.path.join(d, name)
    if os.path.exists(p):
        print(f"  keep  {name} (exists)"); continue
    fd = os.open(p, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as fh:
        fh.write("\n".join(f"{k}={v}" for k, v in kv.items()) + "\n")
    print(f"  wrote {name} ({len(kv)} vars)")
PY
